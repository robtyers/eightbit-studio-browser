//! Acorn 8271 non-DMA SSD development subset.
//!
//! Register and command facts: Intel 8271/8271-6 datasheet AFN-00223B and
//! Acorn BBC Microcomputer Service Manual (1985), §3.10.
//! Sector contents are modelled directly from the fixed SSD geometry. Transfer
//! events use deterministic board clocks; flux, rotation, motor and precise
//! command/seek timing require separate qualification.

use crate::dfs::{IMAGE_SIZE, catalogue};
use eightbit_source_core::{Result, error};

const TRACKS: u8 = 80;
const SECTORS_PER_TRACK: u8 = 10;
const SECTOR_BYTES: usize = 256;
const BYTE_PERIOD: u16 = 128;

const BUSY: u8 = 0x80;
const COMMAND_FULL: u8 = 0x40;
const PARAMETER_FULL: u8 = 0x20;
const RESULT_FULL: u8 = 0x10;
const INTERRUPT: u8 = 0x08;
const DATA_REQUEST: u8 = 0x04;

const SUCCESS: u8 = 0x00;
const LATE_DATA: u8 = 0x0a;
const NOT_READY: u8 = 0x10;
const WRITE_PROTECTED: u8 = 0x12;
const WRITE_FAULT: u8 = 0x16;
const SECTOR_NOT_FOUND: u8 = 0x18;
// A deterministic command-error result for paths outside this subset.
const UNSUPPORTED: u8 = 0x1e;

const DRIVE_ZERO: u8 = 0x40;
const DRIVE_SELECT: u8 = 0xc0;
const SIDE_SELECT: u8 = 0x20;
const DRIVE_WRITE_PROTECTED: u8 = 0x10;
const DRIVE_ZERO_READY: u8 = 0x08;
const DRIVE_TRACK_ZERO: u8 = 0x04;

struct Command {
    byte: u8,
    buffer_full: u8,
    received: usize,
    expected: usize,
    parameters: [u8; 5],
}

#[derive(Default)]
enum Phase {
    #[default]
    Idle,
    Command(Command),
    Seek {
        track: u8,
        cycles: u16,
    },
    Transfer {
        start: usize,
        length: usize,
        position: usize,
        cycles: u16,
        request: bool,
        write: Option<Vec<u8>>,
    },
    Result {
        value: u8,
        interrupt: bool,
    },
}

enum MountedDisc {
    ReadOnly(Vec<u8>),
    Working(Vec<u8>),
}

impl MountedDisc {
    fn bytes(&self) -> &[u8] {
        match self {
            Self::ReadOnly(bytes) | Self::Working(bytes) => bytes,
        }
    }
}

pub(super) struct Disc {
    image: Option<MountedDisc>,
    phase: Phase,
    reset_held: bool,
    not_ready: bool,
    mode: u8,
    drive_control: u8,
    track: [u8; 2],
    head_track: u8,
    bad_tracks: [[u8; 2]; 2],
}

impl Disc {
    pub(super) fn new() -> Self {
        Self {
            image: None,
            phase: Phase::Idle,
            reset_held: false,
            not_ready: false,
            mode: 0xc0,
            drive_control: 0,
            track: [0; 2],
            head_track: 0,
            bad_tracks: [[0xff; 2]; 2],
        }
    }

    pub(super) fn reset(&mut self) {
        let image = self.image.take();
        let head_track = self.head_track;
        *self = Self::new();
        self.image = image;
        self.head_track = head_track;
    }

    /// Admit the fixed raw geometry. The caller owns source/media provenance.
    pub(super) fn mount(&mut self, image: Vec<u8>) -> Result<()> {
        if image.len() != IMAGE_SIZE {
            return Err(error(
                "DBBC201",
                "BBC Model B requires an 80-track, single-sided SSD",
            ));
        }
        self.replace(MountedDisc::ReadOnly(image));
        Ok(())
    }

    pub(super) fn mount_working(&mut self, image: Vec<u8>) -> Result<()> {
        catalogue(&image)?;
        self.replace(MountedDisc::Working(image));
        Ok(())
    }

