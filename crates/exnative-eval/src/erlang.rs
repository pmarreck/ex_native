//! The functions of `:erlang` the evaluator runs natively: those
//! `Kernel`'s inlined functions and operators call, with Erlang's errors
//! for arguments they do not take (`badarith` for arithmetic, `badarg`
//! for the rest).

use std::cmp::Ordering;

use crate::order::{compare, equal, exactly_equal};
use crate::value::{Value, cons, get};
use crate::{Class, Evaluated, Origin, Stop, error, unsupported};

fn badarg<T>() -> Evaluated<T> {
    error(Value::atom("badarg"))
}

fn badarith<T>() -> Evaluated<T> {
    error(Value::atom("badarith"))
}

/// An integer result, which the evaluator keeps within 64 bits for now.
fn int(result: Option<i64>) -> Evaluated<Value> {
    match result {
        Some(value) => Ok(Value::Int(value)),
        None => unsupported("an integer beyond 64 bits"),
    }
}

/// A float result: Erlang raises for one that is not finite.
fn float(result: f64) -> Evaluated<Value> {
    if result.is_finite() {
        Ok(Value::Float(result))
    } else {
        badarith()
    }
}

fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Int(value) => Some(*value as f64),
        Value::Float(value) => Some(*value),
        _ => None,
    }
}

