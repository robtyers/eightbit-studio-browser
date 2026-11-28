//! Two-pass assembler for the BBC's fixed-address, single-source programme.

mod expression;
#[cfg(test)]
mod tests;

use crate::{ORIGIN, PROGRAM_LIMIT, package_assembly};
use eightbit_mos6502_core::encoding::{AddressingMode as Mode, opcode};
use eightbit_source_core::{
    AssemblyBuild, MAX_SOURCE, Result, error,
    source_map::{Instruction, SourceMap},
};
use eightbit_targets::TargetDefinition;
use expression::{Context, ExprResult};
use std::collections::BTreeMap;

const TOOL_VERSION: &str = "original-bbc-nmos-6502-v1";
const MAX_LINE: usize = 4096;

type Symbols<'s> = BTreeMap<&'s str, u16>;

#[derive(Clone, Copy)]
enum Statement<'s> {
    Instruction {
        opcode: u8,
        mode: Mode,
        operand: Option<&'s str>,
    },
    Byte(&'s str),
    Word(&'s str),
    Text(&'s str),
    Reserve {
        count: usize,
        fill: u8,
    },
}

impl Statement<'_> {
    fn size(&self) -> usize {
        match self {
            Self::Instruction { mode, .. } => 1 + mode.operand_bytes(),
            Self::Byte(_) => 1,
            Self::Word(_) => 2,
            Self::Text(text) => text.len(),
            Self::Reserve { count, .. } => *count,
        }
    }
}

struct Located<'s> {
    statement: Statement<'s>,
    line: usize,
    address: u16,
}

struct Layout<'s> {
    symbols: Symbols<'s>,
    statements: Vec<Located<'s>>,
    end: u16,
}

/// Assemble documented NMOS instructions and fixed-address data into a canonical bootable SSD.
pub fn assemble_original(
    machine: &TargetDefinition,
    source: &str,
    source_path: &str,
    revision: &str,
) -> Result<AssemblyBuild> {
    let Layout {
        symbols,
        statements,
        end,
    } = layout(source)?;
    let mut code = Vec::with_capacity(usize::from(end - ORIGIN));
    let mut instructions = Vec::new();
    for Located {
        statement,
        line,
        address,
    } in statements
    {
        if matches!(statement, Statement::Instruction { .. }) {
            instructions.push(Instruction { line, address });
        }
        emit(statement, address, &symbols, &mut code).map_err(|message| invalid(line, message))?;
    }
    let map = SourceMap::from_instructions(
        source,
        source_path,
        revision,
        ORIGIN,
        &code,
        instructions,
        symbols
            .into_iter()
            .map(|(key, value)| (key.into(), value))
            .collect(),
    )?;
    let media = package_assembly(machine, &code)?;
    Ok(AssemblyBuild {
        code,
        media,
        map,
        tool_version: TOOL_VERSION,
    })
}

fn invalid(line: usize, message: &str) -> eightbit_source_core::Error {
    error("DBBC106", format!("Line {line}: {message}"))
}

