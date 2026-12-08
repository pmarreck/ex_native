// SPDX-License-Identifier: Apache-2.0 OR BSL-1.0
// SPDX-FileCopyrightText: Copyright 2018 Ulf Adams
// SPDX-FileCopyrightText: Copyright 2021 Thomas Depierre
// SPDX-FileCopyrightText: Copyright 2025 Copyright Ericsson AB 2025. All Rights Reserved.
//
// Adapted into Rust by ExNative from pinned Erlang/OTP's
// erts/emulator/ryu/d2s.c, erts/emulator/ryu/d2s_intrinsics.h and
// erts/emulator/ryu/common.h, operation for operation. The code follows the
// path of `d2s_buffered_n`, with the 128-bit integer type of the
// `HAS_UINT128` build and the 64-bit division of a 64-bit platform.

//! Ryu's `d2s`, which OTP's `float_to_list(F, [short])` calls through
//! `d2s_buffered_n` (erts/emulator/beam/bif.c): the shortest decimal digits
//! that read back as the same float, which of two equally short candidates
//! it takes on a tie, and the layout of the text (`to_chars.rs`).

use super::table::{
    DOUBLE_POW5_BITCOUNT, DOUBLE_POW5_INV_BITCOUNT, DOUBLE_POW5_INV_SPLIT, DOUBLE_POW5_SPLIT,
};
use super::to_chars::to_chars;

const DOUBLE_MANTISSA_BITS: u32 = 52;
const DOUBLE_EXPONENT_BITS: u32 = 11;
const DOUBLE_BIAS: i32 = 1023;

/// A floating decimal representing `mantissa * 10^exponent`.
pub(super) struct FloatingDecimal64 {
    pub(super) mantissa: u64,
    pub(super) exponent: i32,
}

// The helpers of common.h.

/// `floor(log_10(2^e))`; requires `0 <= e <= 1650`.
fn log10_pow2(e: i32) -> u32 {
    debug_assert!((0..=1650).contains(&e));
    ((e as u32).wrapping_mul(78913)) >> 18
}

/// `floor(log_10(5^e))`; requires `0 <= e <= 2620`.
fn log10_pow5(e: i32) -> u32 {
    debug_assert!((0..=2620).contains(&e));
    ((e as u32).wrapping_mul(732923)) >> 20
}

/// `ceil(log_2(5^e))`, or 1 for `e == 0`; requires `0 <= e <= 3528`.
fn pow5bits(e: i32) -> i32 {
    debug_assert!((0..=3528).contains(&e));
    (((e as u32).wrapping_mul(1217359) >> 19) + 1) as i32
}

/// The text of a float that has no digits to print: NaN, an infinity, or a
/// zero. Returns the length.
fn copy_special_str(result: &mut [u8], sign: bool, exponent: bool, mantissa: bool) -> usize {
    if mantissa {
        result[..3].copy_from_slice(b"NaN");
        return 3;
    }
    if sign {
        result[0] = b'-';
    }
    let sign = usize::from(sign);
    if exponent {
        result[sign..sign + 8].copy_from_slice(b"Infinity");
        return sign + 8;
    }
    // OTP writes zero as "0.0", not "0E0".
    result[sign..sign + 3].copy_from_slice(b"0.0");
    sign + 3
}

// The helpers of d2s_intrinsics.h.

fn pow5_factor(mut value: u64) -> u32 {
    let m_inv_5: u64 = 14757395258967641293; // 5 * m_inv_5 = 1 (mod 2^64)
    let n_div_5: u64 = 3689348814741910323; // #{ n | n = 0 (mod 2^64) } = 2^64 / 5
    let mut count = 0;
    loop {
        debug_assert!(value != 0);
        value = value.wrapping_mul(m_inv_5);
        if value > n_div_5 {
            break;
        }
        count += 1;
    }
    count
}

/// Whether `value` is divisible by 5^p.
fn multiple_of_power_of_5(value: u64, p: u32) -> bool {
    pow5_factor(value) >= p
}

/// Whether `value` is divisible by 2^p.
fn multiple_of_power_of_2(value: u64, p: u32) -> bool {
    debug_assert!(value != 0);
    debug_assert!(p < 64);
    value & ((1u64 << p) - 1) == 0
}

fn mul_shift_64(m: u64, mul: &[u64; 2], j: i32) -> u64 {
    let b0 = u128::from(m) * u128::from(mul[0]);
    let b2 = u128::from(m) * u128::from(mul[1]);
    (((b0 >> 64) + b2) >> (j - 64)) as u64
}

/// Returns `(vr, vp, vm)`.
fn mul_shift_all_64(m: u64, mul: &[u64; 2], j: i32, mm_shift: u32) -> (u64, u64, u64) {
    let vp = mul_shift_64(4 * m + 2, mul, j);
    let vm = mul_shift_64(4 * m - 1 - u64::from(mm_shift), mul, j);
    (mul_shift_64(4 * m, mul, j), vp, vm)
}

