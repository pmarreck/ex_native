//! Integers beyond 64 bits: a sign and a magnitude of 32-bit limbs, least
//! significant first, never with a zero limb last and never a negative
//! zero. Arithmetic is Erlang's: division truncates toward zero, and the
//! remainder takes the dividend's sign. Schoolbook algorithms suffice for
//! what code runs while it compiles.

use std::cmp::Ordering;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Big {
    negative: bool,
    limbs: Vec<u32>,
}

/// Negate a fixed-width little-endian integer, propagating the carry
/// through any zero low words.
fn twos_complement(words: &mut [u32]) {
    let mut carry = true;
    for word in words {
        (*word, carry) = (!*word).overflowing_add(u32::from(carry));
    }
}

impl Big {
    fn new(negative: bool, mut limbs: Vec<u32>) -> Self {
        while limbs.last() == Some(&0) {
            limbs.pop();
        }
        Big {
            negative: negative && !limbs.is_empty(),
            limbs,
        }
    }

    pub fn from_i64(value: i64) -> Self {
        let magnitude = value.unsigned_abs();
        Big::new(value < 0, vec![magnitude as u32, (magnitude >> 32) as u32])
    }

    /// The value as an `i64`, when it fits.
    pub fn to_i64(&self) -> Option<i64> {
        if self.limbs.len() > 2 {
            return None;
        }
        let limb = |at: usize| u64::from(self.limbs.get(at).copied().unwrap_or(0));
        let magnitude = limb(0) | limb(1) << 32;
        if self.negative {
            (magnitude <= i64::MAX as u64 + 1).then(|| (magnitude as i64).wrapping_neg())
        } else {
            i64::try_from(magnitude).ok()
        }
    }

    /// Erlang extends the sign indefinitely. One extra word is enough
    /// to tell how every higher word of the result would look.
    pub(crate) fn bitwise(&self, other: &Self, op: fn(u32, u32) -> u32) -> Self {
        let width = self.limbs.len().max(other.limbs.len()) + 1;
        let words = |n: &Self| {
            let mut limbs = n.limbs.clone();
            limbs.resize(width, 0);
            if n.negative {
                twos_complement(&mut limbs);
            }
            limbs
        };
        let mut result = words(self);
        for (left, right) in result.iter_mut().zip(words(other)) {
            *left = op(*left, right);
        }
        let negative = result[width - 1] != 0;
        if negative {
            twos_complement(&mut result);
        }
        Self::new(negative, result)
    }

    pub fn is_negative(&self) -> bool {
        self.negative
    }

    /// From a sign and a magnitude of bytes, least significant first.
    pub fn from_le_bytes(negative: bool, bytes: &[u8]) -> Self {
        let limbs = bytes
            .chunks(4)
            .map(|chunk| {
                let mut limb = [0u8; 4];
                limb[..chunk.len()].copy_from_slice(chunk);
                u32::from_le_bytes(limb)
            })
            .collect();
        Big::new(negative, limbs)
    }

    /// The sign and the magnitude's bytes, least significant first,
    /// without zero bytes last.
    pub fn to_le_bytes(&self) -> (bool, Vec<u8>) {
        let mut bytes: Vec<u8> = self
            .limbs
            .iter()
            .flat_map(|limb| limb.to_le_bytes())
            .collect();
        while bytes.last() == Some(&0) {
            bytes.pop();
        }
        (self.negative, bytes)
    }

    pub fn neg(&self) -> Self {
        Big::new(!self.negative, self.limbs.clone())
    }

    pub fn abs(&self) -> Self {
        Big::new(false, self.limbs.clone())
    }

    pub fn add(&self, other: &Big) -> Self {
        if self.negative == other.negative {
            return Big::new(self.negative, add_magnitudes(&self.limbs, &other.limbs));
        }
        match compare_magnitudes(&self.limbs, &other.limbs) {
            Ordering::Equal => Big::new(false, Vec::new()),
            Ordering::Greater => Big::new(self.negative, sub_magnitudes(&self.limbs, &other.limbs)),
            Ordering::Less => Big::new(other.negative, sub_magnitudes(&other.limbs, &self.limbs)),
        }
    }

    pub fn sub(&self, other: &Big) -> Self {
        self.add(&other.neg())
    }

    pub fn mul(&self, other: &Big) -> Self {
        let mut product = vec![0u32; self.limbs.len() + other.limbs.len()];
        for (i, &a) in self.limbs.iter().enumerate() {
            let mut carry = 0u64;
            for (j, &b) in other.limbs.iter().enumerate() {
                let sum = u64::from(product[i + j]) + u64::from(a) * u64::from(b) + carry;
                product[i + j] = sum as u32;
                carry = sum >> 32;
            }
            product[i + other.limbs.len()] = carry as u32;
        }
        Big::new(self.negative != other.negative, product)
    }

