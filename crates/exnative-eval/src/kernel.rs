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
        ("inspect", [value]) | ("inspect", [value, _]) => {
            Ok(Value::Binary(inspect_value(value)?.into_bytes()))
        }
        _ => unsupported(format!(
            "Kernel.{function}/{}, which the evaluator does not run yet",
            args.len()
        )),
    }
}

pub(crate) fn inspect_atom_literal(name: &str) -> String {
    match name {
        "nil" | "true" | "false" => name.to_owned(),
        other => {
            if let Some(rest) = other.strip_prefix("Elixir.")
                && rest.starts_with(|c: char| c.is_ascii_uppercase())
            {
                rest.to_owned()
            } else if other
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '@' || c == '?' || c == '!')
                && other.starts_with(|c: char| c.is_ascii_lowercase() || c == '_')
            {
                format!(":{other}")
            } else {
                format!(":\"{other}\"")
            }
        }
    }
}

fn inspect_value(value: &Value) -> Evaluated<String> {
    let inspect_items = |items: &[Value]| {
        items
            .iter()
            .map(inspect_value)
            .collect::<Evaluated<Vec<_>>>()
    };
    Ok(match value {
        Value::Atom(name) => inspect_atom_literal(name),
        Value::Int(n) => n.to_string(),
        Value::Big(n) => n.to_decimal(),
        Value::Float(f) => format!("{f:?}"),
        Value::Binary(bytes) => {
            if let Ok(text) = std::str::from_utf8(bytes) {
                let mut out = String::with_capacity(text.len() + 2);
                out.push('"');
                for ch in text.chars() {
                    match ch {
                        '"' => out.push_str("\\\""),
                        '\\' => out.push_str("\\\\"),
                        '\n' => out.push_str("\\n"),
                        '\r' => out.push_str("\\r"),
                        '\t' => out.push_str("\\t"),
                        c => out.push(c),
                    }
                }
                out.push('"');
                out
            } else {
                let nums: Vec<String> = bytes.iter().map(u8::to_string).collect();
                format!("<<{}>>", nums.join(", "))
            }
        }
        Value::Tuple(items) => {
            let parts = inspect_items(items)?;
            format!("{{{}}}", parts.join(", "))
        }
        Value::List { items, tail: None } => {
            let parts = inspect_items(items)?;
            format!("[{}]", parts.join(", "))
        }
        Value::List {
            items,
            tail: Some(tail),
        } => {
            let parts = inspect_items(items)?;
            format!("[{} | {}]", parts.join(", "), inspect_value(tail)?)
        }
        Value::Map(entries) => {
            let parts = entries
                .iter()
                .map(|(k, v)| Ok(format!("{} => {}", inspect_value(k)?, inspect_value(v)?)))
                .collect::<Evaluated<Vec<_>>>()?;
            format!("%{{{}}}", parts.join(", "))
        }
        Value::Bits(_) => "<<bits>>".to_owned(),
        Value::PatternRef(_) => return unsupported("inspecting a compile-time reference"),
        Value::Fun(_) => "#Function<compile_time>".to_owned(),
    })
}
