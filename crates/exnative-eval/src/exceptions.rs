//! What `rescue` sees of an error: which errors a clause naming an
//! exception rescues, and the exception Elixir normalizes a raised reason
//! to, with the fields it fills from the top of the stacktrace. What the
//! evaluator cannot build exactly as Elixir does stops it, never a guess.

use crate::value::{Value, get};
use crate::{Evaluated, Origin, unsupported};

/// The map of an exception: a struct with an `__exception__` key.
fn exception_name(reason: &Value) -> Option<&Value> {
    let Value::Map(entries) = reason else {
        return None;
    };
    get(entries, &Value::atom("__exception__"))?;
    get(entries, &Value::atom("__struct__"))
}

fn is_atom(value: &Value, name: &str) -> bool {
    matches!(value, Value::Atom(atom) if atom == name)
}

/// A tuple of `size` elements whose first is the atom `tag`.
fn tagged<'v>(value: &'v Value, tag: &str, size: usize) -> Option<&'v [Value]> {
    match value {
        Value::Tuple(items) if items.len() == size && is_atom(&items[0], tag) => Some(&items[1..]),
        _ => None,
    }
}

/// Whether an error raised with `reason` is rescued by a clause naming
/// the exception `alias`: an exception of that struct, or one of the
/// reasons Erlang raises that Elixir rescues as it. `ErlangError` rescues
/// every reason that is not an exception.
pub fn rescues(alias: &str, reason: &Value) -> bool {
    if let Some(name) = exception_name(reason) {
        return is_atom(name, alias);
    }
    let atom = |name| is_atom(reason, name);
    let tag = |name, size| tagged(reason, name, size).is_some();
    match alias.strip_prefix("Elixir.").unwrap_or(alias) {
        "ErlangError" => true,
        "UndefinedFunctionError" => atom("undef"),
        "FunctionClauseError" => atom("function_clause"),
        "SystemLimitError" => atom("system_limit"),
        "ArithmeticError" => atom("badarith"),
        "CondClauseError" => atom("cond_clause"),
        "ArgumentError" => atom("badarg") || tag("badarg", 2),
        "BadArityError" => tag("badarity", 2),
        "BadFunctionError" => tag("badfun", 2),
        "MatchError" => tag("badmatch", 2),
        "CaseClauseError" => tag("case_clause", 2),
        "WithClauseError" => tag("else_clause", 2),
        "TryClauseError" => tag("try_clause", 2),
        "BadMapError" => tag("badmap", 2),
        "BadBooleanError" => tag("badbool", 3),
        "KeyError" => tag("badkey", 2) || tag("badkey", 3),
        _ => false,
    }
}

/// An exception of the Elixir module `name` with `fields`.
fn exception(name: &str, fields: Vec<(&str, Value)>) -> Value {
    let mut entries = vec![
        (
            Value::atom("__struct__"),
            Value::atom(&format!("Elixir.{name}")),
        ),
        (Value::atom("__exception__"), Value::boolean(true)),
    ];
    entries.extend(
        fields
            .into_iter()
            .map(|(key, value)| (Value::atom(key), value)),
    );
    Value::map(entries)
}

