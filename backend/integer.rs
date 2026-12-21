// Use the same checked operations, promotion, normalization and float
// conversion as SDK programs. The Wasm term arena owns the resource limits.
use super::{Op, Term, Term::*, fail};
#[cfg(feature = "promoted")]
use std::{cmp::Ordering, rc::Rc};

#[allow(dead_code)]
mod checked {
    include!(env!("CHECKED_SOURCE"));
}
use checked::{BinaryOp, CheckedError, Unary};

#[allow(dead_code)]
enum RuntimeError {
    IntegerInvariant,
    Arithmetic,
    SystemLimit,
    ZeroDivisor,
}
fn result<T>(value: Result<T, RuntimeError>) -> T {
    value.unwrap_or_else(|error| match error {
        RuntimeError::ZeroDivisor => fail("division by zero"),
        RuntimeError::IntegerInvariant => fail("integer overflow (enable Auto-promote integers)"),
        RuntimeError::Arithmetic => fail("invalid floating point operation"),
        RuntimeError::SystemLimit => fail("integer exceeds the browser size limit"),
    })
}
include!(env!("INTEGER_SOURCE"));
#[cfg(feature = "promoted")]
include!(env!("FLOAT_BIG_SOURCE"));
#[cfg(feature = "promoted")]
fn checked_float(f: f64) -> Result<f64, RuntimeError> {
    f.is_finite().then_some(f).ok_or(RuntimeError::Arithmetic)
}

#[cfg(feature = "promoted")]
pub(super) fn bytes(i: &IBig) -> usize {
    let size = i.unsigned_abs().bit_len().div_ceil(8);
    // Bound the next operation even for repeated squaring.
    if size > 8192 {
        result(Err(RuntimeError::SystemLimit))
    } else {
        size
    }
}

#[cfg(feature = "promoted")]
pub(super) fn float(i: &Rc<IBig>) -> f64 {
    result(integer_float(&Integer::Big(i.clone())))
}

#[cfg(feature = "promoted")]
pub(super) fn compare_float(i: &IBig, f: f64, strict: bool) -> Ordering {
    if strict {
        return Ordering::Less;
    }
    // Big values lie outside i64. Above 2^63 every finite f64 is
    // integral, so reconstruct its exact value instead of rounding i.
    if f.abs() < -(i64::MIN as f64) {
        return i.cmp(&IBig::from(0));
    }
    let bits = f.to_bits();
    let mantissa = (bits & ((1 << 52) - 1)) | (1 << 52);
    let shift = ((bits >> 52) & 2047) as usize - 1023 - 52;
    let magnitude = IBig::from(mantissa) << shift;
    let signed = if f < 0.0 { -magnitude } else { magnitude };
    i.cmp(&signed)
}

fn input(t: &Term) -> Integer {
    #[cfg(feature = "promoted")]
    return match t {
        Int(i) => Integer::Small(*i),
        Big(i) => Integer::Big(i.clone()),
        _ => fail("expected an integer"),
    };
    #[cfg(not(feature = "promoted"))]
    t.integer()
}
fn output(i: Integer) -> Term {
    #[cfg(feature = "promoted")]
    return match i {
        Integer::Small(i) => Int(i),
        Integer::Big(i) => Big(i),
    };
    #[cfg(not(feature = "promoted"))]
    Int(i)
}

pub(super) fn parse(s: &str) -> Term {
    if let Ok(i) = s.parse::<i64>() {
        return Int(i);
    }
    let digits = s.strip_prefix(['+', '-']).unwrap_or(s);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        fail("expected a decimal integer")
    }
    #[cfg(feature = "promoted")]
    {
        if digits.trim_start_matches('0').len() > 19729 {
            result::<()>(Err(RuntimeError::SystemLimit));
        }
        output(result(Integer::from_decimal(s)))
    }
    #[cfg(not(feature = "promoted"))]
    result(Err(RuntimeError::IntegerInvariant))
}

pub(super) fn format(t: &Term) -> String {
    input(t).to_string()
}
pub(super) fn unary(op: Op, t: &Term) -> Term {
    let op = match op {
        Op::Neg => Unary::Negate,
        Op::Abs => Unary::Abs,
        _ => unreachable!(),
    };
    output(result(integer_unary(op, input(t))))
}
pub(super) fn binary(op: Op, x: &Term, y: &Term) -> Term {
    let op = match op {
        Op::Add => BinaryOp::Add,
        Op::Sub => BinaryOp::Subtract,
        Op::Mul => BinaryOp::Multiply,
        Op::Div => BinaryOp::Divide,
        Op::Rem => BinaryOp::Remainder,
        _ => unreachable!(),
    };
    output(result(integer_binary(op, input(x), input(y))))
}