    /// Quotient truncated toward zero and the remainder, which takes the
    /// dividend's sign; `None` for a zero divisor.
    pub fn div_rem(&self, other: &Big) -> Option<(Big, Big)> {
        if other.limbs.is_empty() {
            return None;
        }
        let (quotient, remainder) = div_rem_magnitudes(&self.limbs, &other.limbs);
        Some((
            Big::new(self.negative != other.negative, quotient),
            Big::new(self.negative, remainder),
        ))
    }

    pub fn compare(&self, other: &Big) -> Ordering {
        match (self.negative, other.negative) {
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
            (false, false) => compare_magnitudes(&self.limbs, &other.limbs),
            (true, true) => compare_magnitudes(&other.limbs, &self.limbs),
        }
    }

    /// The decimal digits, with a minus sign when negative.
    pub fn to_decimal(&self) -> String {
        if self.limbs.is_empty() {
            return "0".to_owned();
        }
        let mut chunks = Vec::new();
        let mut rest = self.limbs.clone();
        while !rest.is_empty() {
            let (quotient, remainder) = div_rem_limb(&rest, 1_000_000_000);
            chunks.push(remainder);
            rest = quotient;
            while rest.last() == Some(&0) {
                rest.pop();
            }
        }
        let mut text = if self.negative {
            "-".to_owned()
        } else {
            String::new()
        };
        let mut chunks = chunks.into_iter().rev();
        if let Some(first) = chunks.next() {
            text.push_str(&first.to_string());
        }
        for chunk in chunks {
            text.push_str(&format!("{chunk:09}"));
        }
        text
    }

    /// The integer a finite float with no fractional part is.
    pub fn from_integral_f64(value: f64) -> Option<Big> {
        if !value.is_finite() || value.fract() != 0.0 {
            return None;
        }
        let bits = value.to_bits();
        let exponent = ((bits >> 52) & 0x7ff) as i64;
        let mantissa = if exponent == 0 {
            (bits & ((1 << 52) - 1)) << 1
        } else {
            (bits & ((1 << 52) - 1)) | (1 << 52)
        };
        let shift = exponent - 1075;
        let mut magnitude = Big::new(false, vec![mantissa as u32, (mantissa >> 32) as u32]);
        if shift >= 0 {
            magnitude = magnitude.shift_left(shift as usize);
        } else {
            let (quotient, _) = div_rem_magnitudes(
                &magnitude.limbs,
                &Big::from_i64(1).shift_left((-shift) as usize).limbs,
            );
            magnitude = Big::new(false, quotient);
        }
        Some(if value < 0.0 {
            magnitude.neg()
        } else {
            magnitude
        })
    }

    /// 2 to the power `exponent`.
    pub fn power_of_two(exponent: usize) -> Big {
        Big::from_i64(1).shift_left(exponent)
    }

    fn shift_left(&self, bits: usize) -> Big {
        let (limbs, bits) = (bits / 32, bits % 32);
        let mut shifted = vec![0u32; limbs];
        let mut carry = 0u32;
        for &limb in &self.limbs {
            if bits == 0 {
                shifted.push(limb);
            } else {
                shifted.push(limb << bits | carry);
                carry = limb >> (32 - bits);
            }
        }
        shifted.push(carry);
        Big::new(self.negative, shifted)
    }

    /// The nearest float, or `None` past the largest finite one.
    pub fn to_f64(&self) -> Option<f64> {
        let mut value = 0.0f64;
        for &limb in self.limbs.iter().rev() {
            value = value * 4_294_967_296.0 + f64::from(limb);
        }
        let value = if self.negative { -value } else { value };
        value.is_finite().then_some(value)
    }
}

fn compare_magnitudes(a: &[u32], b: &[u32]) -> Ordering {
    a.len()
        .cmp(&b.len())
        .then_with(|| a.iter().rev().cmp(b.iter().rev()))
}

fn add_magnitudes(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut sum = Vec::with_capacity(a.len().max(b.len()) + 1);
    let mut carry = 0u64;
    for at in 0..a.len().max(b.len()) {
        let total = u64::from(a.get(at).copied().unwrap_or(0))
            + u64::from(b.get(at).copied().unwrap_or(0))
            + carry;
        sum.push(total as u32);
        carry = total >> 32;
    }
    sum.push(carry as u32);
    sum
}

