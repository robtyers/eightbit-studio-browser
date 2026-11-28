use eightbit_mos6502_core::{C, I, StopReason};

use super::*;
use crate::{basic, dfs};

const SCREEN: std::ops::Range<usize> = 0x7c00..0x7fe8;

fn advance(machine: &mut ModelB, budget: u32) {
    let result = machine.run(budget, || false).unwrap();
    assert_eq!(result.reason, StopReason::Budget);
}

fn screen(machine: &ModelB) -> String {
    let mut text = String::new();
    for row in machine.ram()[SCREEN].chunks_exact(40) {
        for byte in row {
            let character = byte & 0x7f;
            text.push(if character.is_ascii_control() {
                ' '
            } else {
                char::from(character)
            });
        }
        text.push('\n');
    }
    text
}

fn prompt_after(screen: &str, marker: &str) -> bool {
    screen
        .find(marker)
        .is_some_and(|position| screen[position..].contains("\n>"))
}

fn observe(machine: &mut ModelB, ready: impl Fn(&str) -> bool) -> String {
    for _ in 0..20 {
        advance(machine, 100_000);
        let text = screen(machine);
        if ready(&text) {
            return text;
        }
    }
    panic!("Expected BBC guest screen was not observed within two million steps");
}

fn boot(machine: &mut ModelB, disc: Vec<u8>) {
    machine.mount_disc(disc).unwrap();
    assert!(machine.set_key(0, 0, true));
    machine.reset().unwrap();
    advance(machine, 350_000);
    assert!(machine.set_key(0, 0, false));
}

fn with_boot_commands(programme: &[u8], commands: &[u8]) -> Vec<u8> {
    let mut disc = dfs::package(programme, false).unwrap();
    disc[276] = u8::try_from(commands.len()).unwrap(); // !BOOT catalogue length
    disc[512..512 + commands.len()].copy_from_slice(commands);
    disc
}

#[test]
fn original_bbc_autoboot_and_recovery() {
    let mut machine = ModelB::power_on_original().unwrap();
    observe(&mut machine, |text| prompt_after(text, "BBC Computer 32K"));
    let frame = machine.original_frame().unwrap();
    assert_eq!((frame.width, frame.height), (240, 250));
    assert!(frame.pixels.contains(&7));

    let program = basic::compile(
        "10 MODE 7\n20 PRINT \"BBC ACCEPTANCE 42\"\n30 PRINT FNdouble(21)\n40 GOTO 60\n50 PRINT \"WRONG BRANCH\"\n60 PROCgreet\n70 END\n80 DEF FNdouble(n)=n*2\n90 DEF PROCgreet\n100 PRINT \"BBC PROC OK\"\n110 ENDPROC\n",
    )
    .unwrap();
    let disc = dfs::package(&program, false).unwrap();
    let mut missing = disc.clone();
    missing[16..23].copy_from_slice(b"ABSENT ");
    boot(&mut machine, missing);
    observe(&mut machine, |text| {
        text.contains("File not found") && !text.contains("BBC ACCEPTANCE")
    });
    boot(&mut machine, disc);
    let text = observe(&mut machine, |text| prompt_after(text, "BBC PROC OK"));
    assert!(text.contains("BBC ACCEPTANCE 42"));
    assert!(text.lines().any(|line| line.trim() == "42"));
    assert!(!text.contains("WRONG BRANCH"));

    // The assembly pathway also executes in the guest. LDA #byte, JSR OSWRCH; RTS.
    let mut program = Vec::new();
    for byte in b"BBC ASM OK\r\n" {
        program.extend_from_slice(&[0xa9, *byte, 0x20, 0xee, 0xff]);
    }
    program.push(0x60);
    boot(&mut machine, dfs::package(&program, true).unwrap());
    observe(&mut machine, |text| prompt_after(text, "BBC ASM OK"));
}

