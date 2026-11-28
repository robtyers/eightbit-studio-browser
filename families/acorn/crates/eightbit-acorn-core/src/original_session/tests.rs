use super::*;

fn basic_image(programme: &str) -> Vec<u8> {
    dfs::package(&crate::basic::compile(programme).unwrap(), false).unwrap()
}

fn session(image: Vec<u8>) -> Session {
    let identity = digest(&image);
    Session::from_ssd(7, image, &identity, || false).unwrap()
}

fn command(session: &mut Session, command: Command) -> Result<Frame> {
    session.command(Request {
        schema_version: 1,
        session_id: 7,
        command,
    })
}

fn advance_until(session: &mut Session, mut observed: impl FnMut(&Frame) -> bool) -> Frame {
    for _ in 0..160 {
        let frame = command(
            session,
            Command::Advance {
                cycles: FRAME_CYCLES,
            },
        )
        .unwrap();
        assert_eq!(frame.state, "running");
        if observed(&frame) {
            return frame;
        }
    }
    panic!("BBC output did not appear:\n{}", session.frame().text);
}

#[test]
fn disc_commands_bind_a_working_copy_to_the_current_session_and_exact_snapshot() {
    let source = "10 PRINT \"WORKING DISC\"\n20 END\n";
    let image = basic_image(source);
    let identity = digest(&image);
    let mut session = session(image.clone());
    advance_until(&mut session, |frame| frame.text.contains("WORKING DISC"));
    assert!(
        session
            .media_command(8, MediaCommand::Catalogue {})
            .is_err()
    );
    assert!(
        session
            .media_command(
                7,
                MediaCommand::Export {
                    sha256: identity.clone()
                }
            )
            .is_err()
    );
    assert!(
        session
            .media_command(
                7,
                MediaCommand::Mount {
                    bytes: vec![0; dfs::IMAGE_SIZE]
                }
            )
            .is_err()
    );
    let current = session
        .media_command(7, MediaCommand::Catalogue {})
        .unwrap();
    assert!(
        matches!(current.data, MediaData::Catalogue { catalogue, working: false } if catalogue.sha256 == identity)
    );
    let copied = session
        .media_command(
            7,
            MediaCommand::Copy {
                sha256: identity.clone(),
            },
        )
        .unwrap();
    assert!(matches!(
        copied.data,
        MediaData::Catalogue { working: true, .. }
    ));

    command(
        &mut session,
        Command::Type {
            text: "SAVE \"COPY\"".into(),
        },
    )
    .unwrap();
    advance_until(&mut session, |frame| {
        frame
            .text
            .find("SAVE \"COPY\"")
            .is_some_and(|offset| frame.text[offset..].contains("\n>"))
    });
    assert!(
        session
            .media_command(
                7,
                MediaCommand::Export {
                    sha256: identity.clone()
                }
            )
            .is_err()
    );
    let changed = session
        .media_command(7, MediaCommand::Catalogue {})
        .unwrap();
    let MediaData::Catalogue {
        catalogue,
        working: true,
    } = changed.data
    else {
        panic!("Expected writable catalogue")
    };
    let file = catalogue
        .entries
        .iter()
        .find(|entry| entry.name == "COPY")
        .unwrap();
    let extracted = session
        .media_command(
            7,
            MediaCommand::Extract {
                sha256: catalogue.sha256.clone(),
                index: file.index,
            },
        )
        .unwrap();
    assert!(
        matches!(extracted.data, MediaData::Download { bytes, .. } if bytes == crate::basic::compile(source).unwrap())
    );
    let exported = session
        .media_command(
            7,
            MediaCommand::Export {
                sha256: catalogue.sha256,
            },
        )
        .unwrap();
    assert!(
        matches!(exported.data, MediaData::Download { bytes, .. } if bytes.len() == image.len() && bytes != image)
    );
    assert_eq!(digest(&image), identity);
    command(&mut session, Command::Stop {}).unwrap();
    assert!(
        session
            .media_command(7, MediaCommand::Catalogue {})
            .is_err()
    );
}

#[test]
fn unsupported_raster_geometry_keeps_a_valid_blank_display_receipt() {
    // An original guest sets the displayed columns to 39 and returns.
    let program = [0xa9, 1, 0x8d, 0x00, 0xfe, 0xa9, 39, 0x8d, 0x01, 0xfe, 0x60];
    let mut owner = session(dfs::package(&program, true).unwrap());
    for _ in 0..30 {
        command(
            &mut owner,
            Command::Advance {
                cycles: FRAME_CYCLES,
            },
        )
        .unwrap();
    }
    let actual = owner.machine.original_frame().unwrap();
    assert_eq!((actual.width, actual.height), (234, HEIGHT));
    let frame = owner.frame();
    assert_eq!(frame.state, "running");
    assert_eq!((frame.width, frame.height), (WIDTH, HEIGHT));
    assert_eq!(frame.text, (" ".repeat(COLUMNS) + "\n").repeat(ROWS));
    assert!(frame.pixels.iter().all(|pixel| *pixel == 0));
}

