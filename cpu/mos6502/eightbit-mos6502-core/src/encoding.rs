//! Documented NMOS opcode encoding from the execution engine's decoder.

use crate::instructions::{Mode, Op, decode};

/// The operand encoding of a documented instruction.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AddressingMode {
    /// No operand.
    Implied,
    /// The accumulator.
    Accumulator,
    /// One immediate data byte.
    Immediate,
    /// An eight-bit address in page zero.
    ZeroPage,
    /// A zero-page base indexed by X.
    ZeroPageX,
    /// A zero-page base indexed by Y.
    ZeroPageY,
    /// A 16-bit address.
    Absolute,
    /// A 16-bit base indexed by X.
    AbsoluteX,
    /// A 16-bit base indexed by Y.
    AbsoluteY,
    /// A 16-bit indirect jump pointer.
    Indirect,
    /// A zero-page pointer indexed by X before dereferencing.
    IndexedIndirect,
    /// A zero-page pointer indexed by Y after dereferencing.
    IndirectIndexed,
    /// Signed displacement from the following instruction.
    Relative,
}

impl AddressingMode {
    /// Number of operand bytes following the opcode.
    #[must_use]
    pub const fn operand_bytes(self) -> usize {
        match self {
            Self::Implied | Self::Accumulator => 0,
            Self::Absolute | Self::AbsoluteX | Self::AbsoluteY | Self::Indirect => 2,
            _ => 1,
        }
    }
}

fn name(op: Op) -> &'static str {
    match op {
        Op::Adc => "ADC",
        Op::And => "AND",
        Op::Asl => "ASL",
        Op::Bcc => "BCC",
        Op::Bcs => "BCS",
        Op::Beq => "BEQ",
        Op::Bit => "BIT",
        Op::Bmi => "BMI",
        Op::Bne => "BNE",
        Op::Bpl => "BPL",
        Op::Brk => "BRK",
        Op::Bvc => "BVC",
        Op::Bvs => "BVS",
        Op::Clc => "CLC",
        Op::Cld => "CLD",
        Op::Cli => "CLI",
        Op::Clv => "CLV",
        Op::Cmp => "CMP",
        Op::Cpx => "CPX",
        Op::Cpy => "CPY",
        Op::Dec => "DEC",
        Op::Dex => "DEX",
        Op::Dey => "DEY",
        Op::Eor => "EOR",
        Op::Inc => "INC",
        Op::Inx => "INX",
        Op::Iny => "INY",
        Op::Jmp | Op::Jmi => "JMP",
        Op::Jsr => "JSR",
        Op::Lda => "LDA",
        Op::Ldx => "LDX",
        Op::Ldy => "LDY",
        Op::Lsr => "LSR",
        Op::Nop => "NOP",
        Op::Ora => "ORA",
        Op::Pha => "PHA",
        Op::Php => "PHP",
        Op::Pla => "PLA",
        Op::Plp => "PLP",
        Op::Rol => "ROL",
        Op::Ror => "ROR",
        Op::Rti => "RTI",
        Op::Rts => "RTS",
        Op::Sbc => "SBC",
        Op::Sec => "SEC",
        Op::Sed => "SED",
        Op::Sei => "SEI",
        Op::Sta => "STA",
        Op::Stx => "STX",
        Op::Sty => "STY",
        Op::Tax => "TAX",
        Op::Tay => "TAY",
        Op::Tsx => "TSX",
        Op::Txa => "TXA",
        Op::Txs => "TXS",
        Op::Tya => "TYA",
    }
}

fn encoding(opcode: u8) -> Option<(&'static str, AddressingMode)> {
    use AddressingMode as A;
    let (op, mode) = decode(opcode)?;
    let mode = match mode {
        Some(Mode::Imm) => A::Immediate,
        Some(Mode::Zp) => A::ZeroPage,
        Some(Mode::Zpx) => A::ZeroPageX,
        Some(Mode::Zpy) => A::ZeroPageY,
        Some(Mode::Abs) => A::Absolute,
        Some(Mode::Abx) => A::AbsoluteX,
        Some(Mode::Aby) => A::AbsoluteY,
        Some(Mode::Izx) => A::IndexedIndirect,
        Some(Mode::Izy) => A::IndirectIndexed,
        None => match op {
            Op::Asl | Op::Lsr | Op::Rol | Op::Ror => A::Accumulator,
            Op::Jmp | Op::Jsr => A::Absolute,
            Op::Jmi => A::Indirect,
            Op::Bcc | Op::Bcs | Op::Beq | Op::Bmi | Op::Bne | Op::Bpl | Op::Bvc | Op::Bvs => {
                A::Relative
            }
            _ => A::Implied,
        },
    };
    Some((name(op), mode))
}

/// Look up an opcode by its ASCII mnemonic and exact operand encoding.
#[must_use]
pub fn opcode(mnemonic: &str, mode: AddressingMode) -> Option<u8> {
    (0..=u8::MAX).find(|&byte| {
        encoding(byte).is_some_and(|(name, candidate)| {
            candidate == mode && name.eq_ignore_ascii_case(mnemonic)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_documented_opcode_has_a_unique_encoding() {
        let mut documented = 0;
        for byte in 0..=u8::MAX {
            if let Some((mnemonic, mode)) = encoding(byte) {
                assert_eq!(opcode(mnemonic, mode), Some(byte));
                documented += 1;
            }
        }
        assert_eq!(documented, 151);
        use AddressingMode as M;
        assert_eq!(opcode("jsr", M::Absolute), Some(0x20));
        assert_eq!(opcode("JMP", M::Indirect), Some(0x6c));
        assert_eq!(opcode("BNE", M::Relative), Some(0xd0));
        assert_eq!(opcode("ASL", M::Accumulator), Some(0x0a));
        assert_eq!(opcode("STZ", M::ZeroPage), None);
    }
}