pub(crate) fn basic_control_and_data_observation(machine: &mut ModelB) {
    let programme = basic::compile(
        r#"10 MODE 7
20 A%=3
30 FOR I%=1 TO 3
40 A%=A%+I%
50 NEXT
60 GOSUB 200
70 IF A%=10 THEN PRINT "BBC LOOP OK" ELSE PRINT "WRONG LOOP"
80 READ N%,S$
90 PRINT S$
100 PRINT N%
110 RESTORE 180
120 READ N%
130 PRINT N%+1
140 FOR I%=2 TO 1:PRINT I%:NEXT
150 END
180 DATA 17,"BBC DATA OK"
200 A%=A%+1
210 RETURN
"#,
    )
    .unwrap();
    boot(machine, dfs::package(&programme, false).unwrap());
    let text = observe(machine, |text| {
        prompt_after(text, "BBC DATA OK") && text.lines().any(|line| line.trim() == "18")
    });
    assert!(prompt_after(&text, "BBC DATA OK"));
    assert!(text.contains("BBC LOOP OK"));
    assert!(text.lines().any(|line| line.trim() == "17"));
    assert_eq!(text.lines().filter(|line| line.trim() == "2").count(), 1);
    assert!(!text.contains("WRONG LOOP"));
}

#[test]
fn original_bbc_basic_control_and_data() {
    let mut machine = ModelB::power_on_original().unwrap();
    basic_control_and_data_observation(&mut machine);
}

pub(crate) fn basic_editor_observation(machine: &mut ModelB) {
    let commands = b"10 PRINT \"OLD\"\r20 PRINT \"REMOVED\"\r10 PRINT \"EDITED\"\r20\rLIST\rRUN\rNEW\rRUN\rPRINT \"AFTER NEW\"\r";
    boot(machine, with_boot_commands(&[0x0d, 0xff], commands));
    let text = observe(machine, |text| {
        text.lines().any(|line| line.trim() == "AFTER NEW")
    });
    assert!(
        text.lines()
            .any(|line| line.trim() == "10 PRINT \"EDITED\"")
    );
    assert_eq!(
        text.lines().filter(|line| line.trim() == "EDITED").count(),
        1
    );
    assert!(
        !text
            .lines()
            .any(|line| matches!(line.trim(), "OLD" | "REMOVED"))
    );
}

#[test]
fn original_bbc_basic_editor() {
    let mut machine = ModelB::power_on_original().unwrap();
    basic_editor_observation(&mut machine);
}

#[test]
fn original_bbc_recovers_after_programme_memory_is_overwritten() {
    let mut machine = ModelB::power_on_original().unwrap();
    let corrupted = [0x0d, 0, 10, 0, 0x0d, 0xff];
    let commands = b"10 PRINT \"ORIGINAL\"\r*LOAD PROGRAM\rGOTO 10\rRUN\rLIST\rNEW\r10 PRINT \"RECOVERED\"\rRUN\r";
    boot(&mut machine, with_boot_commands(&corrupted, commands));
    let text = observe(&mut machine, |text| {
        text.lines().any(|line| line.trim() == "RECOVERED")
    });
    assert_eq!(text.matches("Bad BASIC programme").count(), 3);
}

pub(crate) fn basic_input_and_escape_observation(machine: &mut ModelB) {
    let programme = basic::compile(
        "10 MODE 7\n20 INPUT N%,S$\n30 PRINT N%+1\n40 PRINT S$\n50 PRINT \"WAITING IN LOOP\"\n60 GOTO 60\n",
    )
    .unwrap();
    let commands = b"CHAIN \"PROGRAM\"\r41,\"CHECK BASIC INPUT\"\r";
    boot(machine, with_boot_commands(&programme, commands));
    let text = observe(machine, |text| text.contains("WAITING IN LOOP"));
    assert!(text.lines().any(|line| line.trim() == "42"));
    assert!(text.lines().any(|line| line.trim() == "CHECK BASIC INPUT"));
    assert!(machine.set_key(7, 0, true));
    observe(machine, |text| prompt_after(text, "Escape"));
    assert!(machine.set_key(7, 0, false));
}

#[test]
fn original_bbc_basic_input_and_escape() {
    let mut machine = ModelB::power_on_original().unwrap();
    basic_input_and_escape_observation(&mut machine);
}

fn mos_call(machine: &mut ModelB, vector: u16, a: u8, x: u8, y: u8) -> Registers {
    let [low, high] = vector.to_le_bytes();
    machine.board.ram[0x18f0..0x18f6].copy_from_slice(&[0x20, low, high, 0x4c, 0xf3, 0x18]);
    machine.cpu = Cpu::from_registers(Registers {
        pc: 0x18f0,
        a,
        x,
        y,
        sp: 0xf7,
        p: 0,
    });
    for _ in 0..20 {
        advance(machine, 10_000);
        if machine.registers().pc == 0x18f3 {
            return machine.registers();
        }
    }
    panic!("Guest MOS vector {vector:04X} did not return");
}