    pub(super) fn enable_writes(&mut self) -> Result<()> {
        let (bytes, writable) = self.snapshot()?;
        if !writable {
            catalogue(bytes)?;
            // The mounted Vec is already detached from its source. Retain the
            // controller phase and its result/NMI when changing write policy.
            if let Some(disc) = &mut self.image
                && let MountedDisc::ReadOnly(bytes) = disc
            {
                *disc = MountedDisc::Working(std::mem::take(bytes));
            }
        }
        Ok(())
    }

    fn replace(&mut self, image: MountedDisc) {
        self.image = Some(image);
        self.phase = Phase::Idle;
        self.not_ready = false;
    }

    pub(super) fn snapshot(&self) -> Result<(&[u8], bool)> {
        if self.reset_held || self.status() & BUSY != 0 {
            return Err(error(
                "DBBC202",
                "Wait for the BBC disc transfer to complete",
            ));
        }
        let image = self
            .image
            .as_ref()
            .ok_or_else(|| error("DBBC203", "No BBC disc is mounted"))?;
        Ok((image.bytes(), matches!(image, MountedDisc::Working(_))))
    }

    pub(super) fn eject(&mut self) {
        self.image = None;
        self.phase = Phase::Idle;
        self.not_ready = false;
    }

    pub(super) fn nmi(&self) -> bool {
        self.status() & INTERRUPT != 0
    }

    fn status(&self) -> u8 {
        match &self.phase {
            Phase::Idle => 0,
            Phase::Command(command) => BUSY | command.buffer_full,
            Phase::Seek { .. } | Phase::Transfer { request: false, .. } => BUSY,
            Phase::Transfer { request: true, .. } => BUSY | INTERRUPT | DATA_REQUEST,
            Phase::Result { interrupt, .. } => RESULT_FULL | (u8::from(*interrupt) << 3),
        }
    }

    pub(super) fn read(&mut self, address: u16) -> u8 {
        match address & 7 {
            0 => self.status(),
            1 => {
                let Phase::Result { value, .. } = self.phase else {
                    return 0xff;
                };
                self.phase = Phase::Idle;
                value
            }
            4..=7 => {
                let Phase::Transfer {
                    start,
                    position,
                    request,
                    write: None,
                    ..
                } = &mut self.phase
                else {
                    return 0xff;
                };
                if !*request {
                    return 0xff;
                }
                *request = false;
                let value = self
                    .image
                    .as_ref()
                    .and_then(|disc| disc.bytes().get(*start + *position))
                    .copied();
                *position += 1;
                value.unwrap_or(0xff)
            }
            _ => 0xff,
        }
    }

    pub(super) fn write(&mut self, address: u16, value: u8) {
        let register = address & 7;
        if register == 2 {
            if value & 1 != 0 {
                self.reset();
                self.reset_held = true;
            } else {
                self.reset_held = false;
            }
            return;
        }
        if self.reset_held {
            return;
        }
        match register {
            0 if self.status() & BUSY == 0 => {
                let expected = match value & 0x3f {
                    0x0a | 0x0e | 0x3a => 2,
                    0x0b | 0x0f | 0x13 | 0x17 => 3,
                    0x23 => 5,
                    0x29 | 0x3d => 1,
                    0x35 => 4,
                    _ => 0,
                };
                self.phase = Phase::Command(Command {
                    byte: value,
                    buffer_full: COMMAND_FULL,
                    received: 0,
                    expected,
                    parameters: [0; 5],
                });
            }
            1 => {
                if let Phase::Command(command) = &mut self.phase
                    && command.received < command.expected
                {
                    command.parameters[command.received] = value;
                    command.buffer_full |= PARAMETER_FULL;
                }
            }
            4..=7 => {
                if let Phase::Transfer {
                    position,
                    request,
                    write: Some(data),
                    ..
                } = &mut self.phase
                    && *request
                {
                    data.push(value);
                    *position += 1;
                    *request = false;
                }
            }
            _ => {}
        }
    }