// Delimiters inside strings, character literals and parenthesised operands are data.
fn split_top(text: &str, delimiter: u8) -> Option<(&str, &str)> {
    let mut depth = 0usize;
    let mut quote = None;
    for (index, byte) in text.bytes().enumerate() {
        match (quote, byte) {
            (Some(open), close) if open == close => quote = None,
            (None, b'\'' | b'"') => quote = Some(byte),
            (None, _) if byte == delimiter && (delimiter == b';' || depth == 0) => {
                return Some((&text[..index], &text[index + 1..]));
            }
            (None, b'(') => depth += 1,
            (None, b')') => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    None
}

fn operation(text: &str) -> (&str, &str) {
    let (name, operand) = text
        .split_once(|c: char| c.is_ascii_whitespace())
        .unwrap_or((text, ""));
    (name, operand.trim())
}

fn layout(source: &str) -> Result<Layout<'_>> {
    if source.len() > MAX_SOURCE {
        return Err(error("DBBC106", "BBC assembly source exceeds 128 KiB"));
    }
    let mut origin_seen = false;
    let mut layout = Layout {
        symbols: BTreeMap::new(),
        statements: Vec::new(),
        end: ORIGIN,
    };
    for (index, raw) in source.lines().enumerate() {
        let line = index + 1;
        if raw.len() > MAX_LINE
            || !raw.is_ascii()
            || raw.bytes().any(|b| b.is_ascii_control() && b != b'\t')
        {
            return Err(invalid(line, "Use bounded ASCII assembly"));
        }
        let code = split_top(raw, b';').map_or(raw, |(code, _)| code).trim();
        if code.is_empty() {
            continue;
        }
        let (label, code) = split_top(code, b':').map_or((None, code), |(label, code)| {
            (Some(label.trim()), code.trim())
        });
        let (mnemonic, operand) = operation(code);
        if mnemonic.eq_ignore_ascii_case(".org") {
            let origin = operand.strip_prefix('$').map_or_else(
                || operand.parse::<u16>(),
                |hex| u16::from_str_radix(hex, 16),
            );
            if label.is_some() || origin_seen || origin.ok() != Some(ORIGIN) {
                return Err(invalid(
                    line,
                    "Use exactly one .org $1900 before labels and code",
                ));
            }
            origin_seen = true;
            continue;
        }
        if !origin_seen {
            return Err(invalid(line, "Begin BBC assembly with .org $1900"));
        }
        if let Some(label) = label {
            if !expression::is_label(label) {
                return Err(invalid(line, "Use a simple ASCII label before the colon"));
            }
            if layout.symbols.insert(label, layout.end).is_some() {
                return Err(invalid(line, "Duplicate assembly label"));
            }
        }
        if !code.is_empty() {
            layout.add(mnemonic, operand, line)?;
        }
    }
    if !origin_seen || layout.end == ORIGIN {
        return Err(error(
            "DBBC106",
            "BBC assembly requires .org $1900 and emitted bytes",
        ));
    }
    Ok(layout)
}

impl<'s> Layout<'s> {
    fn add(&mut self, mnemonic: &str, operand: &'s str, line: usize) -> Result<()> {
        if mnemonic.eq_ignore_ascii_case(".byte") || mnemonic.eq_ignore_ascii_case(".word") {
            let words = mnemonic.eq_ignore_ascii_case(".word");
            let mut list = operand;
            loop {
                let (item, rest) = split_top(list, b',')
                    .map_or((list.trim(), None), |(item, rest)| {
                        (item.trim(), Some(rest))
                    });
                let statement = if words {
                    Statement::Word(item)
                } else if let Some(text) = item.strip_prefix('"') {
                    let text = text
                        .strip_suffix('"')
                        .filter(|text| !text.contains('"'))
                        .ok_or_else(|| invalid(line, "Unterminated or invalid .byte string"))?;
                    Statement::Text(text)
                } else {
                    Statement::Byte(item)
                };
                self.push(statement, line)?;
                let Some(rest) = rest else { break };
                list = rest;
            }
            return Ok(());
        }
        let context = Context {
            address: self.end,
            symbols: &self.symbols,
        };
        let statement = if mnemonic.eq_ignore_ascii_case(".res") {
            let (count, fill) = split_top(operand, b',').unwrap_or((operand, "0"));
            reserve(count, fill, &context)
        } else {
            instruction(mnemonic, operand, &context)
        }
        .map_err(|message| invalid(line, message))?;
        self.push(statement, line)
    }

    fn push(&mut self, statement: Statement<'s>, line: usize) -> Result<()> {
        let address = self.end;
        self.end = u16::try_from(statement.size())
            .ok()
            .and_then(|size| address.checked_add(size))
            .filter(|&end| usize::from(end - ORIGIN) <= PROGRAM_LIMIT)
            .ok_or_else(|| invalid(line, "BBC programme must end at or before $3000"))?;
        self.statements.push(Located {
            statement,
            line,
            address,
        });
        Ok(())
    }
}

fn reserve<'s>(count: &str, fill: &str, context: &Context<'_, 's>) -> ExprResult<Statement<'s>> {
    let count = usize::try_from(context.required(count)?)
        .map_err(|_| ".res requires a non-negative count")?;
    let fill = byte(context.required(fill)?)?;
    Ok(Statement::Reserve { count, fill })
}

fn instruction<'s>(
    mnemonic: &str,
    operand: &'s str,
    context: &Context<'_, 's>,
) -> ExprResult<Statement<'s>> {
    let (mode, operand) = operand_mode(mnemonic, operand, context)?;
    let opcode =
        opcode(mnemonic, mode).ok_or("Unsupported NMOS 6502 instruction or addressing mode")?;
    Ok(Statement::Instruction {
        opcode,
        mode,
        operand,
    })
}

