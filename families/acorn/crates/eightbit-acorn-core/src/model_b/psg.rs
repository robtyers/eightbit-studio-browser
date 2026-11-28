//! Digital tone subset of the Model B's TI SN76489AN.
//!
//! Acorn Advanced User Guide §23 gives the VIA write pulse, register
//! order and 4 MHz input clock. The TI data sheet gives the divide-by-16
//! tone counter and 2 dB attenuation steps. Noise and the analogue mixer
//! and low-pass filter are outside this implementation.

use std::collections::VecDeque;

const BOARD_CLOCK: u32 = 2_000_000;
pub(super) const SAMPLE_RATE: u32 = 44_100;
const MAX_SAMPLES: usize = 4096;
const WRITE_TICKS: u8 = 16; // Eight microseconds at the 2 MHz board clock.
const GAINS: [i16; 16] = [
    7200, 5719, 4543, 3609, 2866, 2277, 1809, 1437, 1141, 906, 720, 572, 454, 361, 287, 0,
];

#[derive(Clone, Copy)]
struct Tone {
    period: u16,
    remaining: u16,
    positive: bool,
    attenuation: u8,
}
impl Default for Tone {
    fn default() -> Self {
        Self {
            period: 0,
            remaining: 1,
            positive: false,
            attenuation: 15,
        }
    }
}
impl Tone {
    fn tick(&mut self) {
        self.remaining -= 1;
        if self.remaining == 0 {
            self.positive = !self.positive;
            // Use the ten-bit counter's full range at zero.
            self.remaining = if self.period == 0 { 1024 } else { self.period };
        }
    }
    fn sample(self) -> i16 {
        let gain = GAINS[usize::from(self.attenuation)];
        if self.positive { gain } else { -gain }
    }
}

#[derive(Default)]
pub(super) struct Psg {
    tones: [Tone; 3],
    selected: Option<u8>,
    pending: Option<(u8, u8)>,
    divider: u8,
    sample_phase: u32,
    samples: VecDeque<i16>,
}
impl Psg {
    // IC32 Q0 is the active-low write strobe. Sampling is committed only
    // if the stable falling-edge data has had the full write interval.
    pub(super) fn strobe(&mut self, low: bool, pins: u8) {
        self.pending = low.then_some((pins, WRITE_TICKS));
    }

    fn write(&mut self, byte: u8) {
        if byte & 0x80 != 0 {
            let register = (byte >> 4) & 7;
            self.selected = Some(register);
            let Some(tone) = self.tones.get_mut(usize::from(register >> 1)) else {
                return;
            };
            if register & 1 == 0 {
                tone.period = (tone.period & 0x03f0) | u16::from(byte & 15);
            } else {
                tone.attenuation = byte & 15;
            }
        } else if let Some(register @ (0 | 2 | 4)) = self.selected {
            let tone = &mut self.tones[usize::from(register >> 1)];
            tone.period = (tone.period & 15) | (u16::from(byte & 63) << 4);
        }
    }

    pub(super) fn tick(&mut self) {
        if let Some((byte, left)) = self.pending {
            if left == 1 {
                self.pending = None;
                self.write(byte);
            } else {
                self.pending = Some((byte, left - 1));
            }
        }
        self.divider = (self.divider + 1) & 7;
        if self.divider == 0 {
            for tone in &mut self.tones {
                tone.tick();
            }
        }
        self.sample_phase += SAMPLE_RATE;
        if self.sample_phase >= BOARD_CLOCK {
            self.sample_phase -= BOARD_CLOCK;
            if self.samples.len() == MAX_SAMPLES {
                self.samples.pop_front();
            }
            self.samples
                .push_back(self.tones.iter().copied().map(Tone::sample).sum());
        }
    }

    pub(super) fn clear_samples(&mut self) {
        self.samples.clear();
    }

    pub(super) fn take_samples(&mut self) -> Vec<i16> {
        self.samples.drain(..).collect()
    }
}