pub(crate) fn console_observation(machine: &mut ModelB) {
    observe(machine, |text| prompt_after(text, "BBC Computer 32K"));
    for byte in b"MOS VECTOR" {
        let state = mos_call(machine, 0xffee, *byte, 0x23, 0x45);
        assert_eq!((state.a, state.x, state.y), (*byte, 0x23, 0x45));
        assert_eq!(state.p & I, 0);
    }
    let line = mos_call(machine, 0xffe7, 0, 0x67, 0x89);
    assert_eq!((line.x, line.y, line.p & I), (0x67, 0x89, 0));
    assert!(screen(machine).contains("MOS VECTOR"));
    let state = mos_call(machine, 0xffee, b'X', 0x23, 0x45);
    assert_eq!((state.a, state.x, state.y), (b'X', 0x23, 0x45));
    assert!(screen(machine).lines().any(|line| line.starts_with('X')));
    mos_call(machine, 0xffee, 0x81, 0, 0);
    mos_call(machine, 0xffee, b'R', 0, 0);
    assert!(machine.ram()[SCREEN].windows(3).any(|cells| {
        cells[0] & 0x7f == b'X' && cells[1] & 0x7f == 1 && cells[2] & 0x7f == b'R'
    }));
}

#[test]
fn original_bbc_mos_console_and_timing() {
    let mut machine = ModelB::power_on_original().unwrap();
    console_observation(&mut machine);
    assert!(machine.original_frame().unwrap().pixels.contains(&1));

    let time = |machine: &mut ModelB| {
        mos_call(machine, 0xfff1, 1, 0x00, 0x17);
        u64::from_le_bytes([
            machine.ram()[0x1700],
            machine.ram()[0x1701],
            machine.ram()[0x1702],
            machine.ram()[0x1703],
            machine.ram()[0x1704],
            0,
            0,
            0,
        ])
    };
    let start = time(&mut machine);
    advance(&mut machine, 40_000);
    assert!(time(&mut machine) > start);

    assert!(machine.set_key(4, 1, true)); // A
    let key = mos_call(&mut machine, 0xffe0, 0, 0x61, 0x33);
    assert!(matches!(key.a, b'a' | b'A'));
    assert_eq!((key.x, key.y, key.p & C), (0x61, 0x33, 0));
    assert!(machine.set_key(4, 1, false));
    assert!(machine.set_key(7, 0, true)); // Escape
    let escape = mos_call(&mut machine, 0xffe0, 0, 0x61, 0x33);
    assert_eq!(
        (escape.a, escape.x, escape.y, escape.p & C),
        (27, 0x61, 0x33, C)
    );
}

#[test]
fn original_bbc_osword_rejects_device_and_wrapping_pointers() {
    let mut machine = ModelB::power_on_original().unwrap();
    observe(&mut machine, |text| prompt_after(text, "BBC Computer 32K"));

    for (operation, low, high) in [
        (0, 0x44, 0xfe),
        (0, 0xff, 0xff),
        (1, 0x13, 0),
        (1, 0xfc, 0x7b),
        (1, 0x44, 0xfe),
        (1, 0xfe, 0xff),
    ] {
        let result = mos_call(&mut machine, 0xfff1, operation, low, high);
        assert_eq!((result.a, result.x, result.y, result.p & C), (0, low, 0, C));
    }

    machine.board.ram[0x1700..0x1705].copy_from_slice(&[0xff, 0x7b, 1, 32, 126]);
    let result = mos_call(&mut machine, 0xfff1, 0, 0, 0x17);
    assert_eq!(result.p & C, C);
    assert_eq!(machine.ram()[0x7bff], 0);

    // A zero-character line uses exactly one byte for its trailing return.
    machine.board.ram[0x1702] = 0;
    assert!(machine.set_key(4, 9, true));
    let result = mos_call(&mut machine, 0xfff1, 0, 0, 0x17);
    assert_eq!((result.y, result.p & C), (0, 0));
    assert_eq!(machine.ram()[0x7bff], 13);
}

