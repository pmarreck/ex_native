//! The functions of `:erlang` the evaluator runs natively: those
//! `Kernel`'s inlined functions and operators call, with Erlang's errors
//! for arguments they do not take (`badarith` for arithmetic, `badarg`
//! for the rest).

use std::cmp::Ordering;

use crate::bigint::Big;
use crate::order::{compare, equal, exactly_equal};
use crate::value::{Value, cons, get};
use crate::{Class, Evaluated, Origin, Stop, error, unsupported};

fn badarg<T>() -> Evaluated<T> {
    error(Value::atom("badarg"))
}

/// `binary_to_atom(bytes, encoding)`: the atom whose name the bytes are,
/// as UTF-8 or Latin-1, of at most 255 characters.
fn binary_to_atom(bytes: &[u8], encoding: &str) -> Evaluated<Value> {
    let name: String = match encoding {
        "utf8" | "unicode" => match std::str::from_utf8(bytes) {
            Ok(name) => name.to_owned(),
            Err(_) => return badarg(),
        },
        "latin1" => bytes.iter().map(|&byte| char::from(byte)).collect(),
        _ => return badarg(),
    };
    if name.chars().count() > 255 {
        return error(Value::atom("system_limit"));
    }
    Ok(Value::atom(&name))
}

fn binary_to_integer(bytes: &[u8], base: u32) -> Evaluated<Value> {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return badarg();
    };
    let (negative, digits) = if let Some(rest) = text.strip_prefix('-') {
        (true, rest)
    } else if let Some(rest) = text.strip_prefix('+') {
        (false, rest)
    } else {
        (false, text)
    };
    if digits.is_empty() {
        return badarg();
    }
    let radix = Big::from_i64(i64::from(base));
    let mut acc = Big::from_i64(0);
    for ch in digits.chars() {
        let Some(d) = ch.to_digit(base) else {
            return badarg();
        };
        acc = acc.mul(&radix).add(&Big::from_i64(i64::from(d)));
    }
    if negative {
        acc = acc.neg();
    }
    Ok(Value::integer(acc))
}

fn badarith<T>() -> Evaluated<T> {
    error(Value::atom("badarith"))
}

/// A float result: Erlang raises for one that is not finite.
fn float(result: f64) -> Evaluated<Value> {
    if result.is_finite() {
        Ok(Value::Float(result))
    } else {
        badarith()
    }
}

/// A number as a float: `None` for what is not a number, or an integer
/// past the largest float, which arithmetic on floats cannot take.
fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Int(value) => Some(*value as f64),
        Value::Big(value) => value.to_f64(),
        Value::Float(value) => Some(*value),
        _ => None,
    }
}

/// The binary copying BIF used by String.duplicate/2. Validate both
/// arguments even when zero copies or an empty input give an empty result.
pub(crate) fn copy(args: Vec<Value>) -> Evaluated<Value> {
    // Bound the allocation before materializing a repeated byte sequence.
    let result = match args.as_slice() {
        [Value::Binary(bytes), Value::Int(count)] if *count >= 0 => {
            let Some(size) = bytes.len().checked_mul(*count as usize) else {
                return unsupported("binary copy size exceeds the address space");
            };
            if size > 1 << 24 {
                return unsupported("a compile-time binary copy larger than 16 MiB");
            }
            Ok(Value::Binary(bytes.repeat(*count as usize)))
        }
        [_, Value::Big(_)] => unsupported("binary copy count outside the machine integer range"),
        [_, _] => badarg(),
        _ => return unsupported("binary.copy of another arity"),
    };
    with_origin("binary", "copy", args, result)
}

/// `:erlang.function(args)`. An error it raises comes from it, with its
/// arguments.
pub fn call(function: &str, args: Vec<Value>) -> Evaluated<Value> {
    let result = bif(function, &args);
    with_origin("erlang", function, args, result)
}

fn with_origin(
    module: &str,
    function: &str,
    args: Vec<Value>,
    result: Evaluated<Value>,
) -> Evaluated<Value> {
    result.map_err(|stop| match stop {
        Stop::Raised {
            class: Class::Error,
            reason,
            origin: None,
        } => Stop::Raised {
            class: Class::Error,
            reason,
            origin: Some(Origin::Bif {
                module: module.to_owned(),
                function: function.to_owned(),
                args,
            }),
        },
        other => other,
    })
}

