//! The functions of `Kernel` that expanded code calls by name, outside
//! guards, where Elixir rewrites them to `:erlang` only as it compiles:
//! each runs as `Kernel` defines it, over `:erlang`'s.

use crate::bigint::Big;
use crate::value::Value;
use crate::{Evaluated, erlang, unsupported};

/// The most bits a power may take, past which the evaluator stops rather
/// than build a huge integer.
const MAX_POWER_BITS: u64 = 1 << 20;

/// `base` to the power `exponent`, by squaring.
fn power(base: &Big, mut exponent: u64) -> Evaluated<Value> {
    match base.to_i64() {
        Some(0) => return Ok(Value::Int(i64::from(exponent == 0))),
        Some(1) => return Ok(Value::Int(1)),
        Some(-1) => return Ok(Value::Int(if exponent % 2 == 0 { 1 } else { -1 })),
        _ => {}
    }
    let (_, magnitude) = base.to_le_bytes();
    if (magnitude.len() as u64 * 8).saturating_mul(exponent) > MAX_POWER_BITS {
        return unsupported("a power of more than 2^20 bits");
    }
    let mut result = Big::from_i64(1);
    let mut square = base.clone();
    while exponent > 0 {
        if exponent & 1 == 1 {
            result = result.mul(&square);
        }
        exponent >>= 1;
        if exponent > 0 {
            square = square.mul(&square);
        }
    }
    Ok(Value::integer(result))
}

/// `Kernel.function(args)`.
pub fn call(function: &str, args: Vec<Value>) -> Evaluated<Value> {
    match (function, args.as_slice()) {
        // `:erlang.element(index + 1, tuple)`.
        ("elem", [tuple, index]) => {
            let position = erlang::call("+", vec![index.clone(), Value::Int(1)])?;
            erlang::call("element", vec![position, tuple.clone()])
        }
        // `:erlang.setelement(index + 1, tuple, value)`.
        ("put_elem", [tuple, index, value]) => {
            let position = erlang::call("+", vec![index.clone(), Value::Int(1)])?;
            erlang::call("setelement", vec![position, tuple.clone(), value.clone()])
        }
        // An integer to a power that is not negative, exactly; any other
        // numbers go to `:math.pow/2`, the C library's, which the evaluator
        // does not run.
        ("**", [base, exponent]) => match (base.as_big(), exponent) {
            (Some(base), Value::Int(exponent)) if *exponent >= 0 => power(&base, *exponent as u64),
            _ => unsupported("Kernel.**/2 of anything but an integer and an exponent not negative"),
        },
        _ => unsupported(format!(
            "Kernel.{function}/{}, which the evaluator does not run yet",
            args.len()
        )),
    }
}
