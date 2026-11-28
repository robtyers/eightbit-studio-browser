use crate::{
    basic, dfs,
    original_session::{Command, FRAME_CYCLES, Frame, MediaCommand, MediaData, Request, Session},
};
use eightbit_source_core::digest;

const ID: u32 = 7;
const INITIAL: &str = "BBC WORKING DISC";
const REPLACEMENT: &str = "BBC REPLACED DISC";

fn programme(marker: &str) -> String {
    let mut source = format!("10 PRINT \"{marker}\"\n20 END\n");
    for line in (30..=90).step_by(10) {
        use std::fmt::Write;
        writeln!(
            source,
            "{line} REM An original multi-sector BBC disc test programme"
        )
        .unwrap();
    }
    source
}

fn command(session: &mut Session, command: Command) -> Frame {
    let frame = session
        .command(Request {
            schema_version: 1,
            session_id: ID,
            command,
        })
        .unwrap();
    assert_eq!(frame.state, "running");
    frame
}

fn type_command(session: &mut Session, text: &str) -> Frame {
    let mut frame = command(session, Command::Type { text: text.into() });
    // Cover each printable device-key hold and gap plus the disc transfer.
    for _ in 0..12 {
        frame = command(
            session,
            Command::Advance {
                cycles: 4 * FRAME_CYCLES,
            },
        );
    }
    frame
}

fn catalogue(session: &mut Session, writable: bool) -> dfs::Catalogue {
    let reply = session
        .media_command(ID, MediaCommand::Catalogue {})
        .unwrap();
    let MediaData::Catalogue { catalogue, working } = reply.data else {
        panic!("Expected a DFS catalogue");
    };
    assert_eq!(working, writable);
    catalogue
}

fn saved_working_disc() -> Vec<u8> {
    let initial = basic::compile(&programme(INITIAL)).unwrap();
    let replacement = basic::compile(&programme(REPLACEMENT)).unwrap();
    assert!(initial.len() > 256);
    let original = dfs::package(&initial, false).unwrap();
    let sha256 = digest(&original);
    let mut session = Session::from_ssd(ID, original, &sha256, || false).unwrap();
    assert!(
        (0..20).any(|_| {
            command(
                &mut session,
                Command::Advance {
                    cycles: 4 * FRAME_CYCLES,
                },
            )
            .text
            .lines()
            .any(|line| line.trim() == INITIAL)
        }),
        "Working disc did not boot its BASIC programme:\n{}",
        session.frame().text
    );
    type_command(&mut session, "SAVE \"WORKING\"");
    assert_eq!(catalogue(&mut session, false).sha256, sha256);

    session
        .media_command(ID, MediaCommand::Copy { sha256 })
        .unwrap();
    type_command(&mut session, "SAVE \"WORKING\"");
    let first = catalogue(&mut session, true);
    assert_eq!(first.sequence, 1);
    assert!(first.entries.iter().any(|entry| entry.name == "WORKING"));

    type_command(&mut session, &format!("10 PRINT \"{REPLACEMENT}\""));
    type_command(&mut session, "SAVE \"WORKING\"");
    let saved = catalogue(&mut session, true);
    assert_eq!(saved.sequence, 2);
    assert_eq!(saved.entries.len(), first.entries.len());
    let working = saved
        .entries
        .iter()
        .find(|entry| entry.name == "WORKING")
        .unwrap();
    let programme = saved
        .entries
        .iter()
        .find(|entry| entry.name == "PROGRAM")
        .unwrap();
    let reply = session
        .media_command(
            ID,
            MediaCommand::Export {
                sha256: saved.sha256.clone(),
            },
        )
        .unwrap();
    let MediaData::Download { bytes, .. } = reply.data else {
        panic!("Expected a detached DFS image");
    };
    assert_eq!(
        dfs::extract(&bytes, &saved.sha256, working.index).unwrap(),
        replacement
    );
    assert_eq!(
        dfs::extract(&bytes, &saved.sha256, programme.index).unwrap(),
        initial
    );

    type_command(&mut session, "NEW");
    type_command(&mut session, "LOAD \"WORKING\"");
    let ran = type_command(&mut session, "RUN");
    assert!(ran.text.lines().any(|line| line.trim() == REPLACEMENT));
    bytes
}

#[test]
fn original_bbc_basic_saves_replaces_and_loads_a_working_disc() {
    assert_eq!(saved_working_disc().len(), dfs::IMAGE_SIZE);
}

#[cfg(feature = "native")]
#[test]
#[ignore = "requires EIGHTBIT_BBC_MAME, EIGHTBIT_BBC_ROMS and EIGHTBIT_BBC_ROM_SHA256"]
fn stock_bbc_reads_guest_saved_working_disc() {
    use crate::{PROFILES, runtime};
    use eightbit_process::OwnedChild;
    use std::{
        fs,
        path::PathBuf,
        process::{Command as ProcessCommand, Stdio},
        sync::atomic::AtomicBool,
        time::{Duration, Instant},
    };

    let executable = PathBuf::from(std::env::var_os("EIGHTBIT_BBC_MAME").unwrap());
    assert_eq!(
        runtime::probe(&executable, &AtomicBool::new(false)).unwrap(),
        "0.289"
    );
    let roms = PathBuf::from(std::env::var_os("EIGHTBIT_BBC_ROMS").unwrap());
    let expected = std::env::var("EIGHTBIT_BBC_ROM_SHA256")
        .unwrap()
        .to_ascii_lowercase();
    let directory = tempfile::tempdir().unwrap();
    let media = directory.path().join("test.ssd");
    let saved = saved_working_disc();
    fs::write(&media, &saved).unwrap();
    let (mut arguments, observed) =
        runtime::prepare_run(&PROFILES[0], &roms, directory.path(), &media).unwrap();
    assert_eq!(observed, expected);
    fs::write(
        directory.path().join("loader.lua"),
        r#"
local frames = 0
emu.register_frame_done(function()
 frames = frames + 1
 if frames == 150 then manager.machine.natkeyboard:post_coded('CHAIN "WORKING"{ENTER}') end
 if frames ~= 600 then return end
 local mem = manager.machine.devices[":maincpu"].spaces["program"]
 local chars = {}
 for address = 0x7c00,0x7fe7 do
  local byte = mem:read_u8(address) & 127
  chars[#chars+1] = string.char(byte >= 32 and byte <= 126 and byte or 32)
 end
 local text = table.concat(chars)
 local output = io.open("observed.txt", "w")
 output:write(tostring(text:find("EXPECTED_MARKER", 1, true) ~= nil))
 output:close()
end)
"#
        .replace("EXPECTED_MARKER", REPLACEMENT),
    )
    .unwrap();
    arguments.extend(
        [
            "-video",
            "none",
            "-sound",
            "none",
            "-nothrottle",
            "-seconds_to_run",
            "14",
        ]
        .map(str::to_owned),
    );
    let mut mame = ProcessCommand::new(executable);
    mame.args(arguments)
        .current_dir(directory.path())
        .env_clear()
        .env("SDL_VIDEODRIVER", "dummy")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = OwnedChild::spawn(mame).unwrap();
    let deadline = Instant::now() + Duration::from_secs(25);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        assert!(Instant::now() < deadline, "Stock BBC observation timed out");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(
        status.success(),
        "MAME stopped before the stock BBC observation"
    );
    assert_eq!(
        fs::read_to_string(directory.path().join("observed.txt")).unwrap(),
        "true"
    );
    assert_eq!(fs::read(&media).unwrap(), saved);
}
