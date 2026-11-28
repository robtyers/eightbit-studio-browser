use super::*;
use crate::{
    dfs,
    original_session::{Command, FRAME_CYCLES, MediaCommand, Request},
};
use eightbit_source_core::digest;

const ID: u32 = 31;
const SOURCE: &str = ".org $1900\nstart: LDA #42\n  STA $4000\n  JMP start\n";
const CODE: &[u8] = &[0xa9, 42, 0x8d, 0, 0x40, 0x4c, 0, 0x19];

fn build(source: &str) -> eightbit_source_core::AssemblyBuild {
    crate::assemble_original(&crate::TARGETS[0], source, "src/main.asm", &"d".repeat(64)).unwrap()
}

fn assembly(source: &str) -> Session {
    assembly_at(source, 2)
}

fn assembly_at(source: &str, row: usize) -> Session {
    let build = build(source);
    let image = build.media;
    let sha = digest(&image);
    Session::from_debug_ssd(
        ID,
        image,
        &sha,
        DebugSource::Assembly {
            source,
            map: &build.map,
        },
        DebugBreakpoint::SourceLine(row),
        || false,
    )
    .unwrap()
}

fn command(session: &mut Session, command: Command) {
    session
        .command(Request {
            schema_version: 1,
            session_id: ID,
            command,
        })
        .unwrap();
}

fn request(session: &mut Session, command: DebugCommand) -> Result<DebugSnapshot> {
    session.debug_command(DebugRequest {
        schema_version: 1,
        session_id: ID,
        revision: session.debug_state().unwrap().revision,
        command,
    })
}

fn wait_for_stop(session: &mut Session) -> DebugSnapshot {
    for _ in 0..30 {
        let snapshot = session.debug_state().unwrap();
        if snapshot.state != "running" {
            return snapshot;
        }
        assert!(!snapshot.values_valid);
        assert!(snapshot.registers.is_none() && snapshot.memory.is_none());
        command(
            session,
            Command::Advance {
                cycles: FRAME_CYCLES * 4,
            },
        );
    }
    panic!("BBC did not reach a debug stop within the cycle budget")
}

#[test]
fn machine_debugger_stops_before_the_opcode_and_steps_the_real_board() {
    let mut session = assembly(SOURCE);
    let stop = wait_for_stop(&mut session);
    assert_eq!(stop.state, "stopped");
    assert!(stop.values_valid && stop.breakpoint_verified);
    assert_eq!(stop.source_line, Some(2));
    assert_eq!(stop.registers.unwrap()["pc"], 0x1900);
    assert_eq!(stop.memory.unwrap().bytes[..CODE.len()], *CODE);
    assert_ne!(session.machine.ram()[0x4000], 42);
    command(
        &mut session,
        Command::Advance {
            cycles: FRAME_CYCLES,
        },
    );
    assert_eq!(session.debug_state().unwrap().cycles, stop.cycles);

    let next = request(
        &mut session,
        DebugCommand::Step {
            stop_id: stop.stop_id,
        },
    )
    .unwrap();
    let regs = next.registers.unwrap();
    assert_eq!((regs["pc"], regs["a"]), (0x1902, 42));
    assert_eq!(next.source_line, Some(3));
    assert!(
        request(
            &mut session,
            DebugCommand::Step {
                stop_id: stop.stop_id
            }
        )
        .is_err()
    );

    let running = request(
        &mut session,
        DebugCommand::Continue {
            stop_id: next.stop_id,
        },
    )
    .unwrap();
    assert!(!running.values_valid && running.registers.is_none());
    let repeat = wait_for_stop(&mut session);
    assert!(repeat.breakpoint_verified);
    assert_eq!(session.machine.ram()[0x4000], 42);

    command(&mut session, Command::Reset {});
    assert!(
        request(
            &mut session,
            DebugCommand::Continue {
                stop_id: repeat.stop_id
            }
        )
        .is_err()
    );
    let reopened = wait_for_stop(&mut session);
    assert!(reopened.stop_id > repeat.stop_id);
    command(&mut session, Command::Stop {});
    let ended = session.debug_state().unwrap();
    assert_eq!(ended.state, "terminated");
    assert!(ended.registers.is_none());
}

