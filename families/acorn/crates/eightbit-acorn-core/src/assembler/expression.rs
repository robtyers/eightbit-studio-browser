//! Bounded integer expressions for the portable fixed-address assembler.

use super::Symbols;

pub(super) type ExprResult<T> = Result<T, &'static str>;

const MAX_DEPTH: usize = 32;

pub(super) struct Context<'a, 's> {
    pub(super) address: u16,
    pub(super) symbols: &'a Symbols<'s>,
}

#[derive(Clone, Copy)]
pub(super) struct Value {
    known: Option<i32>,
    pub(super) byte_sized: bool,
}

impl Value {
    fn known(number: i32) -> Self {
        Self {
            known: Some(number),
            byte_sized: u8::try_from(number).is_ok(),
        }
    }

    fn unknown(byte_sized: bool) -> Self {
        Self {
            known: None,
            byte_sized,
        }
    }
}

impl Context<'_, '_> {
    pub(super) fn required(&self, source: &str) -> ExprResult<i32> {
        self.evaluate(source)?
            .known
            .ok_or("Assembly label must be defined here")
    }

    pub(super) fn evaluate(&self, source: &str) -> ExprResult<Value> {
        let mut parser = Parser {
            remaining: source,
            context: self,
        };
        let result = parser.expression(0, 0)?;
        if parser.remaining.trim().is_empty() {
            Ok(result)
        } else {
            Err("Invalid assembly expression")
        }
    }
}

pub(super) fn is_label(name: &str) -> bool {
    name.len() <= 128
        && name.as_bytes().first().copied().is_some_and(label_start)
        && name.bytes().all(label_continue)
}

fn label_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

fn label_continue(byte: u8) -> bool {
    label_start(byte) || byte.is_ascii_digit()
}

struct Parser<'e, 'a, 's> {
    remaining: &'e str,
    context: &'a Context<'a, 's>,
}

impl<'e> Parser<'e, '_, '_> {
    fn peek(&mut self) -> Option<u8> {
        self.remaining = self.remaining.trim_start();
        self.remaining.as_bytes().first().copied()
    }

    // Every caller only consumes validated ASCII expression text.
    fn take(&mut self, count: usize) -> &'e str {
        let (text, remaining) = self.remaining.split_at(count);
        self.remaining = remaining;
        text
    }

    fn take_while(&mut self, mut predicate: impl FnMut(u8) -> bool) -> &'e str {
        self.take(
            self.remaining
                .bytes()
                .take_while(|&byte| predicate(byte))
                .count(),
        )
    }

    fn expression(&mut self, min_precedence: u8, depth: usize) -> ExprResult<Value> {
        let mut left = self.primary(depth)?;
        while let Some(op) = self.peek() {
            let precedence = match op {
                b'*' | b'/' | b'&' | b'^' => 2,
                b'+' | b'-' | b'|' => 1,
                _ => break,
            };
            if precedence < min_precedence {
                break;
            }
            self.take(1);
            let right = self.expression(precedence + 1, depth + 1)?;
            left = binary(op, left, right)?;
        }
        Ok(left)
    }

    fn primary(&mut self, depth: usize) -> ExprResult<Value> {
        if depth > MAX_DEPTH {
            return Err("Assembly expression nesting exceeds 32");
        }
        let value = match self.peek() {
            Some(b'+') => {
                self.take(1);
                return self.primary(depth + 1);
            }
            Some(b'-') => {
                self.take(1);
                let Some(value) = self.primary(depth + 1)?.known else {
                    return Ok(Value::unknown(false));
                };
                value.checked_neg().ok_or("Assembly expression overflow")?
            }
            Some(op @ (b'<' | b'>')) => {
                self.take(1);
                let Some(value) = self.primary(depth + 1)?.known else {
                    return Ok(Value::unknown(true));
                };
                let shift = if op == b'<' { 0 } else { 8 };
                (value >> shift) & 0xff
            }
            Some(b'(') => {
                self.take(1);
                let expression = self.expression(0, depth + 1)?;
                if self.peek() != Some(b')') {
                    return Err("Close the parenthesised assembly expression");
                }
                self.take(1);
                return Ok(expression);
            }
            Some(b'\'') => {
                let [b'\'', byte, b'\'', ..] = self.remaining.as_bytes() else {
                    return Err("Use one ASCII character in a character literal");
                };
                let value = i32::from(*byte);
                self.take(3);
                value
            }
            Some(b'*') => {
                self.take(1);
                i32::from(self.context.address)
            }
            Some(b'$') => {
                self.take(1);
                let hex = self.take_while(|byte| byte.is_ascii_hexdigit());
                i32::from_str_radix(hex, 16).map_err(|_| "Invalid hexadecimal literal")?
            }
            Some(b'%') => {
                self.take(1);
                let bits = self.take_while(|byte| matches!(byte, b'0' | b'1'));
                i32::from_str_radix(bits, 2).map_err(|_| "Invalid binary literal")?
            }
            Some(byte) if byte.is_ascii_digit() => self
                .take_while(|byte| byte.is_ascii_digit())
                .parse()
                .map_err(|_| "Invalid decimal literal")?,
            Some(byte) if label_start(byte) => {
                let label = self.take_while(label_continue);
                if !is_label(label) {
                    return Err("Assembly label exceeds 128 characters");
                }
                return Ok(self.context.symbols.get(label).map_or_else(
                    || Value::unknown(false),
                    |&address| Value::known(i32::from(address)),
                ));
            }
            _ => return Err("Expected an assembly expression"),
        };
        Ok(Value::known(value))
    }
}

fn binary(op: u8, left: Value, right: Value) -> ExprResult<Value> {
    if op == b'/' && right.known == Some(0) {
        return Err("Division by zero in assembly expression");
    }
    let (Some(left_number), Some(right_number)) = (left.known, right.known) else {
        // A forward reference normally needs a word. Explicit byte extraction
        // can establish a narrow expression without resolving a pending label.
        return Ok(Value::unknown(left.byte_sized && right.byte_sized));
    };
    let value = match op {
        b'+' => left_number.checked_add(right_number),
        b'-' => left_number.checked_sub(right_number),
        b'*' => left_number.checked_mul(right_number),
        b'/' => left_number.checked_div(right_number),
        b'&' => Some(left_number & right_number),
        b'^' => Some(left_number ^ right_number),
        b'|' => Some(left_number | right_number),
        _ => None,
    };
    value
        .map(Value::known)
        .ok_or("Assembly expression overflow")
}