/// `a - b` for `a` at least `b`.
fn sub_magnitudes(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut difference = Vec::with_capacity(a.len());
    let mut borrow = 0i64;
    for (at, &limb) in a.iter().enumerate() {
        let mut total = i64::from(limb) - i64::from(b.get(at).copied().unwrap_or(0)) - borrow;
        borrow = 0;
        if total < 0 {
            total += 1 << 32;
            borrow = 1;
        }
        difference.push(total as u32);
    }
    difference
}

fn div_rem_limb(a: &[u32], divisor: u32) -> (Vec<u32>, u32) {
    let mut quotient = vec![0u32; a.len()];
    let mut remainder = 0u64;
    for at in (0..a.len()).rev() {
        let current = remainder << 32 | u64::from(a[at]);
        quotient[at] = (current / u64::from(divisor)) as u32;
        remainder = current % u64::from(divisor);
    }
    (quotient, remainder as u32)
}

/// Long division bit by bit.
fn div_rem_magnitudes(a: &[u32], b: &[u32]) -> (Vec<u32>, Vec<u32>) {
    if let [divisor] = b {
        let (quotient, remainder) = div_rem_limb(a, *divisor);
        return (quotient, vec![remainder]);
    }
    let mut quotient = vec![0u32; a.len()];
    let mut remainder: Vec<u32> = Vec::new();
    for bit in (0..a.len() * 32).rev() {
        // remainder = remainder * 2 + the next bit of a.
        let mut carry = (a[bit / 32] >> (bit % 32)) & 1;
        for limb in remainder.iter_mut() {
            let next = *limb >> 31;
            *limb = *limb << 1 | carry;
            carry = next;
        }
        if carry != 0 {
            remainder.push(carry);
        }
        while remainder.last() == Some(&0) {
            remainder.pop();
        }
        if compare_magnitudes(&remainder, b) != Ordering::Less {
            remainder = sub_magnitudes(&remainder, b);
            while remainder.last() == Some(&0) {
                remainder.pop();
            }
            quotient[bit / 32] |= 1 << (bit % 32);
        }
    }
    (quotient, remainder)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn big(text: &str) -> Big {
        let (negative, digits) = match text.strip_prefix('-') {
            Some(digits) => (true, digits),
            None => (false, text),
        };
        let ten = Big::from_i64(10);
        let mut value = Big::from_i64(0);
        for digit in digits.bytes() {
            value = value.mul(&ten).add(&Big::from_i64(i64::from(digit - b'0')));
        }
        if negative { value.neg() } else { value }
    }

    #[test]
    fn arithmetic_crosses_64_bits_both_ways() {
        let max = Big::from_i64(i64::MAX);
        let past = max.add(&Big::from_i64(1));
        assert_eq!(past.to_decimal(), "9223372036854775808");
        assert_eq!(past.to_i64(), None);
        assert_eq!(past.sub(&Big::from_i64(1)).to_i64(), Some(i64::MAX));
        assert_eq!(Big::from_i64(i64::MIN).to_i64(), Some(i64::MIN));
        let square = past.mul(&past);
        assert_eq!(
            square.to_decimal(),
            "85070591730234615865843651857942052864"
        );
        let (quotient, remainder) = square.div_rem(&past.add(&Big::from_i64(3))).unwrap();
        assert_eq!(quotient.to_decimal(), "9223372036854775805");
        assert_eq!(remainder.to_decimal(), "9");
    }

    #[test]
    fn division_truncates_and_the_remainder_takes_the_dividend_s_sign() {
        let a = big("-100000000000000000000007");
        let b = big("10000000000000000000000");
        let (quotient, remainder) = a.div_rem(&b).unwrap();
        assert_eq!(quotient.to_decimal(), "-10");
        assert_eq!(remainder.to_decimal(), "-7");
        assert!(a.div_rem(&Big::from_i64(0)).is_none());
    }

    #[test]
    fn floats_convert_both_ways() {
        let value = Big::from_integral_f64(1e20).unwrap();
        assert_eq!(value.to_decimal(), "100000000000000000000");
        assert_eq!(value.to_f64(), Some(1e20));
        assert_eq!(Big::from_integral_f64(-3.0).unwrap().to_i64(), Some(-3));
        assert!(Big::from_integral_f64(1.5).is_none());
    }

    #[test]
    fn bytes_round_trip() {
        let value = big("-123456789012345678901234567890");
        let (negative, bytes) = value.to_le_bytes();
        assert_eq!(Big::from_le_bytes(negative, &bytes), value);
    }
}