#[test]
fn continuing_from_a_manual_pause_at_entry_reports_the_unseen_breakpoint() {
    let reference = wait_for_stop(&mut assembly(SOURCE));
    let mut session = assembly(SOURCE);
    advance_to(&mut session, reference.cycles);
    let ready = session.debug_state().unwrap();
    assert_eq!(ready.state, "running");
    assert_eq!(ready.cycles, reference.cycles);
    let pause = request(&mut session, DebugCommand::Pause {}).unwrap();
    assert_eq!(pause.registers.unwrap()["pc"], ORIGIN);
    assert!(pause.values_valid && !pause.breakpoint_verified);
    request(
        &mut session,
        DebugCommand::Continue {
            stop_id: pause.stop_id,
        },
    )
    .unwrap();
    let verified = wait_for_stop(&mut session);
    assert!(verified.breakpoint_verified && verified.stop_id > pause.stop_id);
    assert_eq!(verified.cycles, pause.cycles);
    assert_ne!(session.machine.ram()[0x4000], 42);
}

fn advance_to(session: &mut Session, cycles: u64) {
    let mut remaining = u32::try_from(cycles - session.machine.cycles()).unwrap();
    while remaining > 0 {
        let cycles = remaining.min(FRAME_CYCLES * 4);
        command(session, Command::Advance { cycles });
        remaining -= cycles;
    }
    assert_eq!(session.machine.cycles(), cycles);
}

#[test]
fn stepping_the_first_assembly_instruction_from_manual_pause_arms_completion() {
    let source = ".org $1900\nNOP\nRTS\nNOP\n";
    let reference = wait_for_stop(&mut assembly(source));
    let mut session = assembly_at(source, 4); // The selected breakpoint is never executed.
    advance_to(&mut session, reference.cycles);
    let pause = request(&mut session, DebugCommand::Pause {}).unwrap();
    assert_eq!(pause.registers.unwrap()["pc"], ORIGIN);
    let step = request(
        &mut session,
        DebugCommand::Step {
            stop_id: pause.stop_id,
        },
    )
    .unwrap();
    assert_eq!(step.registers.unwrap()["pc"], ORIGIN + 1);
    request(
        &mut session,
        DebugCommand::Continue {
            stop_id: step.stop_id,
        },
    )
    .unwrap();
    assert_eq!(wait_for_stop(&mut session).state, "terminated");
}

#[test]
fn machine_debugger_checks_source_revisions_code_and_read_only_media() {
    let valid = build(SOURCE).map;
    let image = dfs::package(CODE, true).unwrap();
    let sha = digest(&image);
    for (source, address, cancel) in [
        ("different", 0x1900, false),
        (SOURCE, 0x1901, false),
        (SOURCE, 0x1900, true),
    ] {
        assert!(
            Session::from_debug_ssd(
                ID,
                image.clone(),
                &sha,
                DebugSource::Assembly {
                    source,
                    map: &valid
                },
                DebugBreakpoint::Address(address),
                || cancel,
            )
            .is_err()
        );
    }
    let mut forged = valid.clone();
    forged.instructions[0].line = 1; // Same digest and bytes, different editor mapping.
    assert!(
        Session::from_debug_ssd(
            ID,
            image.clone(),
            &sha,
            DebugSource::Assembly {
                source: SOURCE,
                map: &forged
            },
            DebugBreakpoint::SourceLine(1),
            || false,
        )
        .is_err()
    );
    let mut session = assembly(SOURCE);
    let stop = wait_for_stop(&mut session);
    assert!(
        session
            .media_command(ID, MediaCommand::Catalogue {})
            .is_ok()
    );
    assert!(
        session
            .media_command(ID, MediaCommand::Copy { sha256: sha })
            .is_err()
    );
    assert!(
        session
            .media_command(ID, MediaCommand::Mount { bytes: image })
            .is_err()
    );
    assert!(
        session
            .debug_command(DebugRequest {
                schema_version: 1,
                session_id: ID,
                revision: "0".repeat(64),
                command: DebugCommand::Step {
                    stop_id: stop.stop_id
                },
            })
            .is_err()
    );
    assert_eq!(session.debug_state().unwrap().stop_id, stop.stop_id);
}

