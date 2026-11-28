//! Initial 6845 and Acorn Video ULA model, with a bounded digital snapshot.
//!
//! Register and address facts are from Acorn's Model A/B Service Manual §3.3 and
//! the BBC Micro Advanced User Guide chapters 18–19. Teletext character geometry
//! and the alphanumeric controls follow the Mullard SAA5050 data sheet. The
//! snapshot omits interlaced half lines, mid-frame effects, cursor, mosaics,
//! double height, and diagonal rounding.

const REGISTER_MASKS: [u8; 16] = [
    0xff, 0xff, 0xff, 0xff, 0x7f, 0x1f, 0x7f, 0x7f, 0xf3, 0x1f, 0x7f, 0x1f, 0x3f, 0xff, 0x3f, 0xff,
];
const GLYPH_WIDTH: usize = 6;
const GLYPH_HEIGHT: usize = 10;
const TELETEXT_BYTES: usize = 96 * GLYPH_HEIGHT;

const fn teletext_address(start: usize, cell: usize) -> usize {
    0x7c00 | ((start + cell) & 0x03ff)
}

/// Active display snapshot. Each pixel is encoded as RGB bits `0bBGR`.
#[derive(Debug, Eq, PartialEq)]
pub struct VideoFrame {
    /// Width in logical pixels.
    pub width: usize,
    /// Height in logical pixels.
    pub height: usize,
    /// Row-major physical colour values in `0..=7`.
    pub pixels: Vec<u8>,
}

