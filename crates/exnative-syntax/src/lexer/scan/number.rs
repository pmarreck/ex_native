//! Number literals: decimal, hexadecimal (`0x`), octal (`0o`) and binary
//! (`0b`) integers of any size, with `_` between digits, and floats, which
//! need digits on both sides of the point and may have an exponent.

use super::{Scanner, identifier_continue, unsupported};
use crate::lexer::Kind;
use crate::parse::ParseError;
use crate::term::Integer;

impl Scanner<'_> {
    pub(super) fn number(&mut self, line: usize, column: usize) -> Result<Kind, ParseError> {
        if self.peek(0) == Some('0') {
            let base = match self.peek(1) {
                Some('x') => Some(16),
                Some('o') => Some(8),
                Some('b') => Some(2),
                _ => None,
            };
            if let Some(base) = base {
                self.advance();
                self.advance();
                // Elixir's tokenizer takes the digits of the base, with `_`
                // only between two of them, and stops: what follows starts
                // the next token (`0x1For 2` is `31 or 2`).
                let mut digits = String::new();
                while let Some(c) = self.peek(0) {
                    let between = c == '_'
                        && digits.chars().last().is_some_and(|d| d.is_digit(base))
                        && self.peek(1).is_some_and(|d| d.is_digit(base));
                    if !c.is_digit(base) && !between {
                        break;
                    }
                    digits.push(c);
                    self.advance();
                }
                if digits.is_empty() {
                    return unsupported("malformed integer", line, column);
                }
                return Ok(Kind::Integer(in_base(&digits.replace('_', ""), base)));
            }
        }
        let mut text = self.digits(|c| c.is_ascii_digit());
        let fraction =
            self.peek(0) == Some('.') && self.peek(1).is_some_and(|c| c.is_ascii_digit());
        if !fraction {
            return self.integer(&text, 10, line, column);
        }
        self.advance();
        text.push('.');
        text.push_str(&self.digits(|c| c.is_ascii_digit()));
        if matches!(self.peek(0), Some('e' | 'E')) {
            let sign = matches!(self.peek(1), Some('+' | '-'));
            if !self
                .peek(if sign { 2 } else { 1 })
                .is_some_and(|c| c.is_ascii_digit())
            {
                return unsupported("float exponent", line, column);
            }
            text.push('e');
            self.advance();
            if sign {
                text.push(self.advance().unwrap());
            }
            text.push_str(&self.digits(|c| c.is_ascii_digit()));
        }
        if text.contains("_.")
            || text.contains("._")
            || text.contains("_e")
            || text.ends_with('_')
            || text.contains("__")
        {
            return unsupported("malformed float", line, column);
        }
        if self.peek(0).is_some_and(identifier_continue) {
            return unsupported("float followed by a letter", line, column);
        }
        match text.replace('_', "").parse::<f64>() {
            Ok(value) if value.is_finite() => Ok(Kind::Float(value)),
            _ => unsupported("float out of range", line, column),
        }
    }

    /// Digits accepted by `accept`, with underscores, as written.
    fn digits(&mut self, accept: impl Fn(char) -> bool) -> String {
        let mut text = String::new();
        while let Some(c) = self.peek(0).filter(|&c| accept(c) || c == '_') {
            text.push(c);
            self.advance();
        }
        text
    }

    fn integer(
        &mut self,
        digits: &str,
        base: u32,
        line: usize,
        column: usize,
    ) -> Result<Kind, ParseError> {
        if digits.is_empty()
            || digits.starts_with('_')
            || digits.ends_with('_')
            || digits.contains("__")
        {
            return unsupported("malformed integer", line, column);
        }
        if self.peek(0).is_some_and(identifier_continue) {
            return unsupported("integer followed by a letter", line, column);
        }
        Ok(Kind::Integer(in_base(&digits.replace('_', ""), base)))
    }
}

/// The integer a run of digits in `base` denotes, at any size.
pub(super) fn in_base(digits: &str, base: u32) -> Integer {
    if let Ok(value) = i64::from_str_radix(digits, base) {
        return Integer::Small(value);
    }
    // Little-endian base-256 magnitude, multiplied by the base per digit.
    let mut magnitude: Vec<u8> = Vec::new();
    for digit in digits.chars().map(|c| c.to_digit(base).unwrap()) {
        let mut carry = digit;
        for byte in &mut magnitude {
            let value = u32::from(*byte) * base + carry;
            *byte = (value & 0xff) as u8;
            carry = value >> 8;
        }
        while carry > 0 {
            magnitude.push((carry & 0xff) as u8);
            carry >>= 8;
        }
    }
    Integer::from_magnitude(false, magnitude)
}

#[cfg(test)]
mod tests {
    use super::in_base;
    use crate::term::Integer;

    #[test]
    fn converts_integers_of_any_size_and_base() {
        assert_eq!(in_base("42", 10), Integer::Small(42));
        assert_eq!(in_base("1F", 16), Integer::Small(31));
        // 2^64 = 18446744073709551616
        let two_to_64 = Integer::Big {
            negative: false,
            magnitude: vec![0, 0, 0, 0, 0, 0, 0, 0, 1],
        };
        assert_eq!(in_base("18446744073709551616", 10), two_to_64);
        assert_eq!(in_base("10000000000000000", 16), two_to_64);
    }
}
