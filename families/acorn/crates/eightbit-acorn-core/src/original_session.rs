//! Bounded, family-owned original BBC session for native and WASM presenters.
//! The mounted SSD, key matrix and board cycles are the only execution inputs.

use std::collections::{BTreeMap, VecDeque};

use eightbit_source_core::{Error, Result, digest, error};
use serde::{Deserialize, Serialize};

use crate::{
    dfs,
    model_b::{AUDIO_SAMPLE_RATE, ModelB},
};

mod debug;
mod media;
use debug::Debugger;
pub use debug::{
    DebugBreakpoint, DebugCommand, DebugMemory, DebugRequest, DebugSnapshot, DebugSource,
    basic_breakpoint,
};
pub use media::{MediaCommand, MediaData, MediaReply};

pub const FIRMWARE_ID: &str = "eightbit-bbc-model-b-original-2";
pub const WIDTH: usize = 240;
pub const HEIGHT: usize = 250;
/// Nominal 50 Hz presentation interval at 2 MHz, independent of CRTC raster timing.
pub const FRAME_CYCLES: u32 = 40_000;

const MAX_REQUEST_BYTES: usize = 4 * 1024;
const MAX_SLICE: u32 = FRAME_CYCLES * 4;
const MAX_TEXT: usize = 246; // The original BASIC OSWORD line buffer.
const KEY_HOLD: u32 = 20_000;
const KEY_GAP: u32 = 20_000;
const MANUAL_RELEASE_SAMPLE: u32 = 10_000;
const COLUMNS: usize = 40;
const ROWS: usize = 25;
// These latches are owned by the embedded, source-identified original MOS.
const CAPS_LOCK: usize = 0x0a;
const SHIFT_LOCK: usize = 0x0b;