#[test]
fn ssd_admission_rejects_wrong_shape_hash_session_and_cancelled_start() {
    let image = basic_image("10 PRINT \"FRESH BBC\"\n");
    let identity = digest(&image);
    assert!(Session::from_ssd(0, image.clone(), &identity, || false).is_err());
    assert!(Session::from_ssd(7, image.clone(), &"0".repeat(64), || false).is_err());
    for length in [0, dfs::IMAGE_SIZE - 1, dfs::IMAGE_SIZE + 1] {
        assert!(Session::from_ssd(7, vec![0; length], &identity, || false).is_err());
    }
    for offset in [16, 261, 268, 512, dfs::IMAGE_SIZE - 1] {
        let mut corrupt = image.clone();
        corrupt[offset] ^= 1;
        let corrupt_identity = digest(&corrupt);
        assert!(Session::from_ssd(7, corrupt, &corrupt_identity, || false).is_err());
    }
    let damaged_basic = dfs::package(&[13, 0, 10, 0, 13, 255], false).unwrap();
    let damaged_identity = digest(&damaged_basic);
    assert!(Session::from_ssd(7, damaged_basic, &damaged_identity, || false).is_err());
    let mut calls = 0;
    let cancelled = Session::from_ssd(7, image, &identity, || {
        calls += 1;
        calls > 100
    });
    assert!(cancelled.is_err());
    assert_eq!(calls, 101);
}

#[test]
fn basic_replies_and_escape_use_the_physical_keyboard_and_reset_reboots_the_ssd() {
    let mut session = session(basic_image(
        "10 INPUT \"VALUE\",A$\n20 PRINT \"GOT:\";A$\n30 GOTO 30\n",
    ));
    let waiting = advance_until(&mut session, |frame| frame.text.contains("VALUE?"));
    assert_eq!(waiting.firmware_id, FIRMWARE_ID);
    assert_eq!(waiting.frame_t_states, FRAME_CYCLES);
    assert_eq!((waiting.width, waiting.height), (WIDTH, HEIGHT));
    assert_eq!(waiting.text.len(), ROWS * (COLUMNS + 1));
    assert_eq!(waiting.text.lines().count(), ROWS);
    assert_eq!(waiting.pixels.len(), WIDTH * HEIGHT);
    assert!(waiting.pixels.iter().all(|&index| index <= 7));
    assert!(waiting.pixels.contains(&7));
    assert!(waiting.audio.iter().all(|sample| *sample == 0));
    assert_eq!(waiting.audio_sample_rate, 44_100);

    command(
        &mut session,
        Command::Type {
            text: "Mixed XX!?".into(),
        },
    )
    .unwrap();
    assert!(
        command(
            &mut session,
            Command::Type {
                text: "extra".into(),
            },
        )
        .is_err()
    );
    advance_until(&mut session, |frame| frame.text.contains("GOT:Mixed XX!?"));
    command(
        &mut session,
        Command::Key {
            code: "Escape".into(),
            pressed: true,
        },
    )
    .unwrap();
    advance_until(&mut session, |frame| {
        frame.text.contains("Escape at line 30")
    });
    command(
        &mut session,
        Command::Key {
            code: "Escape".into(),
            pressed: false,
        },
    )
    .unwrap();

    command(&mut session, Command::Reset {}).unwrap();
    let reset = advance_until(&mut session, |frame| frame.text.contains("VALUE?"));
    assert!(!reset.text.contains("GOT:"));
    assert!(!reset.text.contains("Escape at line 30"));
    assert!(session.manual.is_empty());
    assert!(!session.typing());
}

