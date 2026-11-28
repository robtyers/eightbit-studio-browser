use super::*;
use eightbit_mos6502_core::StopReason;

fn mos(reset: &[u8]) -> Rom {
    let mut rom = Box::new([0xea; ROM_SIZE]);
    rom[..reset.len()].copy_from_slice(reset);
    rom[0x3ffc..0x3ffe].copy_from_slice(&0xc000u16.to_le_bytes());
    rom
}

#[test]
fn reset_vector_runs_guest_code_and_rom_selection_mirrors_four_sockets() {
    let code = [
        0xa9, 0x0f, // LDA #$0f
        0x8d, 0x30, 0xfe, // STA $fe30 (select socket 3)
        0xad, 0x00, 0x80, // LDA $8000
        0x8d, 0x00, 0x19, // STA $1900
        0xa9, 0, // LDA #0
        0x8d, 0x00, 0x80, // STA $8000 (ROM cannot be changed)
        0xad, 0x00, 0x80, // LDA $8000
    ];
    let bank = Box::new([0x5a; ROM_SIZE]);
    let mut machine = ModelB::power_on(mos(&code), [None, None, None, Some(bank)]).unwrap();
    assert_eq!(machine.registers().pc, 0xc000);
    assert_eq!(machine.cycles(), 7);
    let run = machine.run(7, || false).unwrap();
    assert_eq!(run.reason, StopReason::Budget);
    assert_eq!(machine.registers().a, 0x5a);
    assert_eq!(machine.ram()[0x1900], 0x5a);

    machine.board.system_via.write(14, 0xc0);
    machine.board.user_via.write(14, 0x81);
    machine.reset().unwrap();
    assert_eq!(machine.registers().pc, 0xc000);
    assert_eq!(machine.ram()[0x1900], 0x5a);
    assert_eq!(machine.board.read(0x8000).unwrap(), 0xff);
    assert_eq!(machine.board.read(0xfe4e).unwrap(), 0xc0);
    assert_eq!(machine.board.read(0xfe6e).unwrap(), 0x80);
    let elapsed = machine.cycles();
    let cancelled = machine.run(10, || true).unwrap();
    assert_eq!(cancelled.reason, StopReason::Cancelled);
    assert_eq!(cancelled.steps, 0);
    assert_eq!(machine.cycles(), elapsed);
}

#[test]
fn extension_and_via_accesses_stretch_with_phase_and_hide_mos_bytes() {
    let mut board = Board::new(mos(&[]), [None, None, None, None]);
    assert_eq!(board.read(0xfe40).unwrap(), 0xff);
    assert_eq!(board.cycles, 2);
    assert_eq!(board.read(0xff00).unwrap(), 0xea);
    assert_eq!(board.cycles, 3);
    assert_eq!(board.read(0xfc00).unwrap(), 0xff);
    assert_eq!(board.cycles, 6);
    assert_eq!(board.read(0xfbff).unwrap(), 0xea);
    assert_eq!(board.read(0xfd00).unwrap(), 0xff);
    assert_eq!(board.cycles, 10);
}

#[test]
fn inactive_serial_and_tube_report_their_own_idle_bus_values() {
    let mut board = Board::new(mos(&[]), [None, None, None, None]);
    board.write(0xfe08, 0x03).unwrap(); // ACIA master reset
    board.write(0xfe08, 0xd5).unwrap(); // Enable receiver interrupts
    assert_eq!(board.read(0xfe08).unwrap(), 0x02);
    assert_eq!(board.read(0xfe0e).unwrap(), 0x02);
    assert!(!board.interrupt_lines().unwrap().irq);
    board.write(0xfee0, 0x81).unwrap();
    assert_eq!(board.read(0xfee0).unwrap(), 0xfe);
    assert_eq!(board.read(0xfee1).unwrap(), 0xfe);
    assert_eq!(board.read(0xfc00).unwrap(), 0xff);
}

#[test]
fn keyboard_has_automatic_ca2_interrupt_and_directed_read() {
    let mut machine = ModelB::power_on(mos(&[]), [None, None, None, None]).unwrap();
    assert!(!machine.set_key(8, 2, true));
    assert!(!machine.set_key(4, 10, true));
    assert!(machine.set_key(0, 2, true));
    let board = &mut machine.board;
    board.write(0xfe4c, 4).unwrap(); // Rising CA2
    board.write(0xfe4e, 0x81).unwrap(); // Enable CA2 interrupt
    for _ in 0..32 {
        board.read(0).unwrap();
    }
    assert!(!board.interrupt_lines().unwrap().irq);

    assert!(machine.set_key(4, 2, true));
    let board = &mut machine.board;
    for _ in 0..32 {
        board.read(0).unwrap();
    }
    assert!(board.interrupt_lines().unwrap().irq);
    board.write(0xfe42, 0x0f).unwrap(); // Latch pins become outputs
    board.write(0xfe40, 3).unwrap(); // Addressable latch clears keyboard bit 3
    board.write(0xfe43, 0x7f).unwrap(); // Only keyboard result pin is an input
    board.write(0xfe41, 0x42).unwrap();
    assert_eq!(board.read(0xfe4f).unwrap(), 0xc2);
    board.write(0xfe41, 0x43).unwrap();
    assert_eq!(board.read(0xfe4f).unwrap(), 0x43);
    assert!(!board.interrupt_lines().unwrap().irq);
    assert!(machine.set_key(4, 2, false));
    machine.board.write(0xfe41, 0x42).unwrap();
    assert_eq!(machine.board.read(0xfe41).unwrap(), 0x42);

    machine.board.write(0xfe43, 0xff).unwrap();
    machine.board.write(0xfe4f, 0xc2).unwrap();
    assert_eq!(machine.board.read(0xfe4f).unwrap(), 0x42);
    assert!(machine.set_key(4, 2, true));
    assert_eq!(machine.board.read(0xfe4f).unwrap(), 0xc2);
}