fn operand_mode<'s>(
    mnemonic: &str,
    operand: &'s str,
    context: &Context<'_, 's>,
) -> ExprResult<(Mode, Option<&'s str>)> {
    if operand.is_empty() {
        let mode = if opcode(mnemonic, Mode::Accumulator).is_some() {
            Mode::Accumulator
        } else {
            Mode::Implied
        };
        return Ok((mode, None));
    }
    if operand.eq_ignore_ascii_case("a") && opcode(mnemonic, Mode::Accumulator).is_some() {
        return Ok((Mode::Accumulator, None));
    }
    if let Some(expr) = operand.strip_prefix('#') {
        return Ok((Mode::Immediate, Some(expr)));
    }
    if opcode(mnemonic, Mode::Relative).is_some() {
        return Ok((Mode::Relative, Some(operand)));
    }
    let (base, index) = split_top(operand, b',').map_or((operand, None), |(base, index)| {
        (base.trim(), Some(index.trim()))
    });
    if let Some(parenthesised) = base.strip_prefix('(') {
        let inside = parenthesised
            .strip_suffix(')')
            .ok_or("Use a complete parenthesised indirect operand")?;
        let (expr, pre_index) = split_top(inside, b',')
            .map_or((inside, None), |(expr, index)| (expr, Some(index.trim())));
        let mode = match (pre_index, index) {
            (None, None) => Mode::Indirect,
            (Some(reg), None) if reg.eq_ignore_ascii_case("x") => Mode::IndexedIndirect,
            (None, Some(reg)) if reg.eq_ignore_ascii_case("y") => Mode::IndirectIndexed,
            _ => return Err("Use (address), (address,X) or (address),Y"),
        };
        return Ok((mode, Some(expr)));
    }
    let (short, wide) = match index {
        None => (Mode::ZeroPage, Mode::Absolute),
        Some(reg) if reg.eq_ignore_ascii_case("x") => (Mode::ZeroPageX, Mode::AbsoluteX),
        Some(reg) if reg.eq_ignore_ascii_case("y") => (Mode::ZeroPageY, Mode::AbsoluteY),
        _ => return Err("Use X or Y for indexed addressing"),
    };
    // Freeze width in the layout pass; a later forward-label resolution cannot shift code.
    let prefer_short = context.evaluate(base)?.byte_sized;
    let mode = if opcode(mnemonic, short).is_some()
        && (prefer_short || opcode(mnemonic, wide).is_none())
    {
        short
    } else {
        wide
    };
    Ok((mode, Some(base)))
}

fn byte(value: i32) -> ExprResult<u8> {
    u8::try_from(value).map_err(|_| "Value must fit one byte (0–255)")
}

fn word(value: i32) -> ExprResult<u16> {
    u16::try_from(value).map_err(|_| "Value must fit a 16-bit word (0–65535)")
}

fn emit(
    statement: Statement<'_>,
    address: u16,
    symbols: &Symbols<'_>,
    code: &mut Vec<u8>,
) -> ExprResult<()> {
    let context = Context { address, symbols };
    match statement {
        Statement::Byte(expr) => code.push(byte(context.required(expr)?)?),
        Statement::Word(expr) => code.extend(word(context.required(expr)?)?.to_le_bytes()),
        Statement::Text(text) => code.extend(text.as_bytes()),
        Statement::Reserve { count, fill } => code.resize(code.len() + count, fill),
        Statement::Instruction {
            opcode,
            mode,
            operand,
        } => {
            code.push(opcode);
            if let Some(operand) = operand {
                let value = context.required(operand)?;
                if mode == Mode::Relative {
                    let displacement = i32::from(word(value)?) - i32::from(address) - 2;
                    code.extend(
                        i8::try_from(displacement)
                            .map_err(|_| "Branch target is outside the signed 8-bit range")?
                            .to_le_bytes(),
                    );
                } else if mode.operand_bytes() == 2 {
                    code.extend(word(value)?.to_le_bytes());
                } else {
                    code.push(byte(value)?);
                }
            }
        }
    }
    Ok(())
}
