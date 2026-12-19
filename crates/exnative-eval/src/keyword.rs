//! The functions of Elixir's `Keyword` the evaluator runs natively, those
//! macros call as they build code: ExNative's own, written from their
//! documentation.
//!
//! A keyword list is a list of `{key, value}` pairs whose keys are atoms.
//! Each function takes a list and an atom key, as its guards require, and
//! raises `function_clause` for anything else; a list with an item that is
//! not such a pair, or an improper one, stops the evaluator rather than
//! guess what Elixir's code does with it.
//!
//! - `fetch/2`: `{:ok, value}` of the first pair of the key, else `:error`.
//! - `get/2,3`: the value of the first pair of the key, else the default,
//!   `nil` when not given.
//! - `put/3`: prepend the new pair after deleting all earlier pairs of the key.
//! - `delete/2`: the list without any pair of the key.
//! - `pop/2,3`: the value `get` gives, and the list `delete` gives.

use crate::value::Value;
use crate::{Evaluated, error, unsupported};

/// The pairs of a keyword list, each its key and its value.
fn pairs(keywords: &Value) -> Evaluated<Vec<(&str, &Value)>> {
    let items = match keywords {
        Value::List { items, tail: None } => items,
        Value::List { .. } => return unsupported("an improper keyword list"),
        _ => return error(Value::atom("function_clause")),
    };
    items
        .iter()
        .map(|item| match item {
            Value::Tuple(pair) if pair.len() == 2 => match &pair[0] {
                Value::Atom(key) => Ok((key.as_str(), &pair[1])),
                _ => unsupported("a keyword list with a key that is not an atom"),
            },
            _ => unsupported("a keyword list with an item that is not a pair"),
        })
        .collect()
}

/// The atom a key must be.
fn key(value: &Value) -> Evaluated<&str> {
    match value {
        Value::Atom(key) => Ok(key),
        _ => error(Value::atom("function_clause")),
    }
}

/// The value of the first pair of `wanted`.
fn first<'v>(pairs: &[(&str, &'v Value)], wanted: &str) -> Option<&'v Value> {
    pairs
        .iter()
        .find(|(key, _)| *key == wanted)
        .map(|(_, value)| *value)
}

/// The list without any pair of `wanted`.
fn without(pairs: &[(&str, &Value)], wanted: &str) -> Value {
    Value::list(
        pairs
            .iter()
            .filter(|(key, _)| *key != wanted)
            .map(|(key, value)| Value::tuple(vec![Value::atom(key), (*value).clone()]))
            .collect(),
    )
}

/// `Keyword.function(args)`.
pub(crate) fn call(function: &str, args: &[Value]) -> Evaluated<Value> {
    if let ("put", [keywords, name, value]) = (function, args) {
        let entries = pairs(keywords)?;
        let wanted = key(name)?;
        let mut updated = Vec::with_capacity(entries.len() + 1);
        updated.push(Value::tuple(vec![name.clone(), value.clone()]));
        updated.extend(
            entries
                .into_iter()
                .filter(|(k, _)| *k != wanted)
                .map(|(k, v)| Value::tuple(vec![Value::atom(k), v.clone()])),
        );
        return Ok(Value::list(updated));
    }
    let (keywords, wanted, default) = match args {
        [keywords, wanted] => (keywords, wanted, Value::nil()),
        [keywords, wanted, default] if matches!(function, "get" | "pop") => {
            (keywords, wanted, default.clone())
        }
        _ => {
            return unsupported(format!(
                "a call to Keyword.{function}/{}, which the evaluator does not run",
                args.len()
            ));
        }
    };
    let found = |pairs: &[(&str, &Value)], wanted: &str| {
        first(pairs, wanted)
            .cloned()
            .unwrap_or_else(|| default.clone())
    };
    match function {
        "fetch" | "get" | "delete" | "pop" => {
            let pairs = pairs(keywords)?;
            let wanted = key(wanted)?;
            Ok(match function {
                "fetch" => match first(&pairs, wanted) {
                    Some(value) => Value::tuple(vec![Value::atom("ok"), value.clone()]),
                    None => Value::atom("error"),
                },
                "get" => found(&pairs, wanted),
                "delete" => without(&pairs, wanted),
                _ => Value::tuple(vec![found(&pairs, wanted), without(&pairs, wanted)]),
            })
        }
        _ => unsupported(format!(
            "a call to Keyword.{function}/{}, which the evaluator does not run",
            args.len()
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kw(pairs: &[(&str, i64)]) -> Value {
        Value::list(
            pairs
                .iter()
                .map(|(key, value)| Value::tuple(vec![Value::atom(key), Value::Int(*value)]))
                .collect(),
        )
    }

    fn text(value: &Value) -> String {
        format!("{:?}", value.to_term())
    }

    #[test]
    fn the_first_pair_of_a_key_answers_and_every_pair_goes() {
        let list = kw(&[("a", 1), ("b", 2), ("a", 3)]);
        let fetched = call("fetch", &[list.clone(), Value::atom("a")]).unwrap();
        assert_eq!(
            text(&fetched),
            text(&Value::tuple(vec![Value::atom("ok"), Value::Int(1)]))
        );
        let missing = call("fetch", &[list.clone(), Value::atom("c")]).unwrap();
        assert_eq!(text(&missing), text(&Value::atom("error")));
        let deleted = call("delete", &[list.clone(), Value::atom("a")]).unwrap();
        assert_eq!(text(&deleted), text(&kw(&[("b", 2)])));
        let popped = call("pop", &[list.clone(), Value::atom("c"), Value::Int(9)]).unwrap();
        assert_eq!(
            text(&popped),
            text(&Value::tuple(vec![Value::Int(9), list.clone()]))
        );
        let got = call("get", &[list, Value::atom("b")]).unwrap();
        assert_eq!(text(&got), text(&Value::Int(2)));
    }

    #[test]
    fn put_preserves_other_keys_in_order_and_replaces_all_occurrences() {
        let list = kw(&[("b", 2), ("a", 1), ("c", 4), ("a", 3)]);
        let updated = call("put", &[list, Value::atom("a"), Value::Int(7)]).unwrap();
        assert_eq!(text(&updated), text(&kw(&[("a", 7), ("b", 2), ("c", 4)])));
        assert!(call("put", &[kw(&[]), Value::atom("a")]).is_err());
        assert!(matches!(
            call("put", &[kw(&[]), Value::Int(1), Value::nil()]),
            Err(crate::Stop::Raised { .. })
        ));
    }

    #[test]
    fn other_arguments_raise_or_stop() {
        let raised = |result: Evaluated<Value>| matches!(result, Err(crate::Stop::Raised { .. }));
        assert!(raised(call("fetch", &[Value::atom("x"), Value::atom("a")])));
        assert!(raised(call("fetch", &[kw(&[]), Value::Int(1)])));
        let odd = Value::list(vec![Value::Int(1)]);
        assert!(matches!(
            call("fetch", &[odd, Value::atom("a")]),
            Err(crate::Stop::Unsupported(_))
        ));
        assert!(call("fetch", &[kw(&[]), Value::atom("a"), Value::nil()]).is_err());
    }
}