impl VideoFrame {
    fn black(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            pixels: vec![0; width * height],
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Video {
    registers: [u8; REGISTER_MASKS.len()],
    selected: u8,
    ula_control: u8,
    palette: [u8; 16],
    low_clock_phase: bool,
    character: u16,
    line: u16,
    vsync_lines: u8,
    teletext_flash_tick: u32,
}

impl Video {
    pub(super) fn new() -> Self {
        Self::default()
    }

    pub(super) fn write_crtc(&mut self, address: u16, value: u8) {
        if address & 1 == 0 {
            self.selected = value & 0x1f;
        } else if let Some(register) = self.registers.get_mut(usize::from(self.selected)) {
            *register = value & REGISTER_MASKS[usize::from(self.selected)];
        }
    }

    pub(super) fn read_crtc(&self, address: u16) -> u8 {
        match (address & 1, self.selected) {
            (1, 14 | 15) => self.registers[usize::from(self.selected)],
            // Write-only registers and the unconnected light pen read as zero.
            _ => 0,
        }
    }

    pub(super) fn write_ula(&mut self, address: u16, value: u8) {
        if address & 1 == 0 {
            self.ula_control = value;
        } else {
            self.palette[usize::from(value >> 4)] = (value ^ 7) & 0x0f;
        }
    }

    fn lines_per_row(&self) -> u16 {
        let raster_max = self.registers[9];
        if self.registers[8] & 3 == 3 {
            u16::from(raster_max / 2) + 1
        } else {
            u16::from(raster_max) + 1
        }
    }

    /// Advance one elapsed 2 MHz board cycle. The CRTC clock divides by two
    /// in the low-clock modes. Interlace uses the even-field line counts for
    /// both fields, with line-aligned VSYNC at the programmed width.
    pub(super) fn tick(&mut self) {
        // Mullard gives an approximate 0.75 Hz oscillator at 3:1 on/off.
        self.teletext_flash_tick += 1;
        if self.teletext_flash_tick == 2_666_667 {
            self.teletext_flash_tick = 0;
        }
        self.low_clock_phase = !self.low_clock_phase;
        if self.ula_control & 0x10 == 0 && self.low_clock_phase {
            return;
        }
        self.character += 1;
        if self.character <= u16::from(self.registers[0]) {
            return;
        }
        self.character = 0;
        self.line += 1;
        let lines_per_row = self.lines_per_row();
        let total =
            (u16::from(self.registers[4]) + 1) * lines_per_row + u16::from(self.registers[5]);
        if self.line >= total {
            self.line = 0;
        }
        self.vsync_lines = self.vsync_lines.saturating_sub(1);
        if self.line == u16::from(self.registers[7]) * lines_per_row && self.vsync_lines == 0 {
            let width = self.registers[3] >> 4;
            self.vsync_lines = if width == 0 { 16 } else { width };
        }
    }

    pub(super) fn vsync(&self) -> bool {
        self.vsync_lines != 0
    }

    /// Capture a supported display from current registers and RAM. Teletext
    /// needs normalised rows for character codes &20–&7F (ten low-five-bit rows
    /// per character). This interface does not admit a historical ROM encoding.
    pub(super) fn frame(
        &self,
        ram: &[u8; 32_768],
        glyph_rows: Option<&[u8; TELETEXT_BYTES]>,
        bitmap_wrap: u16,
    ) -> Option<VideoFrame> {
        let columns = usize::from(self.registers[1]);
        let rows = usize::from(self.registers[6]);
        let start = usize::from(u16::from_be_bytes([self.registers[12], self.registers[13]]));
        if columns == 0 || rows == 0 || self.registers[8] & 0x30 == 0x30 {
            return None;
        }
        if self.ula_control & 2 != 0 {
            if columns > 40 || rows > 25 || start & 0x2000 == 0 {
                return None;
            }
            return self.teletext(ram, glyph_rows?, columns, rows, start);
        }
        // MODE 0/4 style serialisation only. Palette ports retain all aliases.
        let mode = self.ula_control & 0x1c;
        if !matches!(mode, 0x08 | 0x1c)
            || columns > 80
            || rows > 32
            || self.lines_per_row() != 8
            || start & 0x2000 != 0
            || !matches!(bitmap_wrap, 0x3000 | 0x4000 | 0x5800 | 0x6000)
        {
            return None;
        }
        Some(self.bitmap(ram, columns, rows, start, usize::from(bitmap_wrap)))
    }

    pub(super) fn mode7_text(&self, ram: &[u8; 32_768]) -> Option<String> {
        let columns = usize::from(self.registers[1]);
        let rows = usize::from(self.registers[6]);
        let start = usize::from(u16::from_be_bytes([self.registers[12], self.registers[13]]));
        if self.ula_control & 2 == 0
            || columns == 0
            || columns > 40
            || rows == 0
            || rows > 25
            || start & 0x2000 == 0
        {
            return None;
        }
        let mut text = String::with_capacity(rows * (columns + 1));
        for row in 0..rows {
            for column in 0..columns {
                let code = ram[teletext_address(start, row * columns + column)] & 0x7f;
                text.push(if (32..=126).contains(&code) {
                    char::from(code)
                } else {
                    ' '
                });
            }
            text.push('\n');
        }
        Some(text)
    }

    fn teletext(
        &self,
        ram: &[u8; 32_768],
        glyphs: &[u8; TELETEXT_BYTES],
        columns: usize,
        rows: usize,
        start: usize,
    ) -> Option<VideoFrame> {
        let mut frame = VideoFrame::black(columns * GLYPH_WIDTH, rows * GLYPH_HEIGHT);
        let flashing_visible = self.teletext_flash_tick < 2_000_000;
        for row in 0..rows {
            let mut attributes = TeletextAttributes::default();
            for column in 0..columns {
                let address = teletext_address(start, row * columns + column);
                let code = ram[address] & 0x7f;
                attributes.before(code)?;
                let glyph = attributes.glyph(code, flashing_visible);
                for raster in 0..GLYPH_HEIGHT {
                    let pixels =
                        glyph.map_or(0, |index| glyphs[index * GLYPH_HEIGHT + raster] & 0x1f);
                    let offset = (row * GLYPH_HEIGHT + raster) * frame.width + column * GLYPH_WIDTH;
                    let output = &mut frame.pixels[offset..offset + GLYPH_WIDTH];
                    for (dot, colour) in output.iter_mut().enumerate() {
                        *colour = if pixels & (1 << (GLYPH_WIDTH - 1 - dot)) == 0 {
                            attributes.background
                        } else {
                            attributes.foreground
                        };
                    }
                }
                attributes.after(code);
            }
        }
        Some(frame)
    }

    fn bitmap(
        &self,
        ram: &[u8; 32_768],
        columns: usize,
        rows: usize,
        start: usize,
        wrap: usize,
    ) -> VideoFrame {
        let mut frame = VideoFrame::black(columns * 8, rows * 8);
        for scan in 0..frame.height {
            for (column, output) in frame.pixels[scan * frame.width..(scan + 1) * frame.width]
                .chunks_exact_mut(8)
                .enumerate()
            {
                let ma = start + scan / 8 * columns + column;
                let unwrapped = ((ma & 0x1fff) << 3) | (scan & 7);
                let address = if unwrapped & 0x8000 == 0 {
                    unwrapped
                } else {
                    (unwrapped + wrap) & 0x7fff
                };
                let mut serial = ram[address];
                for pixel in output {
                    let tap = ((serial & 0x80) >> 4)
                        | ((serial & 0x20) >> 3)
                        | ((serial & 0x08) >> 2)
                        | ((serial & 0x02) >> 1);
                    let colour = self.palette[usize::from(tap)];
                    *pixel = if colour & 8 != 0 && self.ula_control & 1 != 0 {
                        (colour & 7) ^ 7
                    } else {
                        colour & 7
                    };
                    serial <<= 1;
                }
            }
        }
        frame
    }
}

struct TeletextAttributes {
    foreground: u8,
    background: u8,
    flashing: bool,
    concealed: bool,
}

impl Default for TeletextAttributes {
    fn default() -> Self {
        Self {
            foreground: 7,
            background: 0,
            flashing: false,
            concealed: false,
        }
    }
}

impl TeletextAttributes {
    fn before(&mut self, code: u8) -> Option<()> {
        match code {
            0x09 => self.flashing = false,
            0x18 => self.concealed = true,
            0x1c => self.background = 0,
            0x1d => self.background = self.foreground,
            // Scope is single-height alphanumerics. Disclose unsupported
            // character interpretation by declining the snapshot.
            0x0d | 0x11..=0x17 | 0x19..=0x1a | 0x1e..=0x1f => return None,
            _ => {}
        }
        Some(())
    }

    fn glyph(&self, code: u8, flashing_visible: bool) -> Option<usize> {
        (code >= 0x20 && !self.concealed && (!self.flashing || flashing_visible))
            .then(|| usize::from(code - 0x20))
    }

    fn after(&mut self, code: u8) {
        match code {
            1..=7 => {
                self.foreground = code;
                self.concealed = false;
            }
            0x08 => self.flashing = true,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(video: &mut Video, register: u8, value: u8) {
        video.write_crtc(0xfe00, register);
        video.write_crtc(0xfe01, value);
    }

    #[test]
    fn register_select_and_mirrors_respect_access_and_width() {
        let mut video = Video::new();
        set(&mut video, 12, 0xff);
        assert_eq!(video.read_crtc(0xfe01), 0);
        set(&mut video, 14, 0xff);
        assert_eq!(video.read_crtc(0xfe00), 0);
        assert_eq!(video.read_crtc(0xfe07), 0x3f);
        video.write_crtc(0xfe06, 0xff);
        video.write_crtc(0xfe07, 0xff);
        assert_eq!(video.read_crtc(0xfe01), 0);
    }

    fn sync_edges(video: &mut Video) -> (Vec<u32>, Vec<u32>) {
        let mut rises = Vec::new();
        let mut falls = Vec::new();
        for cycle in 1..=80_000 {
            let previous = video.vsync();
            video.tick();
            match (previous, video.vsync()) {
                (false, true) => rises.push(cycle),
                (true, false) => falls.push(cycle),
                _ => {}
            }
        }
        (rises, falls)
    }

    #[test]
    fn pal_bitmap_clocks_repeat_a_two_scanline_sync() {
        for (control, horizontal_total) in [(0x88, 63), (0x9c, 127)] {
            let mut video = Video::new();
            video.write_ula(0xfe20, control);
            for (register, value) in [(0, horizontal_total), (3, 0x24), (4, 38), (7, 34), (9, 7)] {
                set(&mut video, register, value);
            }
            let (rises, falls) = sync_edges(&mut video);
            assert_eq!(rises, [34_816, 74_752]);
            assert_eq!(falls, [35_072, 75_008]);
        }
    }

    #[test]
    fn pal_mode_7_counts_interlaced_rasters_per_field() {
        let mut video = Video::new();
        video.write_ula(0xfe20, 0x4b);
        for (register, value) in [
            (0, 63),
            (3, 0x24),
            (4, 30),
            (5, 2),
            (7, 27),
            (8, 0x93),
            (9, 18),
        ] {
            set(&mut video, register, value);
        }
        let (rises, falls) = sync_edges(&mut video);
        assert_eq!(rises, [34_560, 74_496]);
        assert_eq!(falls, [34_816, 74_752]);
    }

    #[test]
    fn mode_7_wrap_and_colour_come_from_guest_registers_and_ram() {
        let mut video = Video::new();
        let mut ram: Box<[u8; 32_768]> = vec![0; 32_768].into_boxed_slice().try_into().unwrap();
        let mut glyphs = [0; TELETEXT_BYTES];
        glyphs[usize::from(b'A' - b' ') * GLYPH_HEIGHT] = 0b10001;
        for (register, value) in [(1, 3), (6, 1), (12, 0x2b), (13, 0xff)] {
            set(&mut video, register, value);
        }
        video.write_ula(0xfe20, 0x4b);
        ram[0x7fff] = 1;
        ram[0x7c00] = b'A' | 0x80;
        ram[0x7c01] = 0x1d;
        assert!(video.frame(&ram, None, 0x6000).is_none());
        let frame = video.frame(&ram, Some(&glyphs), 0x6000).unwrap();
        assert_eq!((frame.width, frame.height), (18, 10));
        assert_eq!(video.mode7_text(&ram).as_deref(), Some(" A \n"));
        assert_eq!(
            &frame.pixels[..18],
            &[0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1]
        );
        ram[0x7c01] = 0x0d;
        assert!(video.frame(&ram, Some(&glyphs), 0x6000).is_none());
    }

    #[test]
    fn mode_4_snapshot_observes_bitmap_pitch_scroll_and_physical_palette() {
        let mut video = Video::new();
        let mut ram: Box<[u8; 32_768]> = vec![0; 32_768].into_boxed_slice().try_into().unwrap();
        for (register, value) in [(1, 2), (6, 1), (9, 7), (12, 0x0f), (13, 0xff)] {
            set(&mut video, register, value);
        }
        video.write_ula(0xfe20, 0x88);
        for logical in 0..16 {
            let physical = if logical & 8 == 0 { 0 } else { 3 };
            video.write_ula(0xfe21, (logical << 4) | (physical ^ 7));
        }
        ram[0x7ff8] = 0x81;
        ram[0x6000] = 0x40;
        ram[0x7ff9] = 0xff;
        let frame = video.frame(&ram, None, 0x6000).unwrap();
        assert_eq!((frame.width, frame.height), (16, 8));
        assert_eq!(
            &frame.pixels[..16],
            &[3, 0, 0, 0, 0, 0, 0, 3, 0, 3, 0, 0, 0, 0, 0, 0]
        );
        assert_eq!(&frame.pixels[16..24], &[3; 8]);
        set(&mut video, 1, 0xff);
        assert!(video.frame(&ram, None, 0x6000).is_none());
    }
}