#[test]
fn machine_fault_does_not_expose_a_live_source_location() {
    let mut session = assembly(".org $1900\nNOP\n.byte $02\n");
    let stop = wait_for_stop(&mut session);
    let data = request(
        &mut session,
        DebugCommand::Step {
            stop_id: stop.stop_id,
        },
    )
    .unwrap();
    assert_eq!(data.source_line, None);
    let failed = request(
        &mut session,
        DebugCommand::Step {
            stop_id: data.stop_id,
        },
    )
    .unwrap();
    assert_eq!(failed.state, "failed");
    assert!(!failed.values_valid && failed.registers.is_none() && failed.memory.is_none());
    command(&mut session, Command::Reset {});
    assert!(wait_for_stop(&mut session).breakpoint_verified);
}

#[test]
fn machine_steps_into_real_rom_without_exposing_device_or_rom_bytes() {
    for address in [0x8000, 0xffee] {
        let mut session = assembly(&format!(".org $1900\nJSR ${address:04X}\nRTS\n"));
        let stop = wait_for_stop(&mut session);
        let stepped = request(
            &mut session,
            DebugCommand::Step {
                stop_id: stop.stop_id,
            },
        )
        .unwrap();
        assert_eq!(stepped.registers.unwrap()["pc"], address);
        assert!(stepped.values_valid);
        assert!(stepped.source_line.is_none() && stepped.memory.is_none());
    }
}

#[test]
fn machine_step_and_continue_observe_a_pending_hardware_interrupt() {
    let source = "\
.org $1900
SEI
LDA $0204
STA $4001
LDA $0205
STA $4002
LDA #<handler
STA $0204
LDA #>handler
STA $0205
LDA #$C0
STA $FE6E
LDA #0
STA $FE64
STA $FE65
LDX #0
CLI
NOP
action: INX
STX $4000
RTS
handler: PHA
LDA $4001
STA $0204
LDA $4002
STA $0205
LDA $FE44
LDA $FE64
LDA #$40
STA $FE6E
JSR action
PLA
RTI
";
    let build = build(source);
    let sha = digest(&build.media);
    let mut session = Session::from_debug_ssd(
        ID,
        build.media,
        &sha,
        DebugSource::Assembly {
            source,
            map: &build.map,
        },
        DebugBreakpoint::Address(build.map.symbols["action"]),
        || false,
    )
    .unwrap();
    let stop = wait_for_stop(&mut session);
    assert!(stop.breakpoint_verified);
    let irq = request(
        &mut session,
        DebugCommand::Step {
            stop_id: stop.stop_id,
        },
    )
    .unwrap();
    assert_eq!(irq.message, "BBC hardware interrupt entered");
    assert_eq!(irq.registers.unwrap()["x"], 0);
    assert!(irq.source_line.is_none());
    request(
        &mut session,
        DebugCommand::Continue {
            stop_id: irq.stop_id,
        },
    )
    .unwrap();
    let nested = wait_for_stop(&mut session);
    assert!(nested.breakpoint_verified);
    assert_eq!(nested.source_line, stop.source_line);
    request(
        &mut session,
        DebugCommand::Continue {
            stop_id: nested.stop_id,
        },
    )
    .unwrap();
    let finished = wait_for_stop(&mut session);
    assert_eq!(finished.state, "terminated");
    assert_eq!(session.machine.ram()[0x4000], 2);
}

#[test]
fn guest_modified_assembly_drops_the_source_mapping() {
    let mut session = assembly(".org $1900\nstart: LDA #0\nSTA start\nJMP start\n");
    let stop = wait_for_stop(&mut session);
    assert!(stop.breakpoint_verified);
    request(
        &mut session,
        DebugCommand::Continue {
            stop_id: stop.stop_id,
        },
    )
    .unwrap();
    let changed = wait_for_stop(&mut session);
    assert_eq!(changed.state, "stopped");
    assert!(changed.values_valid && !changed.breakpoint_verified);
    assert!(changed.source_line.is_none());
    assert_eq!(changed.memory.unwrap().bytes[0], 0);
}

fn basic_session(source: &str, line: Option<usize>) -> Session {
    let image = dfs::package(&basic::compile(source).unwrap(), false).unwrap();
    let sha = digest(&image);
    Session::from_debug_ssd(
        ID,
        image,
        &sha,
        DebugSource::Basic {
            source,
            revision: &"e".repeat(64),
        },
        basic_breakpoint(source, line).unwrap(),
        || false,
    )
    .unwrap()
}