    /// Advance one elapsed 2 MHz board cycle.
    pub(super) fn tick(&mut self) {
        match &mut self.phase {
            Phase::Command(command) => {
                if command.buffer_full & PARAMETER_FULL != 0 {
                    command.received += 1;
                }
                command.buffer_full = 0;
                if command.received == command.expected {
                    let byte = command.byte;
                    let parameters = command.parameters;
                    self.phase = self.execute(byte, parameters);
                }
            }
            Phase::Seek { track, cycles } => {
                *cycles -= 1;
                if *cycles == 0 {
                    self.track[0] = *track;
                    self.head_track = *track;
                    self.phase = result(SUCCESS, true);
                }
            }
            Phase::Transfer {
                start,
                position,
                length,
                cycles,
                request,
                write,
            } => {
                *cycles -= 1;
                if *cycles == 0 {
                    if *request {
                        self.phase = result(LATE_DATA, true);
                    } else if *position == *length {
                        // Commit all bytes in a completed command together. In particular,
                        // a two-sector catalogue write cannot leave names and metadata split.
                        let code = if let Some(data) = write {
                            match &mut self.image {
                                Some(MountedDisc::Working(image)) => {
                                    image[*start..*start + *length].copy_from_slice(data);
                                    SUCCESS
                                }
                                _ => WRITE_FAULT,
                            }
                        } else {
                            SUCCESS
                        };
                        self.phase = result(code, true);
                    } else {
                        *request = true;
                        *cycles = BYTE_PERIOD;
                    }
                }
            }
            Phase::Idle | Phase::Result { .. } => {}
        }
    }

    fn execute(&mut self, command: u8, [first, second, third, fourth, _]: [u8; 5]) -> Phase {
        let selected = command & DRIVE_SELECT;
        match command & 0x3f {
            0x2c => {
                self.select_drive(selected);
                let status = self.drive_status();
                self.not_ready = false;
                result(status, false)
            }
            0x35 => match first {
                // Setup accepts timing parameters. This model uses fixed board-clock delays.
                0x0d => Phase::Idle,
                0x10 | 0x18 => {
                    let drive = usize::from(first == 0x18);
                    self.bad_tracks[drive] = [second, third];
                    self.track[drive] = fourth;
                    Phase::Idle
                }
                _ => result(UNSUPPORTED, true),
            },
            0x3a => self.write_special(first, second),
            0x3d => self.read_special(first),
            0x0a | 0x0b | 0x0e | 0x0f | 0x13 | 0x17 | 0x23 | 0x29 => {
                self.select_drive(selected);
                if selected != DRIVE_ZERO || self.image.is_none() || self.not_ready {
                    self.not_ready |= selected == DRIVE_ZERO;
                    return result(NOT_READY, true);
                }
                self.execute_drive(command & 0x3f, first, second, third)
            }
            _ => result(UNSUPPORTED, true),
        }
    }

    fn select_drive(&mut self, selected: u8) {
        if selected != self.drive_control & DRIVE_SELECT {
            // Retain the optional output but clear the previous drive's control lines.
            self.drive_control = (self.drive_control & SIDE_SELECT) | selected;
        }
    }

    fn execute_drive(&mut self, opcode: u8, track: u8, sector: u8, geometry: u8) -> Phase {
        match opcode {
            0x0a | 0x0b | 0x0e | 0x0f | 0x23
                if !matches!(self.image, Some(MountedDisc::Working(_))) =>
            {
                result(WRITE_PROTECTED, true)
            }
            0x0a | 0x0e | 0x0f | 0x23 => result(UNSUPPORTED, true),
            0x29 if track < TRACKS && self.bad_tracks[0] == [0xff; 2] => Phase::Seek {
                track,
                cycles: BYTE_PERIOD,
            },
            0x29 => result(SECTOR_NOT_FOUND, true),
            _ => self.start_transfer(track, sector, geometry, opcode == 0x0b),
        }
    }

    fn start_transfer(&mut self, track: u8, sector: u8, geometry: u8, write: bool) -> Phase {
        if self.mode & 1 == 0 || self.bad_tracks[0] != [0xff; 2] {
            return result(UNSUPPORTED, true);
        }
        let count = geometry & 0x1f;
        if geometry >> 5 != 1
            || track >= TRACKS
            || count == 0
            || self.drive_control & SIDE_SELECT != 0
            || u16::from(sector) + u16::from(count) > u16::from(SECTORS_PER_TRACK)
        {
            return result(SECTOR_NOT_FOUND, true);
        }
        let start = (usize::from(track) * usize::from(SECTORS_PER_TRACK) + usize::from(sector))
            * SECTOR_BYTES;
        let length = usize::from(count) * SECTOR_BYTES;
        self.track[0] = track;
        self.head_track = track;
        Phase::Transfer {
            start,
            length,
            position: 0,
            cycles: BYTE_PERIOD,
            request: false,
            write: write.then(|| Vec::with_capacity(length)),
        }
    }