#[test]
fn via_latch_programmes_the_four_bitmap_wrap_addresses() {
    let mut board = Board::new(mos(&[]), [None, None, None, None]);
    board.write(0xfe42, 0x0f).unwrap();
    for (q5, q4, expected) in [
        (5, 4, 0x4000),
        (5, 12, 0x6000),
        (13, 4, 0x5800),
        (13, 12, 0x3000),
    ] {
        board.write(0xfe40, q5).unwrap();
        board.write(0xfe40, q4).unwrap();
        assert_eq!(board.bitmap_wrap(), expected);
    }
}

#[test]
fn system_via_strobes_psg_data_and_pcm_is_bounded() {
    let mut machine = ModelB::power_on(mos(&[]), [None, None, None, None]).unwrap();
    let board = &mut machine.board;
    board.write(0xfe42, 0x0f).unwrap(); // Drive IC32 controls on PB0–3.
    board.write(0xfe40, 8).unwrap(); // Inactive sound write strobe.
    board.write(0xfe43, 0xff).unwrap(); // Drive all eight slow bus lines.

    let strobe = |board: &mut Board, value, hold| {
        board.write(0xfe4f, value).unwrap();
        board.write(0xfe40, 0).unwrap();
        for _ in 0..hold {
            board.read(0).unwrap();
        }
        board.write(0xfe40, 8).unwrap();
    };
    strobe(board, 0x8c, 16);
    strobe(board, 0x11, 16); // Divider 284: approximately 440 Hz.
    strobe(board, 0x90, 0); // Short write does not take the voice out of mute.
    for _ in 0..4000 {
        board.read(0).unwrap();
    }
    assert!(machine.take_audio().iter().all(|&sample| sample == 0));

    strobe(&mut machine.board, 0x90, 16);
    for _ in 0..250_000 {
        machine.board.read(0).unwrap();
    }
    let samples = machine.take_audio();
    assert_eq!(samples.len(), 4096);
    assert!(samples.contains(&7200));
    assert!(samples.contains(&-7200));
    let upward = samples
        .windows(2)
        .filter(|pair| pair[0] < 0 && pair[1] > 0)
        .count();
    assert!((40..=42).contains(&upward));
    assert!(machine.take_audio().is_empty());

    strobe(&mut machine.board, 0x9f, 16);
    machine.take_audio();
    for _ in 0..4000 {
        machine.board.read(0).unwrap();
    }
    assert!(machine.take_audio().iter().all(|&sample| sample == 0));
}

#[test]
fn user_via_interrupt_reaches_guest_and_read_acknowledges_it() {
    let code = [
        0xa9, 0xc0, 0x8d, 0x6e, 0xfe, // Enable user VIA T1 IRQ
        0xa9, 0x04, 0x8d, 0x64, 0xfe, // T1 low latch
        0xa9, 0x00, 0x8d, 0x65, 0xfe, // Start T1
        0x58, // CLI
        0x4c, 0x10, 0xc0, // Loop until IRQ
    ];
    let mut rom = mos(&code);
    rom[0x0100..0x0106].copy_from_slice(&[0xad, 0x64, 0xfe, 0xe6, 0x91, 0x40]);
    rom[0x3ffe..].copy_from_slice(&0xc100u16.to_le_bytes());
    let mut machine = ModelB::power_on(rom, [None, None, None, None]).unwrap();
    let run = machine.run(100, || false).unwrap();
    assert_eq!(machine.ram()[0x91], 1);
    assert_eq!(machine.registers().pc, 0xc010);
    assert!(machine.cycles() > run.cycles + 7);
}

#[test]
fn generated_ssd_sector_is_read_by_guest_nmi_handler() {
    let code = [
        0xa2, 0x00, // LDX #0
        0xa9, 0x7a, 0x8d, 0x80, 0xfe, // Write Special Register
        0xa9, 0x17, 0x8d, 0x81, 0xfe, // Mode register
        0xa9, 0xc1, 0x8d, 0x81, 0xfe, // Non-DMA mode
        0xa9, 0x53, 0x8d, 0x80, 0xfe, // Read Data, drive 0
        0xa9, 0x00, 0x8d, 0x81, 0xfe, // Track 0
        0xa9, 0x00, 0x8d, 0x81, 0xfe, // Sector 0
        0xa9, 0x21, 0x8d, 0x81, 0xfe, // One 256-byte sector
        0x4c, 0x25, 0xc0, // Loop during the transfer
    ];
    let handler = [
        0x48, 0xad, 0x80, 0xfe, 0x29, 0x04, 0xf0, 0x09, // PHA; branch if no data request
        0xad, 0x84, 0xfe, 0x9d, 0x00, 0x20, 0xe8, 0x68,
        0x40, // Read data; STA $2000,X; INX; PLA; RTI
        0xad, 0x81, 0xfe, 0x85, 0x91, 0xe6, 0x90, 0x68,
        0x40, // Acknowledge result; increment done counter
    ];
    let mut rom = mos(&code);
    rom[0x0100..0x0100 + handler.len()].copy_from_slice(&handler);
    rom[0x3ffa..0x3ffc].copy_from_slice(&0xc100u16.to_le_bytes());
    let mut machine = ModelB::power_on(rom, [None, None, None, None]).unwrap();
    let disc = crate::dfs::package(&[0x60], true).unwrap();
    machine.mount_disc(disc.clone()).unwrap();
    machine.run(16_000, || false).unwrap();
    assert_eq!(machine.ram()[0x90], 1);
    assert_eq!(machine.ram()[0x91], 0);
    assert_eq!(machine.ram()[0x2000..0x2100], disc[..256]);
}