#[test]
fn basic_step_follows_guest_line_dispatch_and_mid_line_returns() {
    let source = "\n   0 A%=1:A%=2\n\n10 GOSUB 100:A%=5\n20 GOTO 20\n100 A%=3\n110 RETURN\n";
    assert_eq!(
        basic_breakpoint(source, None).unwrap(),
        DebugBreakpoint::BasicLine(0)
    );
    assert_eq!(
        basic_breakpoint(source, Some(4)).unwrap(),
        DebugBreakpoint::BasicLine(10)
    );
    assert!(basic_breakpoint(source, Some(3)).is_err());
    assert!(basic_breakpoint("10 PRINT\n10 END\n", None).is_err());
    let mut session = basic_session(source, None);
    let mut stop = wait_for_stop(&mut session);
    assert!(stop.breakpoint_verified && stop.values_valid);
    assert_eq!((stop.source_line, stop.basic_line), (Some(2), Some(0)));
    assert_eq!(stop.memory.unwrap().bytes[..3], [13, 0, 0]);
    for (row, number) in [(4, 10), (6, 100), (7, 110), (4, 10), (5, 20), (5, 20)] {
        let running = request(
            &mut session,
            DebugCommand::Step {
                stop_id: stop.stop_id,
            },
        )
        .unwrap();
        assert_eq!(running.state, "running");
        assert!(running.registers.is_none() && running.source_line.is_none());
        let next = wait_for_stop(&mut session);
        assert_eq!(
            (next.source_line, next.basic_line),
            (Some(row), Some(number))
        );
        assert!(next.stop_id > stop.stop_id);
        stop = next;
    }
}

#[test]
fn stepping_the_first_basic_line_from_manual_pause_arms_completion() {
    let source = "0 END\n";
    let reference = wait_for_stop(&mut basic_session(source, None));
    let mut session = basic_session(source, None);
    advance_to(&mut session, reference.cycles);
    let pause = request(&mut session, DebugCommand::Pause {}).unwrap();
    assert_eq!(pause.basic_line, Some(0));
    assert!(!pause.breakpoint_verified);
    request(
        &mut session,
        DebugCommand::Step {
            stop_id: pause.stop_id,
        },
    )
    .unwrap();
    assert_eq!(wait_for_stop(&mut session).state, "terminated");
}

#[test]
fn basic_step_keeps_the_keyboard_live_until_input_and_terminates_at_prompt() {
    let mut session = basic_session("10 INPUT X%\n20 PRINT X%\n30 END\n", None);
    let first = wait_for_stop(&mut session);
    assert_eq!(first.basic_line, Some(10));
    request(
        &mut session,
        DebugCommand::Step {
            stop_id: first.stop_id,
        },
    )
    .unwrap();
    command(
        &mut session,
        Command::Advance {
            cycles: FRAME_CYCLES * 4,
        },
    );
    assert_eq!(session.debug_state().unwrap().state, "running");
    command(&mut session, Command::Type { text: "42".into() });
    let second = wait_for_stop(&mut session);
    assert_eq!(second.basic_line, Some(20));
    request(
        &mut session,
        DebugCommand::Continue {
            stop_id: second.stop_id,
        },
    )
    .unwrap();
    let end = wait_for_stop(&mut session);
    assert_eq!(end.state, "terminated");
    assert!(!end.values_valid && end.source_line.is_none());
    command(
        &mut session,
        Command::Advance {
            cycles: FRAME_CYCLES,
        },
    );
    let frame = session.frame();
    assert!(frame.text.lines().any(|line| line.trim() == "42"));
    assert!(frame.text.lines().any(|line| line.starts_with('>')));
}

#[test]
fn guest_modified_basic_record_drops_the_source_mapping() {
    let source =
        "10 DIM code% 15\n20 P%=code%:[OPT 2:LDA #&F4:STA &1904:RTS:]\n30 CALL code%\n40 END\n";
    let mut session = basic_session(source, Some(4));
    let changed = wait_for_stop(&mut session);
    assert_eq!(changed.state, "stopped");
    assert!(changed.values_valid && !changed.breakpoint_verified);
    assert!(changed.source_line.is_none() && changed.basic_line.is_none());
    assert_eq!(session.machine.ram()[0x1904], 0xf4);
}