fn bif(function: &str, args: &[Value]) -> Evaluated<Value> {
    match (function, args) {
        ("throw", [reason]) => raise(Class::Throw, reason),
        ("exit", [reason]) => raise(Class::Exit, reason),
        // The arguments of error/2 go only to the stacktrace, which the
        // evaluator does not keep.
        ("error", [reason]) | ("error", [reason, _]) => raise(Class::Error, reason),
        // Kernel.raise/1 supplies stacktrace metadata. Only the reason
        // reaches catch or rescue. Leave unknown option forms unsupported.
        (
            "error",
            [
                reason,
                Value::Atom(marker),
                Value::List { items, tail: None },
            ],
        ) if marker == "none"
            && items.iter().all(|item| {
                matches!(item,
                Value::Tuple(pair) if matches!(pair.as_slice(),
                    [Value::Atom(key), Value::Map(_)] if key == "error_info"))
            }) =>
        {
            raise(Class::Error, reason)
        }
        ("+", [a, b]) => arithmetic(a, b, i64::checked_add, Big::add, |x, y| x + y),
        ("-", [a, b]) => arithmetic(a, b, i64::checked_sub, Big::sub, |x, y| x - y),
        ("*", [a, b]) => arithmetic(a, b, i64::checked_mul, Big::mul, |x, y| x * y),
        // Dividing by zero gives no finite float, which `float` raises for.
        ("/", [a, b]) => match (number(a), number(b)) {
            (Some(x), Some(y)) => float(x / y),
            _ => badarith(),
        },
        ("-", [Value::Float(value)]) => Ok(Value::Float(-value)),
        ("-", [a]) => match a.as_big() {
            Some(value) => Ok(Value::integer(value.neg())),
            None => badarith(),
        },
        ("+", [a]) => match a {
            Value::Int(_) | Value::Big(_) | Value::Float(_) => Ok(a.clone()),
            _ => badarith(),
        },
        // Truncated toward zero, the remainder taking the dividend's sign.
        ("div" | "rem", [a, b]) => match (a.as_big(), b.as_big()) {
            (Some(a), Some(b)) => match a.div_rem(&b) {
                Some((quotient, _)) if function == "div" => Ok(Value::integer(quotient)),
                Some((_, remainder)) => Ok(Value::integer(remainder)),
                None => badarith(),
            },
            _ => badarith(),
        },
        ("band" | "bor" | "bxor", [a, b]) => match (a.as_big(), b.as_big()) {
            (Some(a), Some(b)) => Ok(Value::integer(a.bitwise(
                &b,
                match function {
                    "band" => |x, y| x & y,
                    "bor" => |x, y| x | y,
                    "bxor" => |x, y| x ^ y,
                    _ => unreachable!(),
                },
            ))),
            _ => badarith(),
        },
        ("bnot", [a]) => match a.as_big() {
            Some(a) => Ok(Value::integer(a.neg().sub(&Big::from_i64(1)))),
            None => badarith(),
        },
        // Shifted arithmetically: a negative count shifts the other way, and
        // a right shift rounds toward negative infinity.
        ("bsl" | "bsr", [a, b]) => match (a.as_big(), b) {
            (Some(value), Value::Int(count)) => {
                let left = if function == "bsl" {
                    *count
                } else {
                    count.saturating_neg()
                };
                shift(&value, left)
            }
            _ => badarith(),
        },
        ("abs", [Value::Float(value)]) => Ok(Value::Float(value.abs())),
        ("float", [Value::Int(value)]) => Ok(Value::Float(*value as f64)),
        ("float", [Value::Big(value)]) => match value.to_f64() {
            Some(value) => Ok(Value::Float(value)),
            None => badarg(),
        },
        ("float", [Value::Float(value)]) => Ok(Value::Float(*value)),
        ("trunc", [Value::Float(value)]) => whole(value.trunc()),
        ("round", [Value::Float(value)]) => whole(value.round()),
        ("floor", [Value::Float(value)]) => whole(value.floor()),
        ("ceil", [Value::Float(value)]) => whole(value.ceil()),
        ("abs" | "trunc" | "round" | "floor" | "ceil", [value]) => match value.as_big() {
            Some(integer) if function == "abs" => Ok(Value::integer(integer.abs())),
            Some(_) => Ok(value.clone()),
            None => badarg(),
        },
        ("float", [_]) => badarg(),
        ("==", [a, b]) => Ok(Value::boolean(equal(a, b))),
        ("/=", [a, b]) => Ok(Value::boolean(!equal(a, b))),
        ("=:=", [a, b]) => Ok(Value::boolean(exactly_equal(a, b))),
        ("=/=", [a, b]) => Ok(Value::boolean(!exactly_equal(a, b))),
        ("<", [a, b]) => Ok(Value::boolean(compare(a, b) == Ordering::Less)),
        (">", [a, b]) => Ok(Value::boolean(compare(a, b) == Ordering::Greater)),
        ("=<", [a, b]) => Ok(Value::boolean(compare(a, b) != Ordering::Greater)),
        (">=", [a, b]) => Ok(Value::boolean(compare(a, b) != Ordering::Less)),
        ("max", [a, b]) => Ok(if compare(a, b) == Ordering::Less {
            b
        } else {
            a
        }
        .clone()),
        ("min", [a, b]) => Ok(if compare(a, b) == Ordering::Greater {
            b
        } else {
            a
        }
        .clone()),
        ("not", [a]) => match a.as_boolean() {
            Some(value) => Ok(Value::boolean(!value)),
            None => badarg(),
        },
        ("and" | "or" | "xor", [a, b]) => match (a.as_boolean(), b.as_boolean()) {
            (Some(x), Some(y)) => Ok(Value::boolean(match function {
                "and" => x && y,
                "or" => x || y,
                _ => x != y,
            })),
            _ => badarg(),
        },
        (test, [a]) if test.starts_with("is_") => type_test(test, a),
        ("is_function", [_, Value::Int(arity)]) if *arity < 0 => badarg(),
        ("is_function", [Value::Fun(fun), Value::Int(arity)]) => {
            Ok(Value::boolean(fun.arity() as i64 == *arity))
        }
        ("is_function", [_, Value::Int(_)]) => Ok(Value::boolean(false)),
        ("is_function", [_, _]) => badarg(),
        ("is_map_key", [key, Value::Map(entries)]) => {
            Ok(Value::boolean(get(entries, key).is_some()))
        }
        ("map_get", [key, Value::Map(entries)]) => match get(entries, key) {
            Some(value) => Ok(value.clone()),
            None => error(Value::tuple(vec![Value::atom("badkey"), key.clone()])),
        },
        ("is_map_key" | "map_get", [_, map]) => {
            error(Value::tuple(vec![Value::atom("badmap"), map.clone()]))
        }
        ("map_size", [Value::Map(entries)]) => Ok(Value::Int(entries.len() as i64)),
        ("map_size", [other]) => error(Value::tuple(vec![Value::atom("badmap"), other.clone()])),
        ("tuple_size", [Value::Tuple(items)]) => Ok(Value::Int(items.len() as i64)),
        ("byte_size", [Value::Binary(bytes)]) => Ok(Value::Int(bytes.len() as i64)),
        ("binary_part", [Value::Binary(bytes), Value::Int(start), Value::Int(length)]) => {
            let Some(end) = start.checked_add(*length) else {
                return badarg();
            };
            let (Ok(lo), Ok(hi)) = (
                usize::try_from((*start).min(end)),
                usize::try_from((*start).max(end)),
            ) else {
                return badarg();
            };
            match bytes.get(lo..hi) {
                Some(part) => Ok(Value::Binary(part.to_vec())),
                None => badarg(),
            }
        }
        ("binary_part", [_, _, _]) => badarg(),
        ("bit_size", [Value::Binary(bytes)]) => Ok(Value::Int(bytes.len() as i64 * 8)),
        ("byte_size", [Value::Bits(bits)]) => Ok(Value::Int(bits.len().div_ceil(8) as i64)),
        ("bit_size", [Value::Bits(bits)]) => Ok(Value::Int(bits.len() as i64)),
        ("element", [Value::Int(index), Value::Tuple(items)]) => match usize::try_from(*index) {
            Ok(index) if index >= 1 && index <= items.len() => Ok(items[index - 1].clone()),
            _ => badarg(),
        },
        ("setelement", [Value::Int(index), Value::Tuple(items), value]) => {
            match usize::try_from(*index) {
                Ok(index) if index >= 1 && index <= items.len() => {
                    let mut items = items.clone();
                    items[index - 1] = value.clone();
                    Ok(Value::Tuple(items))
                }
                _ => badarg(),
            }
        }
        ("append_element", [Value::Tuple(items), value]) => {
            let mut items = items.clone();
            items.push(value.clone());
            Ok(Value::Tuple(items))
        }
        ("tuple_to_list", [Value::Tuple(items)]) => Ok(Value::list(items.clone())),
        ("list_to_tuple", [list]) => match proper(list) {
            Some(items) => Ok(Value::Tuple(items.to_vec())),
            None => badarg(),
        },
        ("hd", [Value::List { items, .. }]) => match items.first() {
            Some(first) => Ok(first.clone()),
            None => badarg(),
        },
        ("tl", [Value::List { items, tail }]) if !items.is_empty() => {
            let rest = items[1..].to_vec();
            Ok(match tail {
                Some(tail) => cons(rest, tail.as_ref().clone()),
                None => Value::list(rest),
            })
        }
        ("length", [list]) => match proper(list) {
            Some(items) => Ok(Value::Int(items.len() as i64)),
            None => badarg(),
        },
        ("++", [left, right]) => match proper(left) {
            Some(items) => Ok(cons(items.to_vec(), right.clone())),
            None => badarg(),
        },
        ("--", [left, right]) => match (proper(left), proper(right)) {
            (Some(left), Some(right)) => {
                let mut kept = left.to_vec();
                for item in right {
                    if let Some(at) = kept.iter().position(|kept| exactly_equal(kept, item)) {
                        kept.remove(at);
                    }
                }
                Ok(Value::list(kept))
            }
            _ => badarg(),
        },
        ("atom_to_list", [Value::Atom(name)]) => Ok(Value::charlist(name)),
        ("atom_to_binary", [Value::Atom(name)]) => Ok(Value::Binary(name.as_bytes().to_vec())),
        ("atom_to_binary", [Value::Atom(name), Value::Atom(encoding)]) if encoding == "utf8" => {
            Ok(Value::Binary(name.as_bytes().to_vec()))
        }
        ("binary_to_atom" | "binary_to_existing_atom", [Value::Binary(bytes)]) => {
            binary_to_atom(bytes, "utf8")
        }
        (
            "binary_to_atom" | "binary_to_existing_atom",
            [Value::Binary(bytes), Value::Atom(encoding)],
        ) => binary_to_atom(bytes, encoding),
        ("system_info", [Value::Atom(key)]) if key == "otp_release" => Ok(Value::list(vec![
            Value::Int(i64::from(b'2')),
            Value::Int(i64::from(b'8')),
        ])),
        ("binary_to_list", [Value::Binary(bytes)]) => Ok(Value::list(
            bytes
                .iter()
                .map(|&byte| Value::Int(i64::from(byte)))
                .collect(),
        )),
        ("list_to_binary", [list @ Value::List { .. }]) | ("iolist_to_binary", [list]) => {
            let mut bytes = Vec::new();
            if iolist(list, &mut bytes) {
                Ok(Value::Binary(bytes))
            } else {
                badarg()
            }
        }
        ("integer_to_binary", [Value::Int(value)]) => {
            Ok(Value::Binary(value.to_string().into_bytes()))
        }
        ("integer_to_binary", [Value::Big(value)]) => {
            Ok(Value::Binary(value.to_decimal().into_bytes()))
        }
        ("float_to_binary", [Value::Float(value), opts]) if proper(opts).is_some() => {
            let opts = proper(opts).unwrap_or_default();
            if opts.len() == 1 && matches!(&opts[0], Value::Atom(a) if a == "short") {
                Ok(Value::Binary(format!("{value:?}").into_bytes()))
            } else if opts.is_empty() {
                Ok(Value::Binary(format!("{value:.20e}").into_bytes()))
            } else {
                unsupported(":erlang.float_to_binary/2 with those options")
            }
        }
        ("binary_to_integer", [Value::Binary(bytes)]) => binary_to_integer(bytes, 10),
        ("binary_to_integer", [Value::Binary(bytes), Value::Int(base)])
            if (2..=36).contains(base) =>
        {
            binary_to_integer(bytes, *base as u32)
        }
        (
            "hd" | "tl" | "element" | "setelement" | "append_element" | "tuple_to_list"
            | "tuple_size" | "byte_size" | "bit_size" | "atom_to_binary" | "integer_to_binary"
            | "binary_to_integer" | "binary_to_atom" | "binary_to_list" | "list_to_binary"
            | "iolist_to_binary" | "atom_to_list",
            _,
        ) => badarg(),
        _ => unsupported(format!(
            ":erlang.{function}/{}, which the evaluator does not run yet",
            args.len()
        )),
    }
}

