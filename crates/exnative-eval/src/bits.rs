//! Bitstrings: a sequence of bits, the most significant first in each
//! byte, as Erlang keeps them. A binary is one whose length is a whole
//! number of bytes; the bits past the length in the last byte are zero.

use std::cmp::Ordering;

use crate::bigint::Big;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bits {
    bytes: Vec<u8>,
    len: usize,
}

impl Bits {
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        let len = bytes.len() * 8;
        Bits { bytes, len }
    }

    /// `len` bits of `bytes`, the rest of its last byte cleared.
    pub fn from_parts(mut bytes: Vec<u8>, len: usize) -> Self {
        bytes.truncate(len.div_ceil(8));
        bytes.resize(len.div_ceil(8), 0);
        if len % 8 != 0
            && let Some(last) = bytes.last_mut()
        {
            *last &= 0xffu8 << (8 - len % 8);
        }
        Bits { bytes, len }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn into_parts(self) -> (Vec<u8>, usize) {
        (self.bytes, self.len)
    }

    pub fn bit(&self, at: usize) -> bool {
        self.bytes[at / 8] & (0x80 >> (at % 8)) != 0
    }

    pub fn push_bit(&mut self, bit: bool) {
        if self.len % 8 == 0 {
            self.bytes.push(0);
        }
        if bit {
            let last = self.bytes.len() - 1;
            self.bytes[last] |= 0x80 >> (self.len % 8);
        }
        self.len += 1;
    }

    pub fn push_bits(&mut self, other: &Bits) {
        if self.len % 8 == 0 {
            self.bytes.extend_from_slice(&other.bytes);
            self.len += other.len;
            return;
        }
        for at in 0..other.len {
            self.push_bit(other.bit(at));
        }
    }

    /// The `len` bits from `from`.
    pub fn slice(&self, from: usize, len: usize) -> Bits {
        if from % 8 == 0 {
            return Bits::from_parts(self.bytes[from / 8..].to_vec(), len);
        }
        let mut sliced = Bits::default();
        for at in from..from + len {
            sliced.push_bit(self.bit(at));
        }
        sliced
    }

    /// The low `size` bits of an integer in two's complement, the most
    /// significant first.
    pub fn push_integer(&mut self, value: &Big, size: usize) {
        let negative = value.is_negative();
        // Two's complement: the bits of a negative n are those of |n| - 1
        // inverted.
        let magnitude = if negative {
            value.abs().sub(&Big::from_i64(1))
        } else {
            value.clone()
        };
        let (_, bytes) = magnitude.to_le_bytes();
        for at in (0..size).rev() {
            let bit = bytes
                .get(at / 8)
                .is_some_and(|byte| byte & (1 << (at % 8)) != 0);
            self.push_bit(bit != negative);
        }
    }

    /// The `size` bits from `from` as an unsigned integer.
    pub fn read_unsigned(&self, from: usize, size: usize) -> Big {
        let mut bytes = vec![0u8; size.div_ceil(8)];
        for offset in 0..size {
            if self.bit(from + offset) {
                let at = size - 1 - offset;
                bytes[at / 8] |= 1 << (at % 8);
            }
        }
        Big::from_le_bytes(false, &bytes)
    }

    /// The `size` bits from `from` as a signed integer in two's
    /// complement.
    pub fn read_signed(&self, from: usize, size: usize) -> Big {
        let unsigned = self.read_unsigned(from, size);
        if size > 0 && self.bit(from) {
            unsigned.sub(&Big::power_of_two(size))
        } else {
            unsigned
        }
    }

    /// The whole bytes from bit `from` on, `count` of them, if there are.
    pub fn read_bytes(&self, from: usize, count: usize) -> Option<Vec<u8>> {
        if from + count * 8 > self.len {
            return None;
        }
        Some((0..count).map(|at| self.read_byte(from + at * 8)).collect())
    }

    fn read_byte(&self, from: usize) -> u8 {
        if from % 8 == 0 {
            return self.bytes[from / 8];
        }
        let shift = from % 8;
        let high = self.bytes[from / 8] << shift;
        let low = self.bytes.get(from / 8 + 1).copied().unwrap_or(0) >> (8 - shift);
        high | low
    }
}

/// Erlang's order of bitstrings: bit by bit, a prefix before what it
/// begins.
pub fn compare(a: &Bits, b: &Bits) -> Ordering {
    let common = a.len.min(b.len);
    let whole = common / 8;
    a.bytes[..whole]
        .cmp(&b.bytes[..whole])
        .then_with(|| {
            (whole * 8..common)
                .map(|at| a.bit(at).cmp(&b.bit(at)))
                .find(|ordering| ordering.is_ne())
                .unwrap_or(Ordering::Equal)
        })
        .then_with(|| a.len.cmp(&b.len))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integers_write_and_read_back_at_any_offset() {
        let mut bits = Bits::default();
        bits.push_integer(&Big::from_i64(5), 3);
        bits.push_integer(&Big::from_i64(-2), 7);
        bits.push_integer(&Big::from_i64(1).add(&Big::power_of_two(70)), 71);
        assert_eq!(bits.len(), 81);
        assert_eq!(bits.read_unsigned(0, 3).to_i64(), Some(5));
        assert_eq!(bits.read_signed(3, 7).to_i64(), Some(-2));
        assert_eq!(bits.read_unsigned(3, 7).to_i64(), Some(126));
        assert_eq!(
            bits.read_unsigned(10, 71),
            Big::from_i64(1).add(&Big::power_of_two(70))
        );
    }

    #[test]
    fn appending_and_slicing_keep_the_bits() {
        let mut bits = Bits::default();
        bits.push_bit(true);
        bits.push_bits(&Bits::from_bytes(vec![0xab, 0xcd]));
        assert_eq!(bits.len(), 17);
        assert_eq!(bits.read_bytes(1, 2), Some(vec![0xab, 0xcd]));
        assert_eq!(bits.slice(1, 16), Bits::from_bytes(vec![0xab, 0xcd]));
        assert_eq!(bits.read_bytes(2, 2), None);
    }

    #[test]
    fn bitstrings_order_bit_by_bit() {
        let short = Bits::from_parts(vec![0b1000_0000], 1);
        let long = Bits::from_parts(vec![0b1000_0000], 2);
        let higher = Bits::from_parts(vec![0b1100_0000], 2);
        assert_eq!(compare(&short, &long), Ordering::Less);
        assert_eq!(compare(&long, &higher), Ordering::Less);
        assert_eq!(compare(&Bits::from_bytes(vec![1]), &higher), Ordering::Less);
    }
}
