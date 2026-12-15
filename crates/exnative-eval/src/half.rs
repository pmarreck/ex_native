//! 16-bit floats, IEEE 754's binary16, as a bitstring's `float-size(16)`
//! segment holds them: built from a float rounded to the nearest one, ties
//! to the one with an even last bit, a value past the largest finite one
//! building infinity, as Erlang builds it; and read back exactly, where
//! infinity and NaN, which are not Erlang floats, match nothing.

/// The 16-bit float nearest `value`, as its bits.
pub fn to_bits(value: f64) -> u16 {
    let sign = if value.is_sign_negative() { 0x8000 } else { 0 };
    let magnitude = value.abs();
    // Halfway between the largest finite value, 65504, and the next power
    // of two: from there on, the nearest is infinity.
    if magnitude >= 65520.0 {
        return sign | 0x7C00;
    }
    if magnitude < 2f64.powi(-14) {
        // Subnormal: a multiple of 2^-24, at most 1024 of them, which is
        // the smallest normal value's bits.
        let scaled = magnitude * 2f64.powi(24);
        return sign | nearest_even(scaled) as u16;
    }
    let bits = magnitude.to_bits();
    let exponent = ((bits >> 52) & 0x7FF) as i32 - 1023;
    let full = (1u64 << 52) | (bits & ((1u64 << 52) - 1));
    let shift = 52 - 10;
    let mut mantissa = full >> shift;
    let rest = full & ((1u64 << shift) - 1);
    let half = 1u64 << (shift - 1);
    if rest > half || (rest == half && mantissa & 1 == 1) {
        mantissa += 1;
    }
    let mut biased = exponent + 15;
    if mantissa == 2048 {
        mantissa = 1024;
        biased += 1;
    }
    if biased >= 31 {
        return sign | 0x7C00;
    }
    sign | ((biased as u16) << 10) | (mantissa - 1024) as u16
}

/// The float a 16-bit float's bits hold, or `None` for infinity or NaN.
pub fn from_bits(bits: u16) -> Option<f64> {
    let sign = if bits & 0x8000 == 0 { 1.0 } else { -1.0 };
    let exponent = i32::from((bits >> 10) & 0x1F);
    let mantissa = f64::from(bits & 0x3FF);
    match exponent {
        0 => Some(sign * mantissa * 2f64.powi(-24)),
        31 => None,
        _ => Some(sign * (1024.0 + mantissa) * 2f64.powi(exponent - 25)),
    }
}

/// `value`, at most 1024, rounded to a whole number, ties to even.
fn nearest_even(value: f64) -> u64 {
    let floor = value.floor();
    let rest = value - floor;
    let floor = floor as u64;
    if rest > 0.5 || (rest == 0.5 && floor % 2 == 1) {
        floor + 1
    } else {
        floor
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_as_erlang_builds() {
        // Pinned Erlang's bits (tests/evaluator/cases/bitstrings.ex).
        for (value, bits) in [
            (1.5, 0x3E00),
            (65504.0, 0x7BFF),
            (65519.0, 0x7BFF),
            (65520.0, 0x7C00),
            (70000.0, 0x7C00),
            (5.960464477539063e-8, 0x0001),
            (0.1, 0x2E66),
            (-2.0, 0xC000),
            (1.0, 0x3C00),
            (-0.0, 0x8000),
        ] {
            assert_eq!(to_bits(value), bits, "{value}");
        }
    }

    #[test]
    fn reads_every_finite_value_back_exactly() {
        for bits in 0..=u16::MAX {
            match from_bits(bits) {
                Some(value) => assert_eq!(to_bits(value), bits, "{bits:#06x}"),
                None => assert_eq!(bits & 0x7C00, 0x7C00, "{bits:#06x}"),
            }
        }
    }

    #[test]
    fn ties_go_to_the_even_last_bit() {
        // Halfway between 1.0 (0x3C00) and the next, 1 + 2^-10 (0x3C01).
        assert_eq!(to_bits(1.0 + 2f64.powi(-11)), 0x3C00);
        // Halfway between 0x3C01 and 0x3C02 goes up to the even 0x3C02.
        assert_eq!(to_bits(1.0 + 3.0 * 2f64.powi(-11)), 0x3C02);
        // Subnormals: halfway between 0x0001 and 0x0002, and 0 and 0x0001.
        assert_eq!(to_bits(1.5 * 2f64.powi(-24)), 0x0002);
        assert_eq!(to_bits(0.5 * 2f64.powi(-24)), 0x0000);
    }
}
