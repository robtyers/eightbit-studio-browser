//! Source ownership and execution-boundary inspection for the original BBC.

use std::collections::BTreeMap;

use eightbit_mos6502_core::{Registers, StepKind};
use eightbit_source_core::{MAX_SOURCE, Result, source_map::SourceMap};
use serde::{Deserialize, Serialize};

use super::{MAX_REQUEST_BYTES, ModelB, Session, Status, execution_failed, invalid};
use crate::{ORIGIN, basic, model_b::BasicDebugLayout};

#[derive(Clone, Copy)]
pub enum DebugSource<'a> {
    Assembly { source: &'a str, map: &'a SourceMap },
    Basic { source: &'a str, revision: &'a str },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DebugBreakpoint {
    SourceLine(usize),
    Address(u16),
    BasicLine(u16),
}

/// Resolve an editor row against the same source accepted by the BASIC encoder.
pub fn basic_breakpoint(source: &str, source_line: Option<usize>) -> Result<DebugBreakpoint> {
    basic::compile(source)?;
    basic_numbers(source)
        .find(|entry| source_line.is_none_or(|row| row == entry.0))
        .map(|(_, line)| DebugBreakpoint::BasicLine(line))
        .ok_or_else(|| invalid("Choose a numbered BBC BASIC source line"))
}

fn basic_numbers(source: &str) -> impl Iterator<Item = (usize, u16)> + '_ {
    source.lines().enumerate().filter_map(|(row, line)| {
        let line = line.trim_start();
        let digits = line.bytes().take_while(u8::is_ascii_digit).count();
        line[..digits].parse().ok().map(|number| (row + 1, number))
    })
}

