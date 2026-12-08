//! Number literals: decimal, hexadecimal (`0x`), octal (`0o`) and binary
//! (`0b`) integers of any size, with `_` between digits, and floats, which
//! need digits on both sides of the point and may have an exponent.

use super::{Scanner, error_with};
use crate::lexer::Kind;
use crate::parse::ParseError;
use crate::term::Integer;

impl Scanner<'_> {
    pub(super) fn number(&mut self, line: usize, column: usize) -> Result<Kind, ParseError> {
        // A base prefix counts only before a digit of its base: `0x` alone
        // and `0xg` are `0` with a letter right after it.
        let base = match (self.peek(0), self.peek(1)) {
            (Some('0'), Some('x')) => Some(16),
            (Some('0'), Some('o')) => Some(8),
            (Some('0'), Some('b')) => Some(2),
            _ => None,
        }
        .filter(|&base| self.peek(2).is_some_and(|digit| digit.is_digit(base)));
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
            return Ok(Kind::Integer(in_base(&digits.replace('_', ""), base)));
        }
        // A decimal number as Elixir's tokenizer reads one: digits, with `_`
        // only before a digit, one fraction of `.` and a digit, and in a
        // float exponents of `e` or `E`, an optional sign and a digit.
        let mut text = String::new();
        let mut float = false;
        loop {
            let digit = |offset: usize| self.peek(offset).is_some_and(|c| c.is_ascii_digit());
            let taken = match self.peek(0) {
                Some('.') if !float && digit(1) => {
                    float = true;
                    2
                }
                Some('_') if digit(1) => 2,
                Some('e' | 'E') if float && matches!(self.peek(1), Some('+' | '-')) && digit(2) => {
                    3
                }
                Some('e' | 'E') if float && digit(1) => 2,
                Some(c) if c.is_ascii_digit() => 1,
                _ => break,
            };
            for _ in 0..taken {
                text.push(self.advance().expect("a character of the number"));
            }
        }
        let digits = text.replace('_', "");
        // A second exponent (`1.0e5e3`) or a value out of range
        // (`1.8e308`) is not a float, which Elixir finds first.
        let value = match float {
            true => match digits.parse::<f64>() {
                Ok(value) if value.is_finite() => Some(value),
                _ => return error_with(crate::lexer::messages::INVALID_FLOAT, &text, line, column),
            },
            false => None,
        };
        // An ASCII letter or `_` right after the number is an error at its
        // start (`1a`, `1_`, `1.5e`, `0x`).
        if let Some(next) = self
            .peek(0)
            .filter(|&c| c.is_ascii_alphabetic() || c == '_')
        {
            let message = crate::lexer::messages::after_number(next, &text);
            return error_with(&message, &next.to_string(), line, column);
        }
        Ok(match value {
            Some(value) => Kind::Float(value),
            None => Kind::Integer(in_base(&digits, 10)),
        })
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
