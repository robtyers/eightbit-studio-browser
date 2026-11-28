//! Portable Model B development board. No emulator or firmware is started by project opening.

mod disc;
mod psg;
mod via;
mod video;

use std::convert::Infallible;

use eightbit_mos6502_core::{Bus, Cpu, Error, InterruptLines, Registers, Run, Step};

use disc::Disc;
use psg::Psg;
use via::Via;
use video::Video;
pub use video::VideoFrame;

/// Physical programme, workspace and display memory share one 32 KiB array.
pub const RAM_SIZE: usize = 32 * 1024;
/// Sample rate of the bounded mono output from the board's sound generator.
pub const AUDIO_SAMPLE_RATE: u32 = psg::SAMPLE_RATE;
/// Size of the fixed MOS ROM and each sideways ROM window.
pub const ROM_SIZE: usize = 16 * 1024;
/// Fixed-size image for the MOS or one of the four physical sideways ROM sockets.
pub type Rom = Box<[u8; ROM_SIZE]>;

const ORIGINAL_FIRMWARE: &[u8; 2 * ROM_SIZE + 960] =
    include_bytes!("../../../firmware/original/runtime.bbcrom");

#[derive(Clone, Copy)]
pub(crate) struct BasicDebugLayout {
    pub(crate) dispatch: u16,
    pub(crate) prompt: u16,
    pub(crate) cursor: usize,
    pub(crate) limit: usize,
    pub(crate) record: usize,
    pub(crate) running: usize,
}

impl BasicDebugLayout {
    pub(crate) fn original() -> Option<Self> {
        let descriptor = &ORIGINAL_FIRMWARE[ROM_SIZE - 16..ROM_SIZE];
        let &[
            b'B',
            b'B',
            b'C',
            b'D',
            1,
            0,
            dispatch_lo,
            dispatch_hi,
            prompt_lo,
            prompt_hi,
            cursor,
            limit,
            record,
            running,
            0,
            0,
        ] = descriptor
        else {
            return None;
        };
        let dispatch = u16::from_le_bytes([dispatch_lo, dispatch_hi]);
        let prompt = u16::from_le_bytes([prompt_lo, prompt_hi]);
        (prompt >= 0x8000 && prompt < dispatch && dispatch < 0xbff0).then_some(Self {
            dispatch,
            prompt,
            cursor: usize::from(cursor),
            limit: usize::from(limit),
            record: usize::from(record),
            running: usize::from(running),
        })
    }
}

/// One explicitly powered development machine with no host I/O or firmware services.
pub struct ModelB {
    cpu: Cpu,
    board: Board,
}

impl ModelB {
    /// Apply the reset vector from the source-built original Model B firmware.
    /// Running the guest and mounting media remain explicit operations.
    pub fn power_on_original() -> Result<Self, Error<Infallible>> {
        let mut basic = Box::new([0; ROM_SIZE]);
        basic.copy_from_slice(&ORIGINAL_FIRMWARE[..ROM_SIZE]);
        let mut mos = Box::new([0; ROM_SIZE]);
        mos.copy_from_slice(&ORIGINAL_FIRMWARE[ROM_SIZE..2 * ROM_SIZE]);
        Self::power_on(mos, [None, None, None, Some(basic)])
    }

    /// Apply the reset vector to supplied, fixed-size ROMs. The caller owns firmware admission.
    /// Guest instructions run only when the caller supplies an execution budget.
    pub fn power_on(mos: Rom, sideways: [Option<Rom>; 4]) -> Result<Self, Error<Infallible>> {
        let mut machine = Self {
            cpu: Cpu::new(),
            board: Board::new(mos, sideways),
        };
        machine.cpu.reset(&mut machine.board)?;
        Ok(machine)
    }

    /// Assert Break while retaining physical RAM, mounted media and the system VIA.
    pub fn reset(&mut self) -> Result<(), Error<Infallible>> {
        self.board.rom_bank = 0;
        self.board.psg.clear_samples();
        self.board.user_via = Via::default();
        self.board.video = Video::new();
        self.board.disc.reset();
        self.board.disc_nmi_edge = false;
        self.cpu.reset(&mut self.board)?;
        Ok(())
    }

    /// Execute a bounded number of CPU instructions or interrupt entries.
    pub fn run(
        &mut self,
        steps: u32,
        cancelled: impl FnMut() -> bool,
    ) -> Result<Run, Error<Infallible>> {
        self.cpu.run(&mut self.board, steps, cancelled)
    }

    /// Execute through the first instruction boundary at or beyond a session's
    /// elapsed board-cycle budget, unless cancellation intervenes first.
    pub(crate) fn advance(
        &mut self,
        cycles: u32,
        mut cancelled: impl FnMut() -> bool,
    ) -> Result<u32, Error<Infallible>> {
        let start = self.board.cycles;
        while self.board.cycles.wrapping_sub(start) < u64::from(cycles) && !cancelled() {
            self.cpu.step(&mut self.board)?;
        }
        u32::try_from(self.board.cycles.wrapping_sub(start)).map_err(|_| Error::InvalidBudget)
    }