fn raise(class: Class, reason: &Value) -> Evaluated<Value> {
    Err(Stop::Raised {
        class,
        reason: reason.clone(),
        origin: None,
    })
}

/// `+`, `-` and `*`: integers stay integers of any size, and a float
/// makes a float.
fn arithmetic(
    a: &Value,
    b: &Value,
    small: fn(i64, i64) -> Option<i64>,
    big: fn(&Big, &Big) -> Big,
    floats: fn(f64, f64) -> f64,
) -> Evaluated<Value> {
    if let (Value::Int(x), Value::Int(y)) = (a, b)
        && let Some(result) = small(*x, *y)
    {
        return Ok(Value::Int(result));
    }
    if let (Some(x), Some(y)) = (a.as_big(), b.as_big()) {
        return Ok(Value::integer(big(&x, &y)));
    }
    match (number(a), number(b)) {
        (Some(x), Some(y)) => float(floats(x, y)),
        _ => badarith(),
    }
}

/// A float with no fractional part, as an integer.
/// The most bits a shift left may add, past which the evaluator stops
/// rather than build a huge integer.
const MAX_SHIFT: i64 = 1 << 20;

/// `value` shifted `left` bits, right for a negative count: a right shift
/// rounds toward negative infinity, as an arithmetic one does.
fn shift(value: &Big, left: i64) -> Evaluated<Value> {
    if left > MAX_SHIFT {
        return unsupported("a shift left of more than 2^20 bits");
    }
    if left >= 0 {
        return Ok(Value::integer(value.mul(&Big::power_of_two(left as usize))));
    }
    let right = left.unsigned_abs();
    let (negative, magnitude) = value.to_le_bytes();
    if right > magnitude.len() as u64 * 8 {
        return Ok(Value::Int(if negative { -1 } else { 0 }));
    }
    let Some((quotient, remainder)) = value.div_rem(&Big::power_of_two(right as usize)) else {
        return badarith();
    };
    let exact = remainder.compare(&Big::from_i64(0)) == Ordering::Equal;
    Ok(Value::integer(if negative && !exact {
        quotient.sub(&Big::from_i64(1))
    } else {
        quotient
    }))
}