#[test]
fn keyboard_rejection_release_and_stale_commands_preserve_session_identity() {
    let mut session = session(basic_image("10 PRINT \"READY BBC\"\n"));
    advance_until(&mut session, |frame| frame.text.contains("READY BBC"));
    let cycles = session.machine.cycles();
    for encoded in [
        "{}",
        r#"{"schemaVersion":2,"sessionId":7,"command":{"operation":"reset"}}"#,
        r#"{"schemaVersion":1,"sessionId":8,"command":{"operation":"stop"}}"#,
        r#"{"schemaVersion":1,"sessionId":7,"command":{"operation":"state","extra":true}}"#,
        r#"{"schemaVersion":1,"sessionId":7,"extra":true,"command":{"operation":"state"}}"#,
        r#"{"schemaVersion":1,"sessionId":7,"command":{"operation":"mount-disc","bytes":[]}}"#,
    ] {
        assert!(session.request(encoded).is_err());
    }
    assert!(session.request(&" ".repeat(MAX_REQUEST_BYTES + 1)).is_err());
    for cycles in [0, MAX_SLICE + 1, u32::MAX] {
        assert!(command(&mut session, Command::Advance { cycles }).is_err());
    }
    for text in ["é".into(), "abc\nXYZ".into(), "x".repeat(MAX_TEXT + 1)] {
        assert!(command(&mut session, Command::Type { text }).is_err());
        assert!(!session.typing());
    }
    assert_eq!(session.machine.cycles(), cycles);
    assert!(
        command(
            &mut session,
            Command::Key {
                code: "F5".into(),
                pressed: true,
            },
        )
        .is_err()
    );
    command(
        &mut session,
        Command::Type {
            text: "PRINT \"FOCUS SAFE\"".into(),
        },
    )
    .unwrap();
    assert!(session.typing());
    command(
        &mut session,
        Command::Advance {
            cycles: FRAME_CYCLES,
        },
    )
    .unwrap();
    command(&mut session, Command::ReleaseKeys {}).unwrap();
    assert!(session.typing());
    assert!(command(&mut session, Command::Type { text: "NEW".into() }).is_err());
    advance_until(&mut session, |frame| frame.text.contains("\nFOCUS SAFE"));
    command(
        &mut session,
        Command::Advance {
            cycles: FRAME_CYCLES,
        },
    )
    .unwrap();
    command(
        &mut session,
        Command::Key {
            code: "ControlLeft".into(),
            pressed: true,
        },
    )
    .unwrap();
    assert!(!session.manual.is_empty());
    command(&mut session, Command::ReleaseKeys {}).unwrap();
    assert!(session.manual.is_empty());
    command(
        &mut session,
        Command::Type {
            text: "unconsumed".into(),
        },
    )
    .unwrap();
    command(&mut session, Command::Release {}).unwrap();
    assert!(!session.typing());
    let reply: serde_json::Value = serde_json::from_str(
        &session
            .request(r#"{"schemaVersion":1,"sessionId":7,"command":{"operation":"stop"}}"#)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(reply["state"], "stopped");
    assert_eq!(reply["sessionId"], 7);
    assert!(command(&mut session, Command::Reset {}).is_err());
    assert!(command(&mut session, Command::Advance { cycles: 1 }).is_err());
    assert_eq!(
        command(&mut session, Command::State {}).unwrap().state,
        "stopped"
    );
}

#[test]
fn assembly_runs_via_guest_dfs_and_split_board_cycles_do_not_accumulate_overshoot() {
    let mut bytes = Vec::new();
    for character in b"ORIGINAL BBC ASM\r\n" {
        // LDA #character; JSR OSWRCH. The programme returns to the guest with RTS.
        bytes.extend_from_slice(&[0xa9, *character, 0x20, 0xee, 0xff]);
    }
    bytes.push(0x60);
    let image = dfs::package(&bytes, true).unwrap();
    let mut split = session(image.clone());
    let mut batch = session(image);
    for _ in 0..1000 {
        split.advance(1).unwrap();
    }
    batch.advance(1000).unwrap();
    assert_eq!(split.machine.cycles(), batch.machine.cycles());
    assert_eq!(split.machine.registers(), batch.machine.registers());
    advance_until(&mut split, |frame| frame.text.contains("ORIGINAL BBC ASM"));
}

#[test]
fn failed_guest_stays_recoverable_without_executing_or_dropping_transport() {
    let mut session = session(dfs::package(&[0x02], true).unwrap());
    let mut state = "running";
    for _ in 0..30 {
        state = command(
            &mut session,
            Command::Advance {
                cycles: FRAME_CYCLES,
            },
        )
        .unwrap()
        .state;
        if state == "failed" {
            break;
        }
    }
    assert_eq!(state, "failed");
    let cycles = session.machine.cycles();
    assert_eq!(
        command(
            &mut session,
            Command::Advance {
                cycles: FRAME_CYCLES
            }
        )
        .unwrap()
        .state,
        "failed"
    );
    assert_eq!(session.machine.cycles(), cycles);
    assert_eq!(
        command(&mut session, Command::Reset {}).unwrap().state,
        "running"
    );
}

#[test]
fn short_physical_taps_are_sampled_without_a_display_advance_between_key_events() {
    let mut session = session(basic_image(
        "10 INPUT \"VALUE\",A$\n20 PRINT \"GOT:\";A$\n30 GOTO 30\n",
    ));
    advance_until(&mut session, |frame| frame.text.contains("VALUE?"));

    let tap = |session: &mut Session, code: &str| {
        for pressed in [true, false] {
            command(
                session,
                Command::Key {
                    code: code.into(),
                    pressed,
                },
            )
            .unwrap();
        }
    };
    tap(&mut session, "KeyA");
    tap(&mut session, "KeyA");
    tap(&mut session, "Enter");
    advance_until(&mut session, |frame| frame.text.contains("GOT:AA"));
    tap(&mut session, "Escape");
    advance_until(&mut session, |frame| {
        frame.text.contains("Escape at line 30")
    });
}