pub(crate) fn file_observation(machine: &mut ModelB) {
    let payload = b"MOS FILE PAYLOAD";
    machine
        .mount_disc(dfs::package(payload, true).unwrap())
        .unwrap();
    observe(machine, |text| prompt_after(text, "BBC Computer 32K"));

    // Open PROGRAM by name. The exact channel number is implementation-defined.
    machine.board.ram[0x1700..0x1708].copy_from_slice(b"PROGRAM\r");
    let channel = mos_call(machine, 0xffce, 0x40, 0x00, 0x17).a;
    assert_ne!(channel, 0);
    for byte in payload {
        let next = mos_call(machine, 0xffd7, 0, 0, channel);
        assert_eq!((next.a, next.p & C), (*byte, 0));
    }
    let eof = mos_call(machine, 0xffd7, 0, 0, channel);
    assert_eq!((eof.a, eof.p & C), (0xfe, C));
    mos_call(machine, 0xffce, 0, 0, channel);

    // The OSFILE block uses the supplied load address because byte six is zero.
    for (address_page, ioproc) in [(0x1a, 0), (0x1b, 0xff)] {
        let mut block = [0; 18];
        block[..6].copy_from_slice(&[0x00, 0x17, 0x00, address_page, ioproc, ioproc]);
        machine.board.ram[0x1720..0x1732].copy_from_slice(&block);
        let loaded = mos_call(machine, 0xffdd, 0xff, 0x20, 0x17);
        let address = usize::from(address_page) * 256;
        assert_eq!(loaded.a, 1);
        assert_eq!(&machine.ram()[address..address + payload.len()], payload);
    }

    machine.board.ram[0x1700..0x1704].copy_from_slice(b"CAT\r");
    mos_call(machine, 0xfff7, 0, 0, 0x17);
    let catalogue = screen(machine);
    assert!(catalogue.contains("PROGRAM") && catalogue.contains("!BOOT"));

    machine.board.ram[0x1700..0x170b].copy_from_slice(b"EXEC !BOOT\r");
    mos_call(machine, 0xfff7, 0, 0, 0x17);
    for byte in b"MODE 7\r" {
        let next = mos_call(machine, 0xffe0, 0, 0, 0);
        assert_eq!((next.a, next.p & C), (*byte, 0));
    }
}

#[test]
fn original_bbc_mos_file() {
    let mut machine = ModelB::power_on_original().unwrap();
    file_observation(&mut machine);
}

#[test]
fn original_bbc_mode4_uses_guest_coordinates_and_preserves_programme_ram() {
    let mut machine = ModelB::power_on_original().unwrap();
    observe(&mut machine, |text| prompt_after(text, "BBC Computer 32K"));
    machine.board.ram[0x57ff] = 0xa5;
    let vdu = |machine: &mut ModelB, bytes: &[u8]| {
        for &byte in bytes {
            mos_call(machine, 0xffee, byte, 0, 0);
        }
    };
    vdu(&mut machine, &[22, 4]);
    let himem = mos_call(&mut machine, 0xfff4, 132, 0, 0);
    assert_eq!((himem.x, himem.y), (0, 0x58));
    vdu(&mut machine, &[25, 4, 0, 0, 0, 0]); // MOVE 0,0
    vdu(&mut machine, &[25, 5, 255, 4, 255, 3]); // DRAW 1279,1023
    vdu(&mut machine, &[25, 69, 128, 2, 4, 2]); // PLOT 69,640,516
    vdu(&mut machine, &[19, 1, 1, 0, 0, 0]); // Make logical foreground red.
    vdu(&mut machine, &[31, 1, 7, b'A']);
    let image = machine.original_frame().unwrap();
    assert_eq!((image.width, image.height), (320, 256));
    assert_eq!(image.pixels[319], 1);
    assert_eq!(image.pixels[255 * 320], 1);
    assert_eq!(image.pixels[126 * 320 + 160], 1);
    assert!(image.pixels[57 * 320 + 8..57 * 320 + 16].contains(&1));

    vdu(&mut machine, &[25, 5, 0, 5, 0, 0]); // Invalid X=1280.
    assert_eq!(machine.original_frame().unwrap(), image);
    assert_eq!(machine.ram()[0x57ff], 0xa5);
    assert_eq!(mos_call(&mut machine, 0xfff1, 1, 0, 0x58).p & C, C);
    vdu(&mut machine, &[16]);
    assert!(
        machine
            .original_frame()
            .unwrap()
            .pixels
            .iter()
            .all(|&pixel| pixel == 0)
    );
    vdu(&mut machine, &[22, 7, b'R']);
    let text = machine.original_frame().unwrap();
    assert_eq!((text.width, text.height), (240, 250));
    assert_eq!(machine.ram()[0x7c00], b'R');
}