    /// Execute a single architectural boundary, including a hardware IRQ or NMI.
    pub(crate) fn debug_step(&mut self) -> Result<Step, Error<Infallible>> {
        self.cpu.step(&mut self.board)
    }

    pub(crate) fn original_basic_selected(&self) -> bool {
        self.board.rom_bank == 3
    }

    /// CPU state at the last instruction boundary, for conformance observations.
    #[must_use]
    pub fn registers(&self) -> Registers {
        self.cpu.registers()
    }

    /// Elapsed 2 MHz board cycles, including CPU wait cycles at slow devices.
    #[must_use]
    pub fn cycles(&self) -> u64 {
        self.board.cycles
    }

    /// Public physical memory, for display and conformance observations.
    #[must_use]
    pub fn ram(&self) -> &[u8; RAM_SIZE] {
        &self.board.ram
    }

    /// Change a physical key. Rows 0–7 and columns 0–9 are accepted.
    /// A rejected coordinate has no effect.
    pub fn set_key(&mut self, row: u8, column: u8, pressed: bool) -> bool {
        let Some(column) = self.board.keys.get_mut(usize::from(column)) else {
            return false;
        };
        if row >= 8 {
            return false;
        }
        let key = 1 << row;
        if pressed {
            *column |= key;
        } else {
            *column &= !key;
        }
        true
    }

    /// Snapshot the supported display modes from public RAM and the programmed video registers.
    /// Teletext glyphs are 96 sets of ten 5-bit rows in character order, starting at ASCII space.
    #[must_use]
    pub fn frame(&self, glyph_rows: Option<&[u8; 960]>) -> Option<VideoFrame> {
        self.board
            .video
            .frame(&self.board.ram, glyph_rows, self.board.bitmap_wrap())
    }

    /// Snapshot the display with the original firmware's independently drawn glyphs.
    #[must_use]
    pub fn original_frame(&self) -> Option<VideoFrame> {
        self.frame(ORIGINAL_FIRMWARE.last_chunk())
    }

    /// Consume newly clocked, signed mono samples. Old samples are bounded
    /// when execution runs without a presentation consumer.
    pub fn take_audio(&mut self) -> Vec<i16> {
        self.board.psg.take_samples()
    }

    /// Accessible text snapshot following the same scrolling origin as Mode 7 pixels.
    pub(crate) fn mode7_text(&self) -> Option<String> {
        self.board.video.mode7_text(&self.board.ram)
    }

    /// Mount a raw 80-track single-sided SSD in drive zero, read-only.
    /// A replacement aborts the transfer and preserves the controller settings.
    /// A rejected image leaves the current disc and transfer in place.
    pub fn mount_disc(&mut self, image: Vec<u8>) -> eightbit_source_core::Result<()> {
        self.board.disc.mount(image)?;
        self.board.disc_nmi_edge = false;
        Ok(())
    }

    /// Mount an explicitly authorised, session-owned working SSD.
    pub fn mount_working_disc(&mut self, image: Vec<u8>) -> eightbit_source_core::Result<()> {
        self.board.disc.mount_working(image)?;
        self.board.disc_nmi_edge = false;
        Ok(())
    }

    /// Borrow a stable SSD when the controller is idle, with its write permission.
    pub fn disc_snapshot(&self) -> eightbit_source_core::Result<(&[u8], bool)> {
        self.board.disc.snapshot()
    }

    /// Enable writes to the already detached copy without disturbing the drive state.
    pub fn enable_disc_writes(&mut self) -> eightbit_source_core::Result<()> {
        self.board.disc.enable_writes()
    }

    /// Eject the current disc and discard any pending transfer.
    pub fn eject_disc(&mut self) {
        self.board.disc.eject();
        self.board.disc_nmi_edge = false;
    }
}

struct Board {
    ram: Box<[u8; RAM_SIZE]>,
    mos: Rom,
    sideways: [Option<Rom>; 4],
    rom_bank: usize,
    cycles: u64,
    system_via: Via,
    user_via: Via,
    system_latch: u8,
    keys: [u8; 10],
    scan_column: u8,
    video: Video,
    psg: Psg,
    disc: Disc,
    disc_nmi_edge: bool,
}

impl Board {
    #[allow(clippy::large_stack_arrays)] // The only power-on allocation is fixed at 32 KiB.
    fn new(mos: Rom, sideways: [Option<Rom>; 4]) -> Self {
        Self {
            ram: Box::new([0; RAM_SIZE]),
            mos,
            sideways,
            rom_bank: 0,
            cycles: 0,
            system_via: Via::default(),
            user_via: Via::default(),
            system_latch: 0xff,
            keys: [0; 10],
            scan_column: 0,
            video: Video::new(),
            psg: Psg::default(),
            disc: Disc::new(),
            disc_nmi_edge: false,
        }
    }