/// `x - 10 * (x / 10)` on the low 32 bits, as the C code writes it.
fn mod10(x: u64, div10: u64) -> u32 {
    (x as u32).wrapping_sub(10u32.wrapping_mul(div10 as u32))
}

fn d2d(ieee_mantissa: u64, ieee_exponent: u32) -> FloatingDecimal64 {
    let (e2, m2);
    if ieee_exponent == 0 {
        // We subtract 2 so that the bounds computation has 2 additional bits.
        e2 = 1 - DOUBLE_BIAS - DOUBLE_MANTISSA_BITS as i32 - 2;
        m2 = ieee_mantissa;
    } else {
        e2 = ieee_exponent as i32 - DOUBLE_BIAS - DOUBLE_MANTISSA_BITS as i32 - 2;
        m2 = (1u64 << DOUBLE_MANTISSA_BITS) | ieee_mantissa;
    }
    let even = m2 & 1 == 0;
    let accept_bounds = even;

    // Step 2: Determine the interval of valid decimal representations.
    let mv = 4 * m2;
    let mm_shift = u32::from(ieee_mantissa != 0 || ieee_exponent <= 1);

    // Step 3: Convert to a decimal power base using 128-bit arithmetic.
    let (mut vr, mut vp, mut vm);
    let e10: i32;
    let mut vm_is_trailing_zeros = false;
    let mut vr_is_trailing_zeros = false;
    if e2 >= 0 {
        let q = log10_pow2(e2) - u32::from(e2 > 3);
        e10 = q as i32;
        let k = DOUBLE_POW5_INV_BITCOUNT + pow5bits(q as i32) - 1;
        let i = -e2 + q as i32 + k;
        (vr, vp, vm) = mul_shift_all_64(m2, &DOUBLE_POW5_INV_SPLIT[q as usize], i, mm_shift);
        if q <= 21 {
            // Only one of mp, mv, and mm can be a multiple of 5, if any.
            let mv_mod5 = (mv as u32).wrapping_sub(5u32.wrapping_mul((mv / 5) as u32));
            if mv_mod5 == 0 {
                vr_is_trailing_zeros = multiple_of_power_of_5(mv, q);
            } else if accept_bounds {
                vm_is_trailing_zeros = multiple_of_power_of_5(mv - 1 - u64::from(mm_shift), q);
            } else {
                vp -= u64::from(multiple_of_power_of_5(mv + 2, q));
            }
        }
    } else {
        let q = log10_pow5(-e2) - u32::from(-e2 > 1);
        e10 = q as i32 + e2;
        let i = -e2 - q as i32;
        let k = pow5bits(i) - DOUBLE_POW5_BITCOUNT;
        let j = q as i32 - k;
        (vr, vp, vm) = mul_shift_all_64(m2, &DOUBLE_POW5_SPLIT[i as usize], j, mm_shift);
        if q <= 1 {
            // {vr,vp,vm} is trailing zeros if {mv,mp,mm} has at least q
            // trailing 0 bits. mv = 4 * m2, so it always has at least two.
            vr_is_trailing_zeros = true;
            if accept_bounds {
                // mm = mv - 1 - mmShift has 1 trailing 0 bit iff mmShift == 1.
                vm_is_trailing_zeros = mm_shift == 1;
            } else {
                // mp = mv + 2 always has at least one trailing 0 bit.
                vp -= 1;
            }
        } else if q < 63 {
            // Whether the full product has at least q trailing zeros.
            vr_is_trailing_zeros = multiple_of_power_of_2(mv, q);
        }
    }

    // Step 4: Find the shortest decimal representation in the interval of
    // valid representations.
    let mut removed: i32 = 0;
    let mut last_removed_digit: u8 = 0;
    let output: u64 = if vm_is_trailing_zeros || vr_is_trailing_zeros {
        // General case, which happens rarely (~0.7%).
        loop {
            let vp_div10 = vp / 10;
            let vm_div10 = vm / 10;
            if vp_div10 <= vm_div10 {
                break;
            }
            let vm_mod10 = mod10(vm, vm_div10);
            let vr_div10 = vr / 10;
            let vr_mod10 = mod10(vr, vr_div10);
            vm_is_trailing_zeros &= vm_mod10 == 0;
            vr_is_trailing_zeros &= last_removed_digit == 0;
            last_removed_digit = vr_mod10 as u8;
            vr = vr_div10;
            vp = vp_div10;
            vm = vm_div10;
            removed += 1;
        }
        if vm_is_trailing_zeros {
            loop {
                let vm_div10 = vm / 10;
                let vm_mod10 = mod10(vm, vm_div10);
                if vm_mod10 != 0 {
                    break;
                }
                let vp_div10 = vp / 10;
                let vr_div10 = vr / 10;
                let vr_mod10 = mod10(vr, vr_div10);
                vr_is_trailing_zeros &= last_removed_digit == 0;
                last_removed_digit = vr_mod10 as u8;
                vr = vr_div10;
                vp = vp_div10;
                vm = vm_div10;
                removed += 1;
            }
        }
        if vr_is_trailing_zeros && last_removed_digit == 5 && vr % 2 == 0 {
            // Round even if the exact number is .....50..0.
            last_removed_digit = 4;
        }
        // We need vr + 1 if vr is outside bounds or we need to round up.
        vr + u64::from(
            (vr == vm && (!accept_bounds || !vm_is_trailing_zeros)) || last_removed_digit >= 5,
        )
    } else {
        // Specialized for the common case (~99.3%).
        let mut round_up = false;
        let vp_div100 = vp / 100;
        let vm_div100 = vm / 100;
        if vp_div100 > vm_div100 {
            // Optimization: remove two digits at a time (~86.2%).
            let vr_div100 = vr / 100;
            let vr_mod100 = (vr as u32).wrapping_sub(100u32.wrapping_mul(vr_div100 as u32));
            round_up = vr_mod100 >= 50;
            vr = vr_div100;
            vp = vp_div100;
            vm = vm_div100;
            removed += 2;
        }
        loop {
            let vp_div10 = vp / 10;
            let vm_div10 = vm / 10;
            if vp_div10 <= vm_div10 {
                break;
            }
            let vr_div10 = vr / 10;
            let vr_mod10 = mod10(vr, vr_div10);
            round_up = vr_mod10 >= 5;
            vr = vr_div10;
            vp = vp_div10;
            vm = vm_div10;
            removed += 1;
        }
        // We need vr + 1 if vr is outside bounds or we need to round up.
        vr + u64::from(vr == vm || round_up)
    };
    FloatingDecimal64 {
        mantissa: output,
        exponent: e10 + removed,
    }
}