#[test]
fn original_bbc_osword_sound_has_expected_pitch_duration_and_escape_mute() {
    let mut machine = ModelB::power_on_original().unwrap();
    observe(&mut machine, |text| prompt_after(text, "BBC Computer 32K"));
    assert_eq!(mos_call(&mut machine, 0xfff1, 7, 0x44, 0xfe).p & C, C);
    machine.board.ram[0x1720..0x1728].copy_from_slice(&[1, 0, 0xf1, 0xff, 88, 0, 20, 0]);
    machine.take_audio();
    assert_eq!(mos_call(&mut machine, 0xfff1, 7, 0x20, 0x17).p & C, 0);
    let mut pcm = machine.take_audio();
    for _ in 0..40 {
        machine.advance(60_000, || false).unwrap();
        pcm.extend(machine.take_audio());
    }
    let first = pcm.iter().position(|&sample| sample != 0).unwrap();
    let last = pcm.iter().rposition(|&sample| sample != 0).unwrap();
    let note = &pcm[first..=last];
    assert!((43_650..44_550).contains(&note.len()));
    let crossings: Vec<_> = note
        .windows(2)
        .enumerate()
        .filter_map(|(index, pair)| (pair[0] < 0 && pair[1] > 0).then_some(index))
        .collect();
    assert!(crossings.len() > 3);
    // Exclude the initial phase, when the PSG can be completing the old count.
    let samples_between_edges = crossings.last().unwrap() - crossings[1];
    let measured = (crossings.len() - 2) * usize::try_from(AUDIO_SAMPLE_RATE).unwrap();
    assert!((439 * samples_between_edges..441 * samples_between_edges).contains(&measured));
    assert!(!pcm[last + 1..].is_empty());

    assert_eq!(mos_call(&mut machine, 0xfff1, 7, 0x20, 0x17).p & C, 0);
    assert!(machine.take_audio().iter().any(|&sample| sample != 0));
    mos_call(&mut machine, 0xfff4, 125, 0, 0);
    assert_eq!(mos_call(&mut machine, 0xfff4, 126, 0, 0).x, 0xff);
    machine.take_audio();
    machine.advance(80_000, || false).unwrap();
    assert!(machine.take_audio().iter().all(|&sample| sample == 0));
}

fn start_sound_queue() -> (ModelB, Vec<i16>) {
    let programme = basic::compile(
        "10 SOUND 1,-15,88,20\n\
         20 SOUND 1,-15,40,2\n\
         30 SOUND 1,-15,136,2\n\
         40 SOUND 1,-15,64,2\n\
         50 SOUND 1,-15,184,2\n\
         60 PRINT \"QUEUE READY\"\n\
         70 SOUND 1,-15,112,2\n\
         80 PRINT \"QUEUE DONE\"\n",
    )
    .unwrap();
    let mut machine = ModelB::power_on_original().unwrap();
    machine
        .mount_disc(dfs::package(&programme, false).unwrap())
        .unwrap();
    assert!(machine.set_key(0, 0, true));
    machine.reset().unwrap();
    machine.advance(40_000, || false).unwrap();
    assert!(machine.set_key(0, 0, false));
    let mut pcm = machine.take_audio();
    for _ in 0..17 {
        machine.advance(40_000, || false).unwrap();
        pcm.extend(machine.take_audio());
    }
    let text = screen(&machine);
    assert!(text.contains("QUEUE READY"), "{text}");
    assert!(!text.contains("QUEUE DONE"), "{text}");
    (machine, pcm)
}

