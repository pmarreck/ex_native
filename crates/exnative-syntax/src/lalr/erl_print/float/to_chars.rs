// SPDX-FileCopyrightText: Copyright (c) Microsoft Corporation.
// SPDX-FileCopyrightText: Copyright 2018 Ulf Adams
// SPDX-FileCopyrightText: Copyright 2021 Thomas Depierre
// SPDX-FileCopyrightText: Copyright 2025 Copyright Ericsson AB 2025. All Rights Reserved.
// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception AND BSL-1.0
//
// Adapted into Rust by ExNative from pinned Erlang/OTP's
// erts/emulator/ryu/to_chars.h, operation for operation, with the
// `decimalLength17` of erts/emulator/ryu/d2s.c and the 64-bit division of a
// 64-bit platform.
//
// OTP's note on the license, from the head of to_chars.h:
// The license information in the original file is not super clear.
// Microsoft seems to have changed it from Apache-2.0 to Apache-2.0 WITH
// LLVM-exception which they most likely are not allowed to do as the LLVM
// exception is less restrictive than Apache-2.0 plain. There is not much we
// can do about that though so we use their license.
//
// Library: STL
// Git repository: https://github.com/microsoft/STL
// Commit: e745bad3b1d05b5b19ec652d68abb37865ffa454
// Original function: xcharconv_ryu.h#L1926 of that commit

//! Ryu's `to_chars` as OTP changed it for Erlang: the text of a shortest
//! decimal, in fixed or scientific notation, always with a digit after the
//! point (`1.0e3`, `100.0`) and no `+` in the exponent.

use super::d2s::FloatingDecimal64;
use super::table::DIGIT_TABLE;

/// The number of decimal digits of `v`, which is not an 18, 19 or 20-digit
/// number.
pub(super) fn decimal_length17(v: u64) -> u32 {
    debug_assert!(v < 100_000_000_000_000_000);
    let mut length = 17;
    let mut bound = 10_000_000_000_000_000;
    while length > 1 && v < bound {
        length -= 1;
        bound /= 10;
    }
    length
}

/// Copies the two digits at `DIGIT_TABLE[c..]` to `out[at..]`.
fn put_pair(out: &mut [u8], at: usize, c: u32) {
    let c = c as usize;
    out[at..at + 2].copy_from_slice(&DIGIT_TABLE[c..c + 2]);
}