fn whole(value: f64) -> Evaluated<Value> {
    match Big::from_integral_f64(value) {
        Some(integer) => Ok(Value::integer(integer)),
        None => unsupported("a float that is not finite"),
    }
}

/// The items of a proper list.
/// Appends an iolist's bytes: a binary, or a list of bytes, binaries and
/// iolists whose tail may be a binary. False for anything else, with
/// `bytes` then left partly written.
fn iolist(value: &Value, bytes: &mut Vec<u8>) -> bool {
    match value {
        Value::Binary(binary) => {
            bytes.extend_from_slice(binary);
            true
        }
        Value::List { items, tail } => {
            let items = items.iter().all(|item| match item {
                Value::Int(byte) => u8::try_from(*byte).map(|byte| bytes.push(byte)).is_ok(),
                Value::Binary(_) | Value::List { .. } => iolist(item, bytes),
                _ => false,
            });
            items
                && match tail.as_deref() {
                    None => true,
                    Some(tail @ Value::Binary(_)) => iolist(tail, bytes),
                    Some(_) => false,
                }
        }
        _ => false,
    }
}

fn proper(value: &Value) -> Option<&[Value]> {
    match value {
        Value::List { items, tail: None } => Some(items),
        _ => None,
    }
}

fn type_test(test: &str, value: &Value) -> Evaluated<Value> {
    let holds = match test {
        "is_atom" => matches!(value, Value::Atom(_)),
        "is_boolean" => value.as_boolean().is_some(),
        "is_integer" => matches!(value, Value::Int(_) | Value::Big(_)),
        "is_float" => matches!(value, Value::Float(_)),
        "is_number" => matches!(value, Value::Int(_) | Value::Big(_) | Value::Float(_)),
        "is_binary" => matches!(value, Value::Binary(_)),
        "is_bitstring" => matches!(value, Value::Binary(_) | Value::Bits(_)),
        "is_list" => matches!(value, Value::List { .. }),
        "is_tuple" => matches!(value, Value::Tuple(_)),
        "is_map" => matches!(value, Value::Map(_)),
        "is_function" => matches!(value, Value::Fun(_)),
        "is_reference" => matches!(value, Value::PatternRef(_)),
        "is_pid" | "is_port" => false,
        _ => {
            return unsupported(format!(
                ":erlang.{test}/1, which the evaluator does not run yet"
            ));
        }
    };
    Ok(Value::boolean(holds))
}

#[cfg(test)]
mod tests;