    fn drive_status(&self) -> u8 {
        let mut bits = 0;
        if self.image.is_some() && !self.not_ready {
            bits |= DRIVE_ZERO_READY;
        }
        if self.drive_control & DRIVE_SELECT == DRIVE_ZERO {
            if matches!(self.image, Some(MountedDisc::ReadOnly(_))) {
                bits |= DRIVE_WRITE_PROTECTED;
            }
            if self.head_track == 0 {
                bits |= DRIVE_TRACK_ZERO;
            }
        }
        bits
    }

    fn read_special(&self, register: u8) -> Phase {
        let value = match register {
            0x10 | 0x11 => self.bad_tracks[0][usize::from(register & 1)],
            0x18 | 0x19 => self.bad_tracks[1][usize::from(register & 1)],
            0x12 => self.track[0],
            0x1a => self.track[1],
            0x17 => self.mode,
            0x22 => self.drive_status(),
            0x23 => self.drive_control,
            _ => return result(UNSUPPORTED, true),
        };
        result(value, false)
    }

    fn write_special(&mut self, register: u8, value: u8) -> Phase {
        match register {
            0x10 | 0x11 => self.bad_tracks[0][usize::from(register & 1)] = value,
            0x18 | 0x19 => self.bad_tracks[1][usize::from(register & 1)] = value,
            0x12 => self.track[0] = value,
            0x1a => self.track[1] = value,
            0x17 => self.mode = 0xc0 | (value & 3),
            0x23 => self.drive_control = value,
            _ => return result(UNSUPPORTED, true),
        }
        Phase::Idle
    }
}