fn d2d_small_int(ieee_mantissa: u64, ieee_exponent: u32) -> Option<FloatingDecimal64> {
    let m2 = (1u64 << DOUBLE_MANTISSA_BITS) | ieee_mantissa;
    let e2 = ieee_exponent as i32 - DOUBLE_BIAS - DOUBLE_MANTISSA_BITS as i32;

    if e2 > 0 {
        // f = m2 * 2^e2 >= 2^53 is an integer.
        return None;
    }
    if e2 < -52 {
        // f < 1.
        return None;
    }
    // Since 2^52 <= m2 < 2^53 and 0 <= -e2 <= 52: 1 <= f = m2 / 2^-e2 < 2^53.
    // Test if the lower -e2 bits of the significand are 0.
    let mask = (1u64 << -e2) - 1;
    if m2 & mask != 0 {
        return None;
    }
    // f is an integer in the range [1, 2^53); the mantissa might contain
    // trailing (decimal) zeros.
    Some(FloatingDecimal64 {
        mantissa: m2 >> -e2,
        exponent: 0,
    })
}

/// Writes `f` as `float_to_list(F, [short])` does into `result`, and returns
/// the length written.
pub(super) fn d2s_buffered_n(f: f64, result: &mut [u8]) -> usize {
    // Step 1: Decode the floating-point number, and unify normalized and
    // subnormal cases.
    let bits = f.to_bits();

    let ieee_sign = (bits >> (DOUBLE_MANTISSA_BITS + DOUBLE_EXPONENT_BITS)) & 1 != 0;
    let ieee_mantissa = bits & ((1u64 << DOUBLE_MANTISSA_BITS) - 1);
    let ieee_exponent =
        ((bits >> DOUBLE_MANTISSA_BITS) & ((1u64 << DOUBLE_EXPONENT_BITS) - 1)) as u32;
    // Case distinction; exit early for the easy cases.
    if ieee_exponent == (1u32 << DOUBLE_EXPONENT_BITS) - 1
        || (ieee_exponent == 0 && ieee_mantissa == 0)
    {
        return copy_special_str(result, ieee_sign, ieee_exponent != 0, ieee_mantissa != 0);
    }

    let v = match d2d_small_int(ieee_mantissa, ieee_exponent) {
        Some(mut v) => {
            // For small integers the mantissa might contain trailing zeros;
            // for scientific notation they move into the exponent.
            loop {
                let q = v.mantissa / 10;
                let r = (v.mantissa as u32).wrapping_sub(10u32.wrapping_mul(q as u32));
                if r != 0 {
                    break;
                }
                v.mantissa = q;
                v.exponent += 1;
            }
            v
        }
        None => d2d(ieee_mantissa, ieee_exponent),
    };
    to_chars(&v, ieee_sign, result)
}