/// The exception `rescue` binds for an error raised with `reason` from
/// `origin`, as `Exception.normalize/3` gives it.
pub fn normalize(reason: &Value, origin: Option<&Origin>) -> Evaluated<Value> {
    if let Value::Map(entries) = reason
        && get(entries, &Value::atom("__exception__")).is_some_and(|flag| is_atom(flag, "true"))
    {
        return Ok(reason.clone());
    }
    let message = |text: &str| vec![("message", Value::Binary(text.as_bytes().to_vec()))];
    let term = |value: &Value| vec![("term", value.clone())];
    let nil = Value::nil;
    if let Value::Atom(atom) = reason {
        let caller = match origin {
            Some(Origin::Function {
                module,
                function,
                arity,
            }) => Some((
                Value::atom(module),
                Value::atom(function),
                Value::Int(*arity as i64),
            )),
            _ => None,
        };
        return Ok(match (atom.as_str(), caller) {
            ("badarith", _) => exception(
                "ArithmeticError",
                message("bad argument in arithmetic expression"),
            ),
            ("system_limit", _) => exception(
                "SystemLimitError",
                message("a system limit has been reached"),
            ),
            ("cond_clause", _) => exception("CondClauseError", vec![]),
            ("badarg", _) => exception("ArgumentError", message(&argument_message(origin)?)),
            ("function_clause", Some((module, function, arity))) => exception(
                "FunctionClauseError",
                vec![
                    ("module", module),
                    ("function", function),
                    ("arity", arity),
                    ("kind", nil()),
                    ("args", nil()),
                    ("clauses", nil()),
                ],
            ),
            ("undef", Some((module, function, arity))) => exception(
                "UndefinedFunctionError",
                vec![
                    ("module", module),
                    ("function", function),
                    ("arity", arity),
                    ("message", nil()),
                    ("reason", nil()),
                ],
            ),
            ("function_clause" | "undef", None) => {
                return unsupported(format!(
                    "the exception of {atom} raised outside a module's named function, whose name Elixir's compiler makes up"
                ));
            }
            _ => erlang_error(reason),
        });
    }
    let single = |tag| tagged(reason, tag, 2).map(|rest| &rest[0]);
    Ok(if let Some(value) = single("badmatch") {
        exception("MatchError", term(value))
    } else if let Some(value) = single("case_clause") {
        exception("CaseClauseError", term(value))
    } else if let Some(value) = single("try_clause") {
        exception("TryClauseError", term(value))
    } else if let Some(value) = single("badmap") {
        exception("BadMapError", term(value))
    } else if let Some(value) = single("badfun") {
        exception("BadFunctionError", term(value))
    } else if let Some([operator, value]) = tagged(reason, "badbool", 3) {
        exception(
            "BadBooleanError",
            vec![("operator", operator.clone()), ("term", value.clone())],
        )
    } else if let Some(Value::Tuple(called)) = single("badarity")
        && let [function, args] = called.as_slice()
    {
        exception(
            "BadArityError",
            vec![("function", function.clone()), ("args", args.clone())],
        )
    } else if let Some(key) = single("badkey") {
        // Only a map lookup or update that raises tells the map, by its
        // arguments.
        let map = match origin {
            Some(Origin::Bif {
                module,
                function,
                args,
            }) => match (module.as_str(), function.as_str(), args.as_slice()) {
                ("erlang", "map_get", [_, map])
                | ("maps", "get", [_, map])
                | ("maps", "update", [_, _, map]) => map.clone(),
                _ => nil(),
            },
            _ => nil(),
        };
        exception(
            "KeyError",
            vec![("key", key.clone()), ("term", map), ("message", nil())],
        )
    } else if let Some([key, map @ Value::Map(_)]) = tagged(reason, "badkey", 3) {
        exception(
            "KeyError",
            vec![
                ("key", key.clone()),
                ("term", map.clone()),
                ("message", nil()),
            ],
        )
    } else if single("badarg").is_some()
        || single("else_clause").is_some()
        || tagged(reason, "badkey", 3).is_some()
    {
        return unsupported("an exception whose message inspects a term, which needs Inspect");
    } else {
        erlang_error(reason)
    })
}

fn erlang_error(reason: &Value) -> Value {
    exception(
        "ErlangError",
        vec![("original", reason.clone()), ("reason", Value::nil())],
    )
}