fn result(value: u8, interrupt: bool) -> Phase {
    Phase::Result { value, interrupt }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATUS: u16 = 0xfe80;
    const RESULT: u16 = 0xfe81;
    const RESET: u16 = 0xfe82;
    const DATA: u16 = 0xfe84;

    fn tick(disc: &mut Disc, cycles: u16) {
        for _ in 0..cycles {
            disc.tick();
        }
    }

    fn command(disc: &mut Disc, command: u8, parameters: &[u8]) {
        disc.write(STATUS, command);
        assert_eq!(disc.read(STATUS), BUSY | COMMAND_FULL);
        disc.tick();
        for &value in parameters {
            disc.write(RESULT, value);
            assert_eq!(disc.read(STATUS), BUSY | PARAMETER_FULL);
            disc.tick();
        }
    }

    fn non_dma(disc: &mut Disc) {
        command(disc, 0x3a, &[0x17, 0xc1]);
        assert_eq!(disc.read(STATUS), 0);
        assert!(!disc.nmi());
    }

    fn acknowledge(disc: &mut Disc, expected: u8) {
        assert_eq!(disc.read(STATUS), RESULT_FULL | INTERRUPT);
        assert!(disc.nmi());
        assert_eq!(disc.read(RESULT), expected);
        assert_eq!(disc.read(STATUS), 0);
        assert!(!disc.nmi());
    }

    fn send_bytes(disc: &mut Disc, bytes: &[u8]) {
        for &byte in bytes {
            tick(disc, BYTE_PERIOD);
            assert_eq!(disc.read(STATUS), BUSY | INTERRUPT | DATA_REQUEST);
            assert_eq!(disc.read(DATA), 0xff); // A read cannot acknowledge an output request.
            disc.write(DATA, byte);
            assert!(!disc.nmi());
        }
    }

    #[test]
    fn only_an_explicit_valid_working_copy_accepts_atomic_sector_writes() {
        let image = crate::dfs::package(&[0x0d, 0xff], false).unwrap();
        let mut disc = Disc::new();
        disc.mount(image.clone()).unwrap();
        non_dma(&mut disc);
        command(&mut disc, 0x4b, &[0, 0, 0x22]);
        acknowledge(&mut disc, WRITE_PROTECTED);
        assert_eq!(disc.snapshot().unwrap(), (image.as_slice(), false));

        disc.mount_working(image.clone()).unwrap();
        command(&mut disc, 0x6c, &[]);
        assert_eq!(disc.read(RESULT) & DRIVE_WRITE_PROTECTED, 0);
        let mut updated_catalogue = image[..512].to_vec();
        updated_catalogue[0] = b'S';
        updated_catalogue[260] = 1;
        command(&mut disc, 0x4b, &[0, 0, 0x22]);
        send_bytes(&mut disc, &updated_catalogue[..256]);
        assert!(disc.snapshot().is_err());
        assert!(disc.mount_working(vec![0; IMAGE_SIZE]).is_err());
        send_bytes(&mut disc, &updated_catalogue[256..]);
        tick(&mut disc, BYTE_PERIOD);
        acknowledge(&mut disc, SUCCESS);
        let (working, writable) = disc.snapshot().unwrap();
        assert!(writable);
        assert_eq!(&working[..512], updated_catalogue);
        assert_eq!(&working[512..], &image[512..]);
        assert_eq!(image[0], b'E');

        disc.reset();
        assert_eq!(disc.snapshot().unwrap().0[0], b'S');
        non_dma(&mut disc);
        command(&mut disc, 0x4b, &[0, 0, 0x22]);
        send_bytes(&mut disc, &[0; 256]);
        tick(&mut disc, BYTE_PERIOD * 2);
        acknowledge(&mut disc, LATE_DATA);
        assert_eq!(&disc.snapshot().unwrap().0[..512], updated_catalogue);

        command(&mut disc, 0x4b, &[0, 0, 0x22]);
        send_bytes(&mut disc, &[0; 512]);
        disc.reset(); // Even a fully supplied command needs a completion event to commit.
        assert_eq!(&disc.snapshot().unwrap().0[..512], updated_catalogue);
    }

    #[test]
    fn enabling_writes_preserves_a_pending_result_and_interrupt() {
        let image = crate::dfs::package(&[0x0d, 0xff], false).unwrap();
        let mut disc = Disc::new();
        disc.mount(image.clone()).unwrap();
        non_dma(&mut disc);
        command(&mut disc, 0x4b, &[0, 0, 0x21]);
        assert_eq!(disc.read(STATUS), RESULT_FULL | INTERRUPT);
        assert!(disc.nmi());
        disc.enable_writes().unwrap();
        assert_eq!(disc.snapshot().unwrap(), (image.as_slice(), true));
        acknowledge(&mut disc, WRITE_PROTECTED);

        command(&mut disc, 0x4b, &[0, 0, 0x21]);
        send_bytes(&mut disc, &image[..256]);
        tick(&mut disc, BYTE_PERIOD);
        acknowledge(&mut disc, SUCCESS);
    }

    #[test]
    fn two_sector_reads_transfer_the_generated_catalogue_and_acknowledge_each_byte() {
        let image = crate::dfs::package(&[0x0d, 0xff], false).unwrap();
        let expected = image[..512].to_vec();
        let mut disc = Disc::new();
        disc.mount(image).unwrap();
        non_dma(&mut disc);

        command(&mut disc, 0x53, &[0, 0, 0x22]);
        assert_eq!(disc.read(STATUS), BUSY);
        assert_eq!(disc.read(DATA), 0xff);
        for byte in expected {
            tick(&mut disc, BYTE_PERIOD - 1);
            assert!(!disc.nmi());
            disc.tick();
            assert!(disc.nmi());
            assert_eq!(disc.read(0xfe98), BUSY | INTERRUPT | DATA_REQUEST);
            assert_eq!(disc.read(0xfe9c), byte);
            assert_eq!(disc.read(STATUS), BUSY);
            assert!(!disc.nmi());
        }
        tick(&mut disc, BYTE_PERIOD);
        acknowledge(&mut disc, SUCCESS);
    }

    #[test]
    fn failures_leave_media_and_future_commands_available() {
        let mut disc = Disc::new();
        command(&mut disc, 0x53, &[0, 0, 0x21]);
        acknowledge(&mut disc, NOT_READY);
        let image = crate::dfs::package(&[0x0d, 0xff], false).unwrap();
        disc.mount(image).unwrap();
        non_dma(&mut disc);

        let error = disc.mount(vec![0; IMAGE_SIZE - 1]).unwrap_err();
        assert_eq!(error.code, "DBBC201");
        for parameters in [[80, 0, 0x21], [0, 9, 0x22], [0, 0, 0x20], [0, 0, 0x41]] {
            command(&mut disc, 0x53, &parameters);
            acknowledge(&mut disc, SECTOR_NOT_FOUND);
        }
        command(&mut disc, 0x3a, &[0x23, DRIVE_ZERO | SIDE_SELECT]);
        command(&mut disc, 0x53, &[0, 0, 0x21]);
        acknowledge(&mut disc, SECTOR_NOT_FOUND);
        command(&mut disc, 0x3a, &[0x23, DRIVE_ZERO]);
        command(&mut disc, 0x4b, &[0, 0, 0x21]);
        acknowledge(&mut disc, WRITE_PROTECTED);
        command(&mut disc, 0x02, &[]);
        acknowledge(&mut disc, UNSUPPORTED);

        command(&mut disc, 0x53, &[0, 0, 0x21]);
        tick(&mut disc, BYTE_PERIOD * 2);
        acknowledge(&mut disc, LATE_DATA);
        command(&mut disc, 0x53, &[0, 0, 0x21]);
        tick(&mut disc, BYTE_PERIOD);
        assert_eq!(disc.read(DATA), b'E');
    }

    #[test]
    fn media_replacement_cancels_transfer_and_preserves_guest_controller_mode() {
        let mut disc = Disc::new();
        disc.mount(vec![1; IMAGE_SIZE]).unwrap();
        non_dma(&mut disc);
        command(&mut disc, 0x53, &[0, 0, 0x21]);
        tick(&mut disc, BYTE_PERIOD);
        assert!(disc.nmi());

        disc.eject();
        assert!(!disc.nmi());
        assert_eq!(disc.read(DATA), 0xff);
        disc.mount(vec![2; IMAGE_SIZE]).unwrap();
        command(&mut disc, 0x53, &[0, 0, 0x21]);
        tick(&mut disc, BYTE_PERIOD);
        assert_eq!(disc.read(DATA), 2);

        disc.write(RESET, 1);
        disc.mount(vec![3; IMAGE_SIZE]).unwrap();
        disc.write(STATUS, 0x6c);
        disc.tick();
        assert_eq!(disc.read(STATUS), 0);
    }

    #[test]
    fn setup_seek_reset_and_eject_are_explicit() {
        let mut disc = Disc::new();
        disc.mount(vec![0; IMAGE_SIZE]).unwrap();
        command(&mut disc, 0x35, &[0x0d, 6, 0, 0xf0]);
        assert_eq!(disc.read(STATUS), 0);
        command(&mut disc, 0x35, &[0x10, 0xff, 0xff, 0xff]);
        assert_eq!(disc.read(STATUS), 0);
        command(&mut disc, 0x69, &[79]);
        tick(&mut disc, BYTE_PERIOD);
        acknowledge(&mut disc, SUCCESS);
        command(&mut disc, 0x3d, &[0x12]);
        assert_eq!(disc.read(STATUS), RESULT_FULL);
        assert_eq!(disc.read(RESULT), 79);
        command(&mut disc, 0x6c, &[]);
        assert_eq!(disc.read(STATUS), RESULT_FULL);
        assert_eq!(disc.read(RESULT), 0x18);
        non_dma(&mut disc);

        command(&mut disc, 0x53, &[79, 9, 0x21]);
        tick(&mut disc, BYTE_PERIOD);
        assert!(disc.nmi());
        disc.write(RESET, 1);
        assert!(!disc.nmi());
        disc.write(STATUS, 0x6c);
        disc.tick();
        assert_eq!(disc.read(STATUS), 0);
        disc.write(RESET, 0);
        command(&mut disc, 0x6c, &[]);
        assert_eq!(disc.read(RESULT), 0x18);
        command(&mut disc, 0x69, &[0]);
        tick(&mut disc, BYTE_PERIOD);
        acknowledge(&mut disc, SUCCESS);
        command(&mut disc, 0x6c, &[]);
        assert_eq!(disc.read(RESULT), 0x1c);
        disc.eject();
        command(&mut disc, 0x6c, &[]);
        assert_eq!(disc.read(RESULT), 0x04);
    }
}