fn canonical_revision(revision: &str) -> bool {
    revision.len() == 64
        && revision
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DebugRequest {
    pub schema_version: u32,
    pub session_id: u32,
    pub revision: String,
    pub command: DebugCommand,
}

#[derive(Deserialize)]
#[serde(
    tag = "operation",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum DebugCommand {
    State {},
    Pause {},
    Continue { stop_id: u32 },
    Step { stop_id: u32 },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugMemory {
    pub start_address: u16,
    pub bytes: Vec<u8>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugSnapshot {
    pub schema_version: u32,
    pub session_id: u32,
    pub revision: String,
    pub kind: &'static str,
    pub state: &'static str,
    pub message: &'static str,
    pub stop_id: u32,
    pub breakpoint_address: u16,
    pub breakpoint_verified: bool,
    pub values_valid: bool,
    pub source_line: Option<usize>,
    pub basic_line: Option<u16>,
    pub registers: Option<BTreeMap<&'static str, u16>>,
    pub memory: Option<DebugMemory>,
    pub cycles: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stop {
    Breakpoint,
    Pause,
    Step,
    Interrupt,
    Changed,
}

enum Program {
    Assembly(SourceMap),
    Basic(BasicProgram),
}

struct BasicProgram {
    layout: BasicDebugLayout,
    records: BTreeMap<u16, Record>,
    breakpoint: u16,
}

struct Record {
    row: usize,
    number: u16,
    end: u16,
}

#[derive(Clone, Copy)]
struct BasicPosition {
    address: u16,
    row: usize,
    number: u16,
    begins_record: bool,
}

impl BasicProgram {
    fn admit(source: &str, code: &[u8], breakpoint: DebugBreakpoint) -> Result<Self> {
        let layout = BasicDebugLayout::original()
            .ok_or_else(|| invalid("The original BBC BASIC debug descriptor is unavailable"))?;
        let mut records = BTreeMap::new();
        let mut offset = 0;
        for (row, number) in basic_numbers(source) {
            // The programme has already been rebuilt and matched to the SSD.
            let address = ORIGIN + u16::try_from(offset).map_err(|_| execution_failed())?;
            offset += usize::from(*code.get(offset + 3).ok_or_else(execution_failed)?);
            let end = ORIGIN + u16::try_from(offset).map_err(|_| execution_failed())?;
            records.insert(address, Record { row, number, end });
        }
        let breakpoint = records
            .values()
            .find(|record| match breakpoint {
                DebugBreakpoint::SourceLine(row) => record.row == row,
                DebugBreakpoint::BasicLine(number) => record.number == number,
                DebugBreakpoint::Address(_) => false,
            })
            .ok_or_else(|| invalid("Choose a numbered BBC BASIC source line"))?
            .number;
        Ok(Self {
            layout,
            records,
            breakpoint,
        })
    }

    fn dispatch(&self, machine: &ModelB) -> bool {
        machine.original_basic_selected()
            && machine.registers().pc == self.layout.dispatch
            && machine.ram()[self.layout.running] == 1
    }

    fn position(&self, machine: &ModelB) -> Option<BasicPosition> {
        if !self.dispatch(machine) {
            return None;
        }
        let ram = machine.ram();
        let word = |offset: usize| u16::from_le_bytes([ram[offset], ram[offset + 1]]);
        let address = word(self.layout.record);
        let record = self.records.get(&address)?;
        let cursor = word(self.layout.cursor);
        let start = address + 4;
        let low = usize::from(address);
        if word(self.layout.limit) != record.end
            || !(start..=record.end).contains(&cursor)
            || ram[low] != 13
            || u16::from_be_bytes([ram[low + 1], ram[low + 2]]) != record.number
            || usize::from(ram[low + 3]) != usize::from(record.end - address)
        {
            return None;
        }
        Some(BasicPosition {
            address,
            row: record.row,
            number: record.number,
            begins_record: start == cursor,
        })
    }
}

pub(super) struct Debugger {
    revision: String,
    code: Vec<u8>,
    program: Program,
    address: u16,
    stopped: Option<Stop>,
    stop_id: u32,
    started: bool,
    ended: bool,
    basic_step: bool,
    last_record: Option<u16>,
    prompt: Option<u16>,
    // Interrupt code can also reach the selected address. Keep a bypass per
    // stack position until the actual selected instruction executes there.
    bypass: [bool; 256],
}

impl Debugger {
    pub(super) fn admit(
        code: &[u8],
        assembly: bool,
        source: DebugSource<'_>,
        breakpoint: DebugBreakpoint,
    ) -> Result<Self> {
        let (revision, program, address) = match source {
            DebugSource::Assembly { source, map } if assembly => {
                let (map, address) = Self::assembly_map(source, map, code, breakpoint)?;
                (map.revision.clone(), Program::Assembly(map), address)
            }
            DebugSource::Basic { source, revision } if !assembly => {
                if !canonical_revision(revision) || basic::compile(source)? != code {
                    return Err(invalid("BBC BASIC debug identity changed; build again"));
                }
                let program = BasicProgram::admit(source, code, breakpoint)?;
                let address = program.layout.dispatch;
                (revision.into(), Program::Basic(program), address)
            }
            _ => return Err(invalid("BBC debug language differs from its build disc")),
        };
        Ok(Self {
            revision,
            code: code.to_vec(),
            program,
            address,
            stopped: None,
            stop_id: 0,
            started: false,
            ended: false,
            basic_step: false,
            last_record: None,
            prompt: BasicDebugLayout::original().map(|layout| layout.prompt),
            bypass: [false; 256],
        })
    }

    fn assembly_map(
        source: &str,
        map: &SourceMap,
        code: &[u8],
        breakpoint: DebugBreakpoint,
    ) -> Result<(SourceMap, u16)> {
        if source.len() > MAX_SOURCE
            || !canonical_revision(&map.revision)
            || map.origin != ORIGIN
            || map.instructions.len() > code.len()
        {
            return Err(invalid("BBC assembly debug identity changed; build again"));
        }
        let checked =
            crate::assemble_original(&crate::TARGETS[0], source, &map.source_path, &map.revision)?;
        if checked.map != *map || checked.code != code {
            return Err(invalid("BBC assembly debug map changed; build again"));
        }
        let address = match breakpoint {
            DebugBreakpoint::SourceLine(row) => map
                .instructions
                .iter()
                .find(|instruction| instruction.line == row)
                .map(|instruction| instruction.address),
            DebugBreakpoint::Address(address) => map.line_at(address).map(|_| address),
            DebugBreakpoint::BasicLine(_) => None,
        }
        .ok_or_else(|| invalid("Choose a source line or address that emits a 6502 instruction"))?;
        Ok((checked.map, address))
    }

    pub(super) fn reset(&mut self) {
        self.stopped = None;
        self.bypass.fill(false);
        self.started = false;
        self.ended = false;
        self.basic_step = false;
        self.last_record = None;
    }

    pub(super) fn is_paused(&self) -> bool {
        self.stopped.is_some()
    }

    fn code_matches(&self, machine: &ModelB) -> bool {
        let start = usize::from(ORIGIN);
        machine.ram().get(start..start + self.code.len()) == Some(&self.code)
    }

    fn observe_step_origin(&mut self, machine: &ModelB) {
        // An explicit Step can leave a boundary before the next frame sees
        // it, including the very first instruction or numbered line.
        match &self.program {
            Program::Assembly(_) if !self.started && machine.registers().pc == ORIGIN => {
                self.started = self.code_matches(machine);
            }
            Program::Basic(program) => {
                if let Some(position) = program.position(machine)
                    && self.code_matches(machine)
                {
                    self.started = true;
                    self.last_record = Some(position.address);
                }
            }
            Program::Assembly(_) => {}
        }
    }

    pub(super) fn before(&mut self, machine: &ModelB) -> Result<bool> {
        if self.is_paused() {
            return Ok(true);
        }
        let registers = machine.registers();
        if self.ended || (registers.pc == self.address && self.bypass[usize::from(registers.sp)]) {
            return Ok(false);
        }
        if self.started && self.prompt == Some(registers.pc) && machine.original_basic_selected() {
            self.ended = true;
            return Ok(false);
        }
        let reason = match &self.program {
            Program::Assembly(_) => {
                if !self.started && registers.pc == ORIGIN {
                    self.started = self.code_matches(machine);
                }
                (registers.pc == self.address).then_some(Stop::Breakpoint)
            }
            Program::Basic(program) => {
                if !program.dispatch(machine) {
                    return Ok(false);
                }
                let position = program.position(machine);
                if !self.started {
                    if position.is_none() || !self.code_matches(machine) {
                        self.stop(Stop::Changed)?;
                        return Ok(true);
                    }
                    self.started = true;
                }
                let Some(position) = position else {
                    if !self.code_matches(machine) {
                        self.stop(Stop::Changed)?;
                        return Ok(true);
                    }
                    return Ok(false);
                };
                // A transfer to the record start counts even for GOTO to
                // the same line. A return to a different line can be mid-line.
                let boundary = position.begins_record || self.last_record != Some(position.address);
                self.last_record = Some(position.address);
                if boundary && position.number == program.breakpoint {
                    Some(Stop::Breakpoint)
                } else if boundary && self.basic_step {
                    Some(Stop::Step)
                } else {
                    None
                }
            }
        };
        if let Some(reason) = reason {
            self.stop(if self.code_matches(machine) {
                reason
            } else {
                Stop::Changed
            })?;
        }
        Ok(reason.is_some())
    }

    pub(super) fn after(&mut self, before: Registers, kind: StepKind) {
        if before.pc == self.address && matches!(kind, StepKind::Instruction(_)) {
            self.bypass[usize::from(before.sp)] = false;
        }
    }

    fn stop(&mut self, reason: Stop) -> Result<()> {
        self.stop_id = self
            .stop_id
            .checked_add(1)
            .ok_or_else(|| invalid("BBC debug stop limit reached; start a fresh session"))?;
        self.stopped = Some(reason);
        self.basic_step = false;
        Ok(())
    }

    fn resume(&mut self, stop_id: u32, registers: Registers, step: bool) -> Result<()> {
        let Some(reason) = self.stopped else {
            return Err(invalid("BBC debug stop changed"));
        };
        if self.stop_id != stop_id {
            return Err(invalid("BBC debug stop changed"));
        }
        self.stopped = None;
        // A manual pause can land at the selected address before its first
        // breakpoint. Continue must still deliver that breakpoint.
        if registers.pc == self.address
            && (step || matches!(reason, Stop::Breakpoint | Stop::Changed))
        {
            self.bypass[usize::from(registers.sp)] = true;
        }
        Ok(())
    }

    fn snapshot(&self, id: u32, status: Status, machine: &ModelB) -> DebugSnapshot {
        let (state, message) = match (status, self.stopped) {
            (Status::Failed, _) => ("failed", "BBC execution failed. Reset to recover."),
            (Status::Stopped, _) => ("terminated", "BBC debugging stopped"),
            (_, Some(Stop::Breakpoint)) => ("stopped", "BBC source breakpoint"),
            (_, Some(Stop::Pause)) => ("stopped", "BBC paused"),
            (_, Some(Stop::Step)) if matches!(self.program, Program::Basic(_)) => {
                ("stopped", "BBC BASIC line stepped")
            }
            (_, Some(Stop::Step)) => ("stopped", "BBC instruction stepped"),
            (_, Some(Stop::Interrupt)) => ("stopped", "BBC hardware interrupt entered"),
            (_, Some(Stop::Changed)) => ("stopped", "BBC programme no longer matches the source"),
            (_, None) if self.ended => ("terminated", "BBC programme returned to the BASIC prompt"),
            (_, None) if self.basic_step => ("running", "Waiting for the next BBC BASIC line"),
            (_, None) => ("running", "BBC debugger running"),
        };
        let valid = state == "stopped";
        let r = machine.registers();
        let (kind, source_line, basic_line, memory_address) = match &self.program {
            Program::Assembly(map) => (
                "assembly",
                valid
                    .then(|| map.line_at(r.pc))
                    .flatten()
                    .filter(|_| self.code_matches(machine)),
                None,
                r.pc,
            ),
            Program::Basic(program) => {
                let position = valid
                    .then(|| program.position(machine))
                    .flatten()
                    .filter(|_| self.code_matches(machine));
                (
                    "basic",
                    position.map(|point| point.row),
                    position.map(|point| point.number),
                    position.map_or(r.pc, |point| point.address),
                )
            }
        };
        DebugSnapshot {
            schema_version: 1,
            session_id: id,
            revision: self.revision.clone(),
            kind,
            state,
            message,
            stop_id: self.stop_id,
            breakpoint_address: self.address,
            breakpoint_verified: source_line.is_some() && self.stopped == Some(Stop::Breakpoint),
            values_valid: valid,
            source_line,
            basic_line,
            registers: valid.then(|| {
                [
                    ("a", u16::from(r.a)),
                    ("x", u16::from(r.x)),
                    ("y", u16::from(r.y)),
                    ("p", u16::from(r.p)),
                    ("sp", u16::from(r.sp)),
                    ("pc", r.pc),
                ]
                .into()
            }),
            memory: valid.then(|| memory(machine, memory_address)).flatten(),
            cycles: machine.cycles(),
        }
    }
}

fn memory(machine: &ModelB, pc: u16) -> Option<DebugMemory> {
    let ram = machine.ram();
    let start = usize::from(pc);
    ram.get(start)?;
    ram.get(start..(start + 64).min(ram.len()))
        .map(|bytes| DebugMemory {
            start_address: pc,
            bytes: bytes.to_vec(),
        })
}

impl Session {
    #[must_use]
    pub fn debug_state(&self) -> Option<DebugSnapshot> {
        self.debugger
            .as_ref()
            .map(|debugger| debugger.snapshot(self.id, self.status, &self.machine))
    }

    #[allow(clippy::needless_pass_by_value)] // Match the owned, deserialised session command API.
    pub fn debug_command(&mut self, request: DebugRequest) -> Result<DebugSnapshot> {
        let debugger = self
            .debugger
            .as_mut()
            .ok_or_else(|| invalid("Choose an explicit BBC debug session"))?;
        if request.schema_version != 1
            || request.session_id != self.id
            || request.revision != debugger.revision
        {
            return Err(invalid("BBC debugger identity changed"));
        }
        if (self.status != Status::Running || debugger.ended)
            && !matches!(request.command, DebugCommand::State {})
        {
            return Err(invalid("BBC debug session is inactive"));
        }
        match request.command {
            DebugCommand::State {} => return self.debug_state().ok_or_else(execution_failed),
            DebugCommand::Pause {} => {
                if !debugger.is_paused() {
                    debugger.stop(Stop::Pause)?;
                }
            }
            DebugCommand::Continue { stop_id } => {
                debugger.resume(stop_id, self.machine.registers(), false)?;
            }
            DebugCommand::Step { stop_id } => {
                let before = self.machine.registers();
                debugger.resume(stop_id, before, true)?;
                debugger.observe_step_origin(&self.machine);
                if matches!(debugger.program, Program::Basic(_)) {
                    debugger.basic_step = true;
                } else {
                    match self.machine.debug_step() {
                        Ok(step) => {
                            debugger.after(before, step.kind);
                            debugger.stop(match step.kind {
                                StepKind::Instruction(_) => Stop::Step,
                                StepKind::Irq | StepKind::Nmi => Stop::Interrupt,
                            })?;
                        }
                        Err(_) => self.status = Status::Failed,
                    }
                }
            }
        }
        if debugger.is_paused() || self.status == Status::Failed {
            self.release();
            self.machine.take_audio();
        }
        self.debug_state().ok_or_else(execution_failed)
    }

    pub fn debug_request(&mut self, encoded: &str) -> Result<String> {
        if encoded.len() > MAX_REQUEST_BYTES {
            return Err(invalid("BBC debug request exceeds its limit"));
        }
        let request =
            serde_json::from_str(encoded).map_err(|_| invalid("Invalid BBC debug command"))?;
        serde_json::to_string(&self.debug_command(request)?)
            .map_err(|_| invalid("Cannot encode BBC debug state"))
    }
}

#[cfg(test)]
#[path = "debug_tests.rs"]
mod tests;