/// `:erlang.function(args)`. An error it raises comes from it, with its
/// arguments.
pub fn call(function: &str, args: Vec<Value>) -> Evaluated<Value> {
    bif(function, &args).map_err(|stop| match stop {
        Stop::Raised {
            class: Class::Error,
            reason,
            origin: None,
        } => Stop::Raised {
            class: Class::Error,
            reason,
            origin: Some(Origin::Bif {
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
        ("+", [a, b]) => arithmetic(a, b, i64::checked_add, |x, y| x + y),
        ("-", [a, b]) => arithmetic(a, b, i64::checked_sub, |x, y| x - y),
        ("*", [a, b]) => arithmetic(a, b, i64::checked_mul, |x, y| x * y),
        // Dividing by zero gives no finite float, which `float` raises for.
        ("/", [a, b]) => match (number(a), number(b)) {
            (Some(x), Some(y)) => float(x / y),
            _ => badarith(),
        },
        ("-", [a]) => match a {
            Value::Int(value) => int(value.checked_neg()),
            Value::Float(value) => Ok(Value::Float(-value)),
            _ => badarith(),
        },
        ("+", [a]) => match a {
            Value::Int(_) | Value::Float(_) => Ok(a.clone()),
            _ => badarith(),
        },
        ("div", [Value::Int(_), Value::Int(0)]) | ("rem", [Value::Int(_), Value::Int(0)]) => {
            badarith()
        }
        ("div", [Value::Int(a), Value::Int(b)]) => int(a.checked_div(*b)),
        ("rem", [Value::Int(a), Value::Int(b)]) => int(a.checked_rem(*b)),
        ("div" | "rem", [_, _]) => badarith(),
        ("abs", [Value::Int(value)]) => int(value.checked_abs()),
        ("abs", [Value::Float(value)]) => Ok(Value::Float(value.abs())),
        ("float", [Value::Int(value)]) => Ok(Value::Float(*value as f64)),
        ("float", [Value::Float(value)]) => Ok(Value::Float(*value)),
        ("trunc", [Value::Float(value)]) => whole(value.trunc()),
        ("round", [Value::Float(value)]) => whole(value.round()),
        ("floor", [Value::Float(value)]) => whole(value.floor()),
        ("ceil", [Value::Float(value)]) => whole(value.ceil()),
        ("trunc" | "round" | "floor" | "ceil", [Value::Int(value)]) => Ok(Value::Int(*value)),
        ("abs" | "float" | "trunc" | "round" | "floor" | "ceil", [_]) => badarg(),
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
        ("bit_size", [Value::Binary(bytes)]) => Ok(Value::Int(bytes.len() as i64 * 8)),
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
        ("atom_to_binary", [Value::Atom(name)]) => Ok(Value::Binary(name.as_bytes().to_vec())),
        ("integer_to_binary", [Value::Int(value)]) => {
            Ok(Value::Binary(value.to_string().into_bytes()))
        }
        (
            "hd" | "tl" | "element" | "setelement" | "append_element" | "tuple_to_list"
            | "tuple_size" | "byte_size" | "bit_size" | "atom_to_binary" | "integer_to_binary",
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

/// `+`, `-` and `*`: integers stay integers, and a float makes a float.
fn arithmetic(
    a: &Value,
    b: &Value,
    integers: fn(i64, i64) -> Option<i64>,
    floats: fn(f64, f64) -> f64,
) -> Evaluated<Value> {
    match (a, b) {
        (Value::Int(x), Value::Int(y)) => int(integers(*x, *y)),
        _ => match (number(a), number(b)) {
            (Some(x), Some(y)) => float(floats(x, y)),
            _ => badarith(),
        },
    }
}

/// A float rounded to a whole number, as an integer.
fn whole(value: f64) -> Evaluated<Value> {
    if value.abs() < 9.223_372_036_854_775e18 {
        Ok(Value::Int(value as i64))
    } else {
        unsupported("an integer beyond 64 bits")
    }
}

/// The items of a proper list.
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
        "is_integer" => matches!(value, Value::Int(_)),
        "is_float" => matches!(value, Value::Float(_)),
        "is_number" => matches!(value, Value::Int(_) | Value::Float(_)),
        "is_binary" | "is_bitstring" => matches!(value, Value::Binary(_)),
        "is_list" => matches!(value, Value::List { .. }),
        "is_tuple" => matches!(value, Value::Tuple(_)),
        "is_map" => matches!(value, Value::Map(_)),
        "is_function" => matches!(value, Value::Fun(_)),
        "is_pid" | "is_port" | "is_reference" => false,
        _ => {
            return unsupported(format!(
                ":erlang.{test}/1, which the evaluator does not run yet"
            ));
        }
    };
    Ok(Value::boolean(holds))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raised(result: Evaluated<Value>) -> String {
        match result {
            Err(Stop::Raised {
                reason: Value::Atom(reason),
                ..
            }) => reason,
            other => panic!("not an atom raised: {other:?}"),
        }
    }

    #[test]
    fn arithmetic_keeps_integers_and_raises_as_erlang_does() {
        let ok = |result: Evaluated<Value>| result.expect("evaluates");
        assert!(matches!(
            ok(call("+", vec![Value::Int(2), Value::Int(3)])),
            Value::Int(5)
        ));
        assert!(
            matches!(ok(call("/", vec![Value::Int(7), Value::Int(2)])), Value::Float(x) if x == 3.5)
        );
        assert!(matches!(
            ok(call("rem", vec![Value::Int(-7), Value::Int(2)])),
            Value::Int(-1)
        ));
        assert!(matches!(
            ok(call("div", vec![Value::Int(-7), Value::Int(2)])),
            Value::Int(-3)
        ));
        assert_eq!(
            raised(call("/", vec![Value::Int(1), Value::Int(0)])),
            "badarith"
        );
        assert_eq!(
            raised(call("+", vec![Value::atom("a"), Value::Int(1)])),
            "badarith"
        );
        assert_eq!(
            raised(call(
                "element",
                vec![Value::Int(2), Value::tuple(vec![Value::Int(1)])]
            )),
            "badarg"
        );
        assert!(matches!(
            call("*", vec![Value::Int(i64::MAX), Value::Int(2)]),
            Err(Stop::Unsupported(_))
        ));
    }

    #[test]
    fn lists_append_and_subtract_exactly() {
        let list = |items: Vec<i64>| Value::list(items.into_iter().map(Value::Int).collect());
        let appended = call("++", vec![list(vec![1]), Value::Int(2)]).expect("evaluates");
        assert!(matches!(appended, Value::List { ref items, tail: Some(_) } if items.len() == 1));
        let less = call("--", vec![list(vec![1, 2, 1]), list(vec![1])]).expect("evaluates");
        assert!(crate::order::exactly_equal(&less, &list(vec![2, 1])));
        assert_eq!(raised(call("length", vec![appended])), "badarg");
    }
}