/// Writes the sign and the text of `v` into `result`, and returns the
/// length written.
pub(super) fn to_chars(v: &FloatingDecimal64, sign: bool, result: &mut [u8]) -> usize {
    // Step 5: Print the decimal representation.
    let mut output = v.mantissa;
    let ryu_exponent = v.exponent;
    let olength = decimal_length17(output);
    let mut scientific_exponent = ryu_exponent + olength as i32 - 1;

    let (lower, upper);
    if olength == 1 {
        // Value | Fixed    | Scientific
        // 1e-4  | "0.0001" | "1.0e-4"
        // 1e2   | "100.0"  | "1.0e2"
        lower = -4;
        upper = 2;
    } else if scientific_exponent >= 10 {
        // Value        | Fixed           | Scientific
        // 123456789e1  | "1234567890.0"  | "1.23456789e9"
        // 123456789e2  | "12345678900.0" | "1.23456789e10"
        lower = -(olength as i32 + 2);
        upper = 2;
    } else {
        // Value   | Fixed      | Scientific
        // 1234e-6 | "0.001234" | "1.234e-4"
        // 1234e1  | "12340.0"  | "1.234e4"
        lower = -(olength as i32 + 2);
        upper = 1;
    }

    let fixed = if lower <= ryu_exponent && ryu_exponent <= upper {
        // The edge cases of the range (-2^53, 2^53) that the bounds above
        // do not capture.
        !((output >= (1u64 << 53) && ryu_exponent == 0)
            || (output > (1u64 << 52) / 5 && ryu_exponent == 1)
            || (output > (1u64 << 51) / 25 && ryu_exponent == 2))
    } else {
        false
    };

    if sign {
        result[0] = b'-';
    }
    let sign = usize::from(sign);
    let out = &mut result[sign..];
    let olength = olength as usize;

    if fixed {
        // Example: output == 1729, olength == 4
        //
        // ryu_exponent | Printed  | whole_digits | total_fixed_length
        //            1 | 17290.0  |  5           | whole_digits + 2
        //            0 | 1729.0   |  4           |
        //           -1 | 172.9    |  3           | olength + 1
        //           -2 | 17.29    |  2           |
        //           -3 | 1.729    |  1           |
        //           -4 | 0.1729   |  0           | 2 - ryu_exponent
        //           -5 | 0.01729  | -1           |
        //           -6 | 0.001729 | -2           |
        let whole_digits = olength as i32 + ryu_exponent;

        let total_fixed_length = if ryu_exponent >= 0 {
            (whole_digits + 2) as usize
        } else if whole_digits > 0 {
            olength + 1
        } else {
            (2 - ryu_exponent) as usize
        };

        // Print the digits, left-aligned (exponent >= 0) or right-aligned
        // within `out[..total_fixed_length]`.
        let mut mid = if ryu_exponent >= 0 {
            olength
        } else {
            total_fixed_length
        };

        if (output >> 32) != 0 {
            // Cut off 8 digits, so the rest fits into 32 bits.
            let q = output / 100_000_000;
            let mut output2 = (output - 100_000_000 * q) as u32;
            output = q;

            let c = output2 % 10000;
            output2 /= 10000;
            let d = output2 % 10000;
            let c0 = (c % 100) << 1;
            let c1 = (c / 100) << 1;
            let d0 = (d % 100) << 1;
            let d1 = (d / 100) << 1;

            for pair in [c0, c1, d0, d1] {
                mid -= 2;
                put_pair(out, mid, pair);
            }
        }
        let mut output2 = output as u32;
        while output2 >= 10000 {
            let c = output2 % 10000;
            output2 /= 10000;
            let c0 = (c % 100) << 1;
            let c1 = (c / 100) << 1;
            mid -= 2;
            put_pair(out, mid, c0);
            mid -= 2;
            put_pair(out, mid, c1);
        }
        if output2 >= 100 {
            let c = (output2 % 100) << 1;
            output2 /= 100;
            mid -= 2;
            put_pair(out, mid, c);
        }
        if output2 >= 10 {
            let c = output2 << 1;
            mid -= 2;
            put_pair(out, mid, c);
        } else {
            mid -= 1;
            out[mid] = b'0' + output2 as u8;
        }

        if ryu_exponent > 0 {
            // case "172900.0"
            let zeros = ryu_exponent as usize;
            out[olength..olength + zeros].fill(b'0');
            out[olength + zeros] = b'.';
            out[olength + zeros + 1] = b'0';
        } else if ryu_exponent == 0 {
            // case "1729.0"
            out[olength] = b'.';
            out[olength + 1] = b'0';
        } else if whole_digits > 0 {
            // case "17.29"
            let whole = whole_digits as usize;
            out.copy_within(1..1 + whole, 0);
            out[whole] = b'.';
        } else {
            // case "0.001729"
            out[0] = b'0';
            out[1] = b'.';
            let zeros = (-whole_digits) as usize;
            out[2..2 + zeros].fill(b'0');
        }

        return total_fixed_length + sign;
    }

    // The exponent has no sign unless it is negative.
    let scientific_exponent_length = if scientific_exponent <= -100 {
        5 // "e-100"
    } else if scientific_exponent <= -10 || scientific_exponent >= 100 {
        4 // "e-10" or "e100"
    } else if (scientific_exponent > -10 && scientific_exponent < 0) || scientific_exponent >= 10 {
        3 // "e-9" or "e10"
    } else {
        2 // "e1"
    };

    // digits + decimal point + possible 0 after decimal point + exponent
    let total_scientific_length =
        olength + 1 + usize::from(olength == 1) + scientific_exponent_length;

    // Print the decimal digits.
    let mut i = 0usize;
    if (output >> 32) != 0 {
        let q = output / 100_000_000;
        let mut output2 = (output as u32).wrapping_sub(100_000_000u32.wrapping_mul(q as u32));
        output = q;

        let c = output2 % 10000;
        output2 /= 10000;
        let d = output2 % 10000;
        let c0 = (c % 100) << 1;
        let c1 = (c / 100) << 1;
        let d0 = (d % 100) << 1;
        let d1 = (d / 100) << 1;
        put_pair(out, olength - i - 1, c0);
        put_pair(out, olength - i - 3, c1);
        put_pair(out, olength - i - 5, d0);
        put_pair(out, olength - i - 7, d1);
        i += 8;
    }
    let mut output2 = output as u32;
    while output2 >= 10000 {
        let c = output2 % 10000;
        output2 /= 10000;
        let c0 = (c % 100) << 1;
        let c1 = (c / 100) << 1;
        put_pair(out, olength - i - 1, c0);
        put_pair(out, olength - i - 3, c1);
        i += 4;
    }
    if output2 >= 100 {
        let c = (output2 % 100) << 1;
        output2 /= 100;
        put_pair(out, olength - i - 1, c);
    }
    if output2 >= 10 {
        let c = (output2 << 1) as usize;
        // The decimal point goes between these two digits.
        out[2] = DIGIT_TABLE[c + 1];
        out[0] = DIGIT_TABLE[c];
    } else {
        out[0] = b'0' + output2 as u8;
    }

    // Print the decimal point; OTP always prints a ".0" after one digit.
    let mut index;
    if olength > 1 {
        out[1] = b'.';
        index = olength + 1;
    } else {
        out[1] = b'.';
        out[2] = b'0';
        index = olength + 2;
    }

    // Print the exponent.
    out[index] = b'e';
    index += 1;
    if scientific_exponent < 0 {
        out[index] = b'-';
        index += 1;
        scientific_exponent = -scientific_exponent;
    }

    if scientific_exponent >= 100 {
        let c = scientific_exponent % 10;
        let at = 2 * (scientific_exponent / 10) as usize;
        out[index..index + 2].copy_from_slice(&DIGIT_TABLE[at..at + 2]);
        out[index + 2] = b'0' + c as u8;
    } else if scientific_exponent >= 10 {
        let at = 2 * scientific_exponent as usize;
        out[index..index + 2].copy_from_slice(&DIGIT_TABLE[at..at + 2]);
    } else {
        out[index] = b'0' + scientific_exponent as u8;
    }

    total_scientific_length + sign
}
