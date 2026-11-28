//! Board-facing NMOS 6522 subset from the MOS Technology data sheet.
//! Serial shifting, port input latches and handshake outputs are outside this model.

const CA2: u8 = 0x01;
const CA1: u8 = 0x02;
const T2: u8 = 0x20;
const T1: u8 = 0x40;

#[derive(Default)]
struct Timer {
    counter: u16,
    latch: u16,
    armed: bool,
}

impl Timer {
    fn load(&mut self, high: u8) {
        self.latch = u16::from_le_bytes([self.latch.to_le_bytes()[0], high]);
        self.counter = self.latch;
        self.armed = true;
    }

    fn set_low(&mut self, low: u8) {
        self.latch = u16::from_le_bytes([low, self.latch.to_le_bytes()[1]]);
    }

    fn tick(&mut self) -> bool {
        let (next, underflow) = self.counter.overflowing_sub(1);
        self.counter = next;
        underflow && self.armed
    }
}

#[derive(Default)]
pub(super) struct Via {
    a: u8,
    b: u8,
    ddra: u8,
    ddrb: u8,
    acr: u8,
    pcr: u8,
    flags: u8,
    enables: u8,
    ca: [bool; 2],
    t1: Timer,
    t2: Timer,
    t1_reload: bool,
    t1_output: bool,
}

impl Via {
    pub(super) fn port_a(&self, input: u8) -> u8 {
        (self.a & self.ddra) | (input & !self.ddra)
    }

    pub(super) fn port_b(&self, input: u8) -> u8 {
        let output = if self.acr & 0x80 == 0 {
            self.b
        } else {
            self.b & 0x7f | u8::from(self.t1_output) << 7
        };
        (output & self.ddrb) | (input & !self.ddrb)
    }

    pub(super) fn set_ca1(&mut self, level: bool) {
        if level != self.ca[0] && level == (self.pcr & 1 != 0) {
            self.flags |= CA1;
        }
        self.ca[0] = level;
    }

    pub(super) fn set_ca2(&mut self, level: bool) {
        if self.pcr & 8 == 0 && level != self.ca[1] && level == (self.pcr & 4 != 0) {
            self.flags |= CA2;
        }
        self.ca[1] = level;
    }

    pub(super) fn irq(&self) -> bool {
        self.flags & self.enables != 0
    }

    pub(super) fn tick(&mut self) {
        if self.t1_reload {
            self.t1_reload = false;
            self.t1.counter = self.t1.latch;
        } else if self.t1.tick() {
            self.flags |= T1;
            if self.acr & 0x40 != 0 {
                self.t1_reload = true;
                self.t1_output = !self.t1_output;
            } else {
                self.t1_output = true;
                self.t1.armed = false;
            }
        }
        // Both board configurations leave PB6 external pulse sources idle.
        if self.acr & 0x20 == 0 && self.t2.tick() {
            self.flags |= T2;
            self.t2.armed = false;
        }
    }

    pub(super) fn read(&mut self, register: u16, pins_a: u8) -> u8 {
        match register & 0xf {
            0 => self.port_b(0xff),
            1 => {
                self.clear_port_a_flags();
                pins_a
            }
            2 => self.ddrb,
            3 => self.ddra,
            4 => {
                self.flags &= !T1;
                self.t1.counter.to_le_bytes()[0]
            }
            5 => self.t1.counter.to_le_bytes()[1],
            6 => self.t1.latch.to_le_bytes()[0],
            7 => self.t1.latch.to_le_bytes()[1],
            8 => {
                self.flags &= !T2;
                self.t2.counter.to_le_bytes()[0]
            }
            9 => self.t2.counter.to_le_bytes()[1],
            11 => self.acr,
            12 => self.pcr,
            13 => self.flags | (u8::from(self.irq()) << 7),
            14 => self.enables | 0x80,
            15 => pins_a,
            _ => 0,
        }
    }

    pub(super) fn write(&mut self, register: u16, value: u8) {
        match register & 0xf {
            0 => self.b = value,
            1 => {
                self.a = value;
                self.clear_port_a_flags();
            }
            2 => self.ddrb = value,
            3 => self.ddra = value,
            4 | 6 => self.t1.set_low(value),
            5 => {
                self.t1.load(value);
                self.t1_reload = false;
                self.t1_output = false;
                self.flags &= !T1;
            }
            7 => {
                self.t1.latch = u16::from_le_bytes([self.t1.latch.to_le_bytes()[0], value]);
                self.flags &= !T1;
            }
            8 => self.t2.set_low(value),
            9 => {
                self.t2.load(value);
                self.flags &= !T2;
            }
            11 => self.acr = value,
            12 => self.pcr = value,
            13 => self.flags &= !value,
            14 => {
                if value & 0x80 == 0 {
                    self.enables &= !value;
                } else {
                    self.enables |= value & 0x7f;
                }
            }
            15 => self.a = value,
            _ => (),
        }
    }

    fn clear_port_a_flags(&mut self) {
        self.flags &= !CA1;
        if self.pcr & 2 == 0 {
            self.flags &= !CA2;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periodic_timer_has_reload_cycle_and_irq_is_masked_independently() {
        let mut via = Via::default();
        via.write(11, 0x40);
        via.write(4, 1);
        via.write(5, 0);
        via.tick();
        assert_eq!(via.read(13, 0), 0);
        via.tick();
        assert_eq!(via.read(13, 0), T1);
        via.write(14, 0x80 | T1);
        assert!(via.irq());
        assert_eq!(via.read(4, 0), 0xff);
        assert!(!via.irq());
        via.tick();
        via.tick();
        assert!(!via.irq());
        via.tick();
        assert!(via.irq());
        via.write(14, T1);
        assert!(!via.irq());
        assert_eq!(via.read(13, 0), T1);
    }

    #[test]
    fn one_shot_and_port_edges_have_distinct_clear_registers() {
        let mut via = Via::default();
        via.write(9, 0);
        via.write(12, 0x07); // Rising CA1, rising independent CA2.
        via.set_ca1(true);
        via.set_ca2(true);
        via.tick();
        assert_eq!(via.read(13, 0), T2 | CA1 | CA2);
        via.read(15, 0);
        assert_eq!(via.read(13, 0), T2 | CA1 | CA2);
        via.read(1, 0);
        assert_eq!(via.read(13, 0), T2 | CA2);
        via.read(8, 0);
        via.write(13, CA2);
        via.tick();
        assert_eq!(via.read(13, 0), 0);
    }

    #[test]
    fn one_shot_t1_keeps_counting_after_its_only_interrupt() {
        let mut via = Via::default();
        via.write(5, 0);
        via.tick();
        assert_eq!(via.read(13, 0), T1);
        assert_eq!(via.read(4, 0), 0xff);
        via.tick();
        assert_eq!(via.read(4, 0), 0xfe);
        assert_eq!(via.read(5, 0), 0xff);
        assert_eq!(via.read(13, 0), 0);
    }
}