#[derive(Deserialize)]
#[serde(
    tag = "operation",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Command {
    Advance { cycles: u32 },
    State {},
    Reset {},
    Stop {},
    Release {},
    ReleaseKeys {},
    Type { text: String },
    Key { code: String, pressed: bool },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    pub schema_version: u32,
    pub session_id: u32,
    pub command: Command,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Frame {
    pub schema_version: u32,
    pub session_id: u32,
    pub firmware_id: &'static str,
    pub width: usize,
    pub height: usize,
    pub frame_t_states: u32,
    pub state: &'static str,
    pub message: &'static str,
    pub text: String,
    /// Row-major opaque pixels, one `0bBGR` index per pixel.
    pub pixels: Vec<u8>,
    pub audio_sample_rate: u32,
    pub audio: Vec<i16>,
    pub disc_read_only: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Running,
    Failed,
    Stopped,
}

pub struct Session {
    id: u32,
    machine: ModelB,
    status: Status,
    pending: VecDeque<Option<Chord>>,
    key_remaining: u32,
    manual: BTreeMap<String, Chord>,
    cycle_overrun: u32,
    debugger: Option<Debugger>,
}

fn invalid(message: &str) -> Error {
    error("DBBC120", message)
}

fn execution_failed() -> Error {
    error("DBBC121", "Original BBC execution failed; reset to recover")
}

impl Session {
    /// Start a freshly identified Studio BASIC or ca65 SSD with guest Shift+Break.
    /// An interrupted launch returns no partially booted session.
    pub fn from_ssd(
        id: u32,
        image: Vec<u8>,
        sha256: &str,
        cancelled: impl FnMut() -> bool,
    ) -> Result<Self> {
        Self::launch(id, image, sha256, None, cancelled)
    }

    /// Attach debugging before the guest's initial Shift+Break boot.
    pub fn from_debug_ssd(
        id: u32,
        image: Vec<u8>,
        sha256: &str,
        source: DebugSource<'_>,
        breakpoint: DebugBreakpoint,
        cancelled: impl FnMut() -> bool,
    ) -> Result<Self> {
        Self::launch(id, image, sha256, Some((source, breakpoint)), cancelled)
    }

    fn launch(
        id: u32,
        image: Vec<u8>,
        sha256: &str,
        debug: Option<(DebugSource<'_>, DebugBreakpoint)>,
        mut cancelled: impl FnMut() -> bool,
    ) -> Result<Self> {
        if id == 0 {
            return Err(invalid("Invalid BBC session identity"));
        }
        if cancelled() {
            return Err(invalid("BBC launch cancelled"));
        }
        if image.len() != dfs::IMAGE_SIZE || digest(&image) != sha256 {
            return Err(invalid("BBC build identity changed; build again"));
        }
        let Some((programme, assembly)) = dfs::generated_program(&image) else {
            return Err(invalid("Choose a fresh Studio BBC SSD"));
        };
        if !assembly && crate::basic::decompile(programme).is_err() {
            return Err(invalid("Choose a fresh Studio BBC BASIC image"));
        }
        let debugger = debug
            .map(|(source, breakpoint)| Debugger::admit(programme, assembly, source, breakpoint))
            .transpose()?;
        let mut machine = ModelB::power_on_original().map_err(|_| execution_failed())?;
        machine.mount_disc(image)?;
        let mut session = Self {
            id,
            machine,
            status: Status::Running,
            pending: VecDeque::new(),
            key_remaining: 0,
            manual: BTreeMap::new(),
            cycle_overrun: 0,
            debugger,
        };
        session.boot(true, &mut cancelled)?;
        Ok(session)
    }

    pub fn command(&mut self, request: Request) -> Result<Frame> {
        if request.schema_version != 1 || request.session_id != self.id {
            return Err(invalid("BBC session is stale"));
        }
        if self.status == Status::Stopped
            && !matches!(
                request.command,
                Command::State {}
                    | Command::Stop {}
                    | Command::Release {}
                    | Command::ReleaseKeys {}
            )
        {
            return Err(invalid("BBC session is stopped; start a fresh run"));
        }
        let deliver_audio = matches!(request.command, Command::Advance { .. });
        match request.command {
            Command::State {} => {}
            Command::Stop {} => {
                self.release();
                self.machine.eject_disc();
                self.machine.take_audio();
                self.status = Status::Stopped;
            }
            Command::Release {} => {
                self.release();
                self.machine.take_audio();
            }
            Command::ReleaseKeys {} => {
                // Focus changes release physical keys while the accepted
                // command still owns its emulated key and release cadence.
                if !self.typing() {
                    self.release();
                }
            }
            Command::Reset {} => {
                if self.boot(true, || false).is_err() {
                    self.status = Status::Failed;
                }
            }
            Command::Advance { cycles } => {
                if !(1..=MAX_SLICE).contains(&cycles) {
                    return Err(invalid("BBC cycle budget is out of range"));
                }
                if self.status == Status::Running && self.advance(cycles).is_err() {
                    self.release();
                    self.status = Status::Failed;
                }
            }
            Command::Type { text } => {
                self.require_input()?;
                self.queue(&text)?;
            }
            Command::Key { code, pressed } => {
                self.require_input()?;
                self.key(code, pressed)?;
            }
        }
        let mut frame = self.frame();
        if deliver_audio {
            let audio = self.machine.take_audio();
            if self.status == Status::Running {
                frame.audio = audio;
            }
        }
        Ok(frame)
    }

    /// Validate one strict, identity-bound JSON command before changing the board.
    pub fn request(&mut self, encoded: &str) -> Result<String> {
        if encoded.len() > MAX_REQUEST_BYTES {
            return Err(invalid("BBC request exceeds its limit"));
        }
        let request = serde_json::from_str(encoded).map_err(|_| invalid("Invalid BBC command"))?;
        serde_json::to_string(&self.command(request)?)
            .map_err(|_| invalid("Cannot encode BBC frame"))
    }

    fn require_running(&self) -> Result<()> {
        if self.status == Status::Running {
            Ok(())
        } else {
            Err(execution_failed())
        }
    }

    fn require_input(&self) -> Result<()> {
        self.require_running()?;
        if self.debugger.as_ref().is_some_and(Debugger::is_paused) {
            return Err(invalid("Continue the BBC debugger before entering input"));
        }
        Ok(())
    }

    fn boot(&mut self, boot_disc: bool, mut cancelled: impl FnMut() -> bool) -> Result<()> {
        self.release();
        self.cycle_overrun = 0;
        if cancelled() {
            return Err(invalid("BBC launch cancelled"));
        }
        set_key(&mut self.machine, SHIFT, boot_disc);
        if let Some(debugger) = &mut self.debugger {
            debugger.reset();
        }
        let result = self
            .machine
            .reset()
            .map_err(|_| execution_failed())
            .and_then(|()| {
                // MOS samples physical Shift early in its reset routine. The
                // subsequent guest disc and BASIC progress use normal advances.
                self.execute_cycles(FRAME_CYCLES, &mut cancelled)
            });
        set_key(&mut self.machine, SHIFT, false);
        self.machine.take_audio();
        if (result? < FRAME_CYCLES && !self.debugger.as_ref().is_some_and(Debugger::is_paused))
            || cancelled()
        {
            return Err(invalid("BBC launch cancelled"));
        }
        self.status = Status::Running;
        Ok(())
    }

    fn advance(&mut self, cycles: u32) -> Result<()> {
        let mut remaining = cycles.saturating_sub(self.cycle_overrun);
        self.cycle_overrun = self.cycle_overrun.saturating_sub(cycles);
        while remaining > 0 && !self.debugger.as_ref().is_some_and(Debugger::is_paused) {
            if self.key_remaining == 0
                && let Some(next) = self.pending.pop_front()
            {
                clear_matrix(&mut self.machine);
                if let Some(chord) = next {
                    chord.press(&mut self.machine);
                    self.key_remaining = KEY_HOLD;
                } else {
                    self.key_remaining = KEY_GAP;
                }
            }
            let chunk = if self.key_remaining == 0 {
                remaining
            } else {
                remaining.min(self.key_remaining)
            };
            let actual = self.execute_cycles(chunk, || false)?;
            self.key_remaining = self.key_remaining.saturating_sub(actual);
            self.cycle_overrun += actual.saturating_sub(remaining);
            remaining = remaining.saturating_sub(actual);
        }
        if self.debugger.as_ref().is_some_and(Debugger::is_paused) {
            self.release();
            self.machine.take_audio();
        }
        Ok(())
    }

    fn execute_cycles(&mut self, cycles: u32, mut cancelled: impl FnMut() -> bool) -> Result<u32> {
        let Some(debugger) = &mut self.debugger else {
            return self
                .machine
                .advance(cycles, cancelled)
                .map_err(|_| execution_failed());
        };
        let start = self.machine.cycles();
        while self.machine.cycles().wrapping_sub(start) < u64::from(cycles) && !cancelled() {
            if debugger.before(&self.machine)? {
                break;
            }
            let before = self.machine.registers();
            let step = self.machine.debug_step().map_err(|_| execution_failed())?;
            debugger.after(before, step.kind);
        }
        u32::try_from(self.machine.cycles().wrapping_sub(start)).map_err(|_| execution_failed())
    }

    fn typing(&self) -> bool {
        self.key_remaining != 0 || !self.pending.is_empty()
    }

    fn queue(&mut self, text: &str) -> Result<()> {
        if text.len() > MAX_TEXT || self.typing() || !self.manual.is_empty() {
            return Err(invalid("BBC input is too large or still busy"));
        }
        let caps = self.machine.ram()[CAPS_LOCK] != 0;
        let locked_shift = self.machine.ram()[SHIFT_LOCK] != 0;
        let mut pending = VecDeque::with_capacity((text.len() + 1) * 2);
        for character in text.bytes() {
            if !character.is_ascii_graphic() && character != b' ' {
                return Err(invalid("Enter one printable BBC input line at a time"));
            }
            let chord = typed_chord(character, caps, locked_shift).ok_or_else(|| {
                invalid("Text contains a character unavailable on the BBC keyboard")
            })?;
            pending.push_back(Some(chord));
            pending.push_back(None);
        }
        pending.push_back(Some(Chord {
            key: RETURN,
            shift: false,
        }));
        pending.push_back(None);
        self.pending = pending;
        Ok(())
    }

    fn key(&mut self, code: String, pressed: bool) -> Result<()> {
        let chord = physical_code(&code).ok_or_else(|| invalid("Unsupported BBC physical key"))?;
        if self.typing() {
            if chord.key != ESCAPE || !pressed {
                return Err(invalid("Finish the queued BBC input first"));
            }
            self.release();
        }
        let changed = if pressed {
            self.manual.insert(code, chord).is_none()
        } else {
            self.manual.remove(&code).is_some()
        };
        if !changed {
            return Ok(());
        }
        clear_matrix(&mut self.machine);
        for chord in self.manual.values() {
            chord.press(&mut self.machine);
        }
        if !matches!(chord.key, SHIFT | CONTROL) {
            // A press and release can arrive before the next display tick.
            // Give the guest a bounded hardware sample at each transition,
            // including a full centisecond poll for an Escape tap.
            let cycles = match (chord.key, pressed) {
                (ESCAPE, _) => FRAME_CYCLES,
                (_, true) => KEY_HOLD,
                (_, false) => MANUAL_RELEASE_SAMPLE,
            };
            if self.advance(cycles).is_err() {
                self.release();
                self.status = Status::Failed;
            }
        }
        Ok(())
    }

    fn release(&mut self) {
        self.pending.clear();
        self.key_remaining = 0;
        self.manual.clear();
        clear_matrix(&mut self.machine);
    }

    #[must_use]
    pub fn frame(&self) -> Frame {
        let (state, message) = match self.status {
            Status::Running => ("running", "Original BBC Micro Model B development runtime"),
            Status::Failed => ("failed", "Original BBC execution failed; reset to recover"),
            Status::Stopped => ("stopped", "Original BBC stopped"),
        };
        let frame = self
            .machine
            .original_frame()
            .filter(|frame| matches!((frame.width, frame.height), (WIDTH, HEIGHT) | (320, 256)));
        let blank = || (" ".repeat(COLUMNS) + "\n").repeat(ROWS);
        let text = match &frame {
            Some(frame) if (frame.width, frame.height) == (WIDTH, HEIGHT) => {
                self.machine.mode7_text().unwrap_or_else(blank)
            }
            Some(_) => String::new(),
            None => blank(),
        };
        let (width, height, pixels) = frame.map_or_else(
            || (WIDTH, HEIGHT, vec![0; WIDTH * HEIGHT]),
            |frame| (frame.width, frame.height, frame.pixels),
        );
        Frame {
            schema_version: 1,
            session_id: self.id,
            firmware_id: FIRMWARE_ID,
            width,
            height,
            frame_t_states: FRAME_CYCLES,
            state,
            message,
            text,
            pixels,
            audio_sample_rate: AUDIO_SAMPLE_RATE,
            audio: Vec::new(),
            disc_read_only: self.debugger.is_some(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Key(u8, u8);

const SHIFT: Key = Key(0, 0);
const CONTROL: Key = Key(0, 1);
const CAPS: Key = Key(4, 0);
const RETURN: Key = Key(4, 9);
const ESCAPE: Key = Key(7, 0);

#[derive(Clone, Copy)]
struct Chord {
    key: Key,
    shift: bool,
}

impl Chord {
    fn press(self, machine: &mut ModelB) {
        if self.shift {
            set_key(machine, SHIFT, true);
        }
        set_key(machine, self.key, true);
    }
}

fn set_key(machine: &mut ModelB, key: Key, pressed: bool) {
    let _ = machine.set_key(key.0, key.1, pressed);
}

fn clear_matrix(machine: &mut ModelB) {
    for row in 0..8 {
        for column in 0..10 {
            set_key(machine, Key(row, column), false);
        }
    }
}

// Matrix coordinates follow the BBC Model B service manual keyboard circuit.
// These are the original MOS's supported text translations. Zero is unmapped.
const UNSHIFTED: [&[u8; 10]; 8] = [
    b"\0\0\0\0\0\0\0\0\0\0",
    b"q345\x008\0-^\0",
    b"\0wet7i90_\0",
    b"12dr6uop[\0",
    b"\0axfyjk@:\r",
    b"\0scghnl;]\x7f",
    b"\tz vbm,./\0",
    b"\0\0\0\0\0\0\0\0\\\0",
];
const SHIFTED: [&[u8; 10]; 8] = [
    b"\0\0\0\0\0\0\0\0\0\0",
    b"\0#$%\0(\0=~\0",
    b"\0\0\0\0'\0)\0\0\0",
    b"!\x22\0\0&\0\0\0{\0",
    b"\0\0\0\0\0\0\0\0*\0",
    b"\0\0\0\0\0\0\0+}\0",
    b"\0\0\0\0\0\0<>?\0",
    b"\0\0\0\0\0\0\0\0|\0",
];

fn matrix_key(matrix: [&[u8; 10]; 8], byte: u8) -> Option<Key> {
    if byte == 0 {
        return None;
    }
    for (row, keys) in (0..8u8).zip(matrix) {
        if let Some((column, _)) = (0..10u8).zip(keys).find(|(_, key)| **key == byte) {
            return Some(Key(row, column));
        }
    }
    None
}

fn typed_chord(byte: u8, caps: bool, locked_shift: bool) -> Option<Chord> {
    if byte.is_ascii_alphabetic() {
        return Some(Chord {
            key: matrix_key(UNSHIFTED, byte.to_ascii_lowercase())?,
            shift: caps ^ locked_shift ^ byte.is_ascii_uppercase(),
        });
    }
    if let Some(key) = matrix_key(UNSHIFTED, byte) {
        let changed_by_shift = SHIFTED[usize::from(key.0)][usize::from(key.1)] != 0;
        return Some(Chord {
            key,
            shift: changed_by_shift && locked_shift,
        });
    }
    Some(Chord {
        key: matrix_key(SHIFTED, byte)?,
        shift: !locked_shift,
    })
}

fn physical_code(code: &str) -> Option<Chord> {
    let key = match code {
        "ShiftLeft" | "ShiftRight" => SHIFT,
        "ControlLeft" | "ControlRight" => CONTROL,
        "CapsLock" => CAPS,
        "Escape" => ESCAPE,
        _ => {
            let byte = match code {
                "Enter" | "NumpadEnter" => b'\r',
                "Backspace" | "Delete" => 127,
                "Space" => b' ',
                "Minus" => b'-',
                "Equal" => b'=',
                "BracketLeft" => b'[',
                "BracketRight" => b']',
                "Backslash" => b'\\',
                "Semicolon" => b';',
                "Quote" => b'\'',
                "Comma" => b',',
                "Period" => b'.',
                "Slash" => b'/',
                _ => match code.as_bytes() {
                    [b'K', b'e', b'y', letter] if letter.is_ascii_uppercase() => {
                        letter.to_ascii_lowercase()
                    }
                    [b'D', b'i', b'g', b'i', b't', digit] if digit.is_ascii_digit() => *digit,
                    _ => return None,
                },
            };
            return typed_chord(byte, false, false);
        }
    };
    Some(Chord { key, shift: false })
}

#[cfg(test)]
mod tests;