#[test]
fn original_bbc_sound_waits_for_room_and_plays_every_note_in_order() {
    let (mut machine, mut pcm) = start_sound_queue();
    for _ in 0..72 {
        machine.advance(40_000, || false).unwrap();
        pcm.extend(machine.take_audio());
    }
    assert!(prompt_after(&screen(&machine), "QUEUE DONE"));

    let first = pcm.iter().position(|&sample| sample != 0).unwrap();
    let last = pcm.iter().rposition(|&sample| sample != 0).unwrap();
    assert!((65_600..66_500).contains(&(last - first + 1)));
    let sample_rate = usize::try_from(AUDIO_SAMPLE_RATE).unwrap();
    let starts = [0, 10, 11, 12, 13, 14];
    for (start, pitch) in starts.into_iter().zip([440, 220, 880, 311, 1760, 622]) {
        // Use the middle 60 ms of each note, away from IRQ phase and PSG edges.
        let start = first + sample_rate * (start * 10 + 2) / 100;
        let window = &pcm[start..start + sample_rate * 6 / 100];
        let crossings = window
            .windows(2)
            .filter(|pair| pair[0] < 0 && pair[1] > 0)
            .count();
        assert!(
            crossings.abs_diff(pitch * 6 / 100) <= 2,
            "{pitch} Hz, {crossings} crossings"
        );
    }
}

#[test]
fn original_bbc_escape_releases_a_full_sound_queue_and_cancels_pending_notes() {
    let (mut machine, _) = start_sound_queue();
    assert!(machine.set_key(7, 0, true));
    machine.advance(40_000, || false).unwrap();
    assert!(machine.set_key(7, 0, false));
    machine.take_audio();

    let text = observe(&mut machine, |text| prompt_after(text, "Escape"));
    assert!(!text.contains("QUEUE DONE"));
    machine.take_audio();
    for _ in 0..56 {
        machine.advance(40_000, || false).unwrap();
        assert!(machine.take_audio().iter().all(|&sample| sample == 0));
    }
}

#[test]
fn original_bbc_sound_returns_if_the_guest_disables_or_bypasses_the_mos_clock() {
    let mut machine = ModelB::power_on_original().unwrap();
    observe(&mut machine, |text| prompt_after(text, "BBC Computer 32K"));
    // LDA #0; STA &FE4B; RTS. A guest may independently reconfigure system T1.
    machine.board.ram[0x1700..0x1706].copy_from_slice(&[0xa9, 0, 0x8d, 0x4b, 0xfe, 0x60]);
    mos_call(&mut machine, 0x1700, 0, 0, 0);
    machine.board.ram[0x1720..0x1728].copy_from_slice(&[1, 0, 0xf1, 0xff, 88, 0, 20, 0]);
    for _ in 0..5 {
        assert_eq!(mos_call(&mut machine, 0xfff1, 7, 0x20, 0x17).p & C, 0);
    }
    let start = machine.cycles();
    assert_eq!(mos_call(&mut machine, 0xfff1, 7, 0x20, 0x17).p & (C | I), C);
    assert!(machine.cycles() - start < 60_000);

    // The active IRQ can acknowledge continuous T1 while bypassing the MOS
    // duration update. Redirect IRQ1V to PHA; LDA &FE44; PLA; RTI.
    machine.board.ram[0x1701] = 0x40;
    mos_call(&mut machine, 0x1700, 0, 0, 0);
    let original_irq = [machine.board.ram[0x0204], machine.board.ram[0x0205]];
    machine.board.ram[0x1700..0x1706].copy_from_slice(&[0x48, 0xad, 0x44, 0xfe, 0x68, 0x40]);
    machine.board.ram[0x0204..0x0206].copy_from_slice(&[0x00, 0x17]);
    let start = machine.cycles();
    assert_eq!(mos_call(&mut machine, 0xfff1, 7, 0x20, 0x17).p & (C | I), C);
    assert!((100_000..400_000).contains(&(machine.cycles() - start)));

    machine.board.ram[0x0204..0x0206].copy_from_slice(&original_irq);
    machine.board.ram[0x1720] = 17;
    machine.board.ram[0x1726] = 0;
    assert_eq!(mos_call(&mut machine, 0xfff1, 7, 0x20, 0x17).p & C, 0);
    machine.take_audio();
    machine.advance(80_000, || false).unwrap();
    assert!(machine.take_audio().iter().all(|&sample| sample == 0));
    machine.board.ram[0x1720] = 1;
    machine.board.ram[0x1726] = 2;
    assert_eq!(mos_call(&mut machine, 0xfff1, 7, 0x20, 0x17).p & C, 0);
    assert!(machine.take_audio().iter().any(|&sample| sample != 0));
}