    fn access(&mut self, address: u16) {
        let elapsed = if matches!(address, 0xfc00..=0xfe1f | 0xfe40..=0xfe7f | 0xfec0..=0xfedf) {
            // Slow device access finishes on the 1 MHz phase, stretching by one or two ticks.
            2 + (self.cycles & 1)
        } else {
            1
        };
        for _ in 0..elapsed {
            self.cycles = self.cycles.wrapping_add(1);
            self.video.tick();
            self.psg.tick();
            self.system_via.set_ca1(self.video.vsync());
            let previous_nmi = self.disc.nmi();
            self.disc.tick();
            self.disc_nmi_edge |= !previous_nmi && self.disc.nmi();
            if self.cycles & 1 == 0 {
                self.system_via.tick();
                self.user_via.tick();
                self.scan_column = (self.scan_column + 1) & 0xf;
                self.refresh_keyboard();
            }
        }
    }

    fn selected_keys(&self, column: u8) -> u8 {
        self.keys.get(usize::from(column)).copied().unwrap_or(0)
    }

    fn refresh_keyboard(&mut self) {
        let column = if self.system_latch & 8 == 0 {
            self.system_via.port_a(0xff) & 0xf
        } else {
            self.scan_column
        };
        // The keyboard's modifier row participates in directed reads, not key interrupts.
        self.system_via
            .set_ca2(self.selected_keys(column) & 0xfe != 0);
    }

    fn system_port_a_pins(&self) -> u8 {
        let selected = self.system_via.port_a(0xff);
        if self.system_latch & 8 != 0 {
            return selected;
        }
        let key = self.selected_keys(selected & 0xf) & (1 << ((selected >> 4) & 7)) != 0;
        // The keyboard selector drives PA7. NMOS ORA reads the pin, including when DDRA7 is set.
        (selected & 0x7f) | (u8::from(key) << 7)
    }

    fn write_system_via(&mut self, address: u16, value: u8) {
        let previous_latch = self.system_latch;
        self.system_via.write(address, value);
        let output = self.system_via.port_b(0xff);
        let bit = 1 << (output & 7);
        if output & 8 == 0 {
            self.system_latch &= !bit;
        } else {
            self.system_latch |= bit;
        }
        if (previous_latch ^ self.system_latch) & 1 != 0 {
            self.psg
                .strobe(self.system_latch & 1 == 0, self.system_port_a_pins());
        }
        self.refresh_keyboard();
    }

    fn bitmap_wrap(&self) -> u16 {
        // IC32 Q5:Q4, BBC Microcomputer Advanced User Guide §23.2.
        const WRAP: [u16; 4] = [0x4000, 0x6000, 0x5800, 0x3000];
        WRAP[usize::from((self.system_latch >> 4) & 3)]
    }
}

impl Bus for Board {
    type Error = Infallible;

    fn read(&mut self, address: u16) -> Result<u8, Self::Error> {
        self.access(address);
        let value = match address {
            0x0000..=0x7fff => self.ram[usize::from(address)],
            0x8000..=0xbfff => self.sideways[self.rom_bank]
                .as_ref()
                .map_or(0xff, |rom| rom[usize::from(address & 0x3fff)]),
            0xc000..=0xfbff | 0xff00..=0xffff => self.mos[usize::from(address & 0x3fff)],
            0xfe00..=0xfe07 => self.video.read_crtc(address),
            // With serial transport disabled, the ACIA has an empty transmitter and no receive IRQ.
            0xfe08..=0xfe0f => {
                if address & 1 == 0 {
                    0x02
                } else {
                    0xfe
                }
            }
            0xfe40..=0xfe5f => self.system_via.read(address, self.system_port_a_pins()),
            0xfe60..=0xfe7f => self.user_via.read(address, self.user_via.port_a(0xff)),
            0xfe80..=0xfe9f => self.disc.read(address),
            // Match the reference profile's undriven SHEILA bus, including the empty TUBE socket.
            0xfe10..=0xfe3f | 0xfea0..=0xfeff => 0xfe,
            _ => 0xff,
        };
        Ok(value)
    }

    fn write(&mut self, address: u16, value: u8) -> Result<(), Self::Error> {
        self.access(address);
        match address {
            0x0000..=0x7fff => self.ram[usize::from(address)] = value,
            0xfe00..=0xfe07 => self.video.write_crtc(address, value),
            0xfe20..=0xfe2f => self.video.write_ula(address, value),
            0xfe30..=0xfe3f => self.rom_bank = usize::from(value & 3),
            0xfe40..=0xfe5f => self.write_system_via(address, value),
            0xfe60..=0xfe7f => self.user_via.write(address, value),
            0xfe80..=0xfe9f => {
                let previous_nmi = self.disc.nmi();
                self.disc.write(address, value);
                self.disc_nmi_edge |= !previous_nmi && self.disc.nmi();
            }
            _ => (),
        }
        Ok(())
    }

    fn interrupt_lines(&mut self) -> Option<InterruptLines> {
        Some(InterruptLines {
            irq: self.system_via.irq() || self.user_via.irq(),
            nmi: self.disc.nmi(),
            nmi_edge: std::mem::take(&mut self.disc_nmi_edge),
        })
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
pub(crate) mod firmware_tests;