/// The message of the `ArgumentError` for `badarg` raised by `origin`:
/// which of its arguments are wrong and how, as Erlang's error info
/// describes them, or Elixir's plain message for a function that gives
/// none.
fn argument_message(origin: Option<&Origin>) -> Evaluated<String> {
    let Some(Origin::Bif {
        module,
        function,
        args,
    }) = origin
    else {
        return unsupported("the message of a badarg raised outside :erlang");
    };
    if module != "erlang" {
        return unsupported(format!("the message of a badarg of :{module}"));
    }
    let Some(wrong) = wrong_arguments(function, args) else {
        return unsupported(format!(
            "the message of the badarg of :erlang.{function}/{}, which the evaluator does not describe yet",
            args.len()
        ));
    };
    if wrong.is_empty() {
        return Ok("argument error".to_owned());
    }
    let mut text = "errors were found at the given arguments:\n\n".to_owned();
    for (position, why) in wrong {
        let ordinal = match position {
            1 => "1st",
            2 => "2nd",
            3 => "3rd",
            _ => return unsupported("an argument error past the third argument"),
        };
        text.push_str(&format!("  * {ordinal} argument: {why}\n"));
    }
    Ok(text)
}

/// Which arguments of a failed call of `:erlang.function` are wrong, and
/// how; empty for a function whose errors carry no such description, and
/// `None` for one the evaluator does not describe.
fn wrong_arguments(function: &str, args: &[Value]) -> Option<Vec<(usize, &'static str)>> {
    let not = |position, why, holds: bool| (!holds).then_some((position, why));
    let tuple = |value: &Value| matches!(value, Value::Tuple(_));
    let number = |value: &Value| matches!(value, Value::Int(_) | Value::Big(_) | Value::Float(_));
    let proper = |value: &Value| matches!(value, Value::List { tail: None, .. });
    let first = |why, holds| not(1, why, holds).into_iter().collect();
    Some(match (function, args) {
        ("element", [index, Value::Tuple(items)])
        | ("setelement", [index, Value::Tuple(items), _]) => match index {
            Value::Int(index) if *index >= 1 && (*index as usize) <= items.len() => Vec::new(),
            Value::Int(_) => vec![(1, "out of range")],
            // Erlang's description of an integer past 64 bits here is
            // not one the evaluator has seen.
            Value::Big(_) => return None,
            _ => vec![(1, "not an integer")],
        },
        ("element", [Value::Big(_), _]) | ("setelement", [Value::Big(_), _, _]) => return None,
        ("element", [index, _]) | ("setelement", [index, _, _]) => {
            let mut wrong = Vec::new();
            wrong.extend(not(1, "not an integer", matches!(index, Value::Int(_))));
            wrong.push((2, "not a tuple"));
            wrong
        }
        ("append_element", [value, _]) | ("tuple_to_list" | "tuple_size", [value]) => {
            first("not a tuple", tuple(value))
        }
        ("list_to_tuple" | "length", [value]) => first("not a list", proper(value)),
        ("hd" | "tl", [_]) => vec![(1, "not a nonempty list")],
        ("atom_to_binary", [value]) => first("not an atom", matches!(value, Value::Atom(_))),
        ("integer_to_binary", [value]) => first("not an integer", matches!(value, Value::Int(_))),
        ("byte_size" | "bit_size", [value]) => first(
            "not a bitstring",
            matches!(value, Value::Binary(_) | Value::Bits(_)),
        ),
        ("abs" | "float" | "trunc" | "round" | "floor" | "ceil", [value]) => {
            first("not a number", number(value))
        }
        ("is_function", [_, Value::Int(_)]) => vec![(2, "out of range")],
        ("is_function", [_, Value::Big(_)]) => return None,
        ("is_function", [_, _]) => vec![(2, "not an integer")],
        ("++" | "--" | "not" | "and" | "or" | "xor" | "error", _) => Vec::new(),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Stop;

    #[test]
    fn a_key_error_whose_message_inspects_a_term_is_declined() {
        let key = |term: Value| Value::tuple(vec![Value::atom("badkey"), Value::atom("k"), term]);
        let Ok(Value::Map(entries)) = normalize(&key(Value::Map(Vec::new())), None) else {
            panic!("a KeyError of a map is not built");
        };
        assert!(get(&entries, &Value::atom("term")).is_some());
        assert!(matches!(
            normalize(&key(Value::atom("not_a_map")), None),
            Err(Stop::Unsupported(_))
        ));
    }
}
