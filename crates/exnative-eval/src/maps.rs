//! The functions of `:maps` the evaluator runs natively. A term that is
//! not a map raises `{badmap, term}` and a missing key `{badkey, key}`,
//! as Erlang's do; other arguments of the wrong shape stop the evaluator.
//! What goes through a map in order (`to_list`, `keys`, `fold`, ...) does
//! so only where Erlang keeps its keys in term order (`in_term_order`).

use crate::eval::Frame;
use crate::value::{Value, get, in_term_order, put};
use crate::{Class, Evaluated, Origin, Stop, error, unsupported};

fn badmap<T>(term: &Value) -> Evaluated<T> {
    error(Value::tuple(vec![Value::atom("badmap"), term.clone()]))
}

fn badkey<T>(key: &Value) -> Evaluated<T> {
    error(Value::tuple(vec![Value::atom("badkey"), key.clone()]))
}

/// A map's entries, in the order Erlang goes through them (or deterministic
/// term order when enabled for independent compilation).
fn ordered(entries: &[(Value, Value)], allow_any: bool) -> Evaluated<&[(Value, Value)]> {
    if allow_any {
        return Ok(entries);
    }
    match in_term_order(entries) {
        Ok(()) => Ok(entries),
        Err(why) => unsupported(format!("going through {why}")),
    }
}

impl Frame<'_> {
    /// `:maps.function(args)`. An error it raises comes from it, with its
    /// arguments.
    pub(crate) fn maps(&self, function: &str, args: Vec<Value>) -> Evaluated<Value> {
        self.maps_call(function, &args).map_err(|stop| match stop {
            Stop::Raised {
                class: Class::Error,
                reason,
                origin: None,
            } => Stop::Raised {
                class: Class::Error,
                reason,
                origin: Some(Origin::Bif {
                    module: "maps".to_owned(),
                    function: function.to_owned(),
                    args,
                }),
            },
            other => other,
        })
    }

    fn maps_call(&self, function: &str, args: &[Value]) -> Evaluated<Value> {
        // The map each function takes, by its position.
        let at = match (function, args.len()) {
            ("new", 0) => return Ok(Value::Map(Vec::new())),
            ("from_list", 1) => return from_list(&args[0]),
            ("from_keys", 2) => return from_keys(&args[0], &args[1]),
            ("next", 1) => return next_iter(&args[0]),
            ("get" | "find" | "remove" | "take" | "is_key", 2) | ("map" | "filter", 2) => 1,
            ("get", 3) => 1,
            ("put" | "update" | "update_with" | "fold", 3) => 2,
            // update_with(key, fun, initial, map).
            ("update_with", 4) => 3,
            ("merge", 2) => 0,
            ("to_list" | "keys" | "values" | "size" | "iterator", 1) => 0,
            ("with" | "without", 2) => 1,
            _ => {
                return unsupported(format!(
                    ":maps.{function}/{}, which the evaluator does not run yet",
                    args.len()
                ));
            }
        };
        let Value::Map(entries) = &args[at] else {
            return badmap(&args[at]);
        };
        Ok(match (function, args) {
            ("get", [key, _]) => match get(entries, key) {
                Some(value) => value.clone(),
                None => return badkey(key),
            },
            ("get", [key, _, default]) => get(entries, key)
                .cloned()
                .unwrap_or_else(|| default.clone()),
            ("find", [key, _]) => match get(entries, key) {
                Some(value) => Value::tuple(vec![Value::atom("ok"), value.clone()]),
                None => Value::atom("error"),
            },
            ("is_key", [key, _]) => Value::boolean(get(entries, key).is_some()),
            ("put", [key, value, _]) => {
                let mut entries = entries.clone();
                put(&mut entries, key.clone(), value.clone());
                Value::Map(entries)
            }
            ("update", [key, value, _]) => {
                if get(entries, key).is_none() {
                    return badkey(key);
                }
                let mut entries = entries.clone();
                put(&mut entries, key.clone(), value.clone());
                Value::Map(entries)
            }
            ("update_with", [key, fun, _]) | ("update_with", [key, fun, _, _]) => {
                let initial = (args.len() == 4).then(|| &args[2]);
                let updated = match (get(entries, key), initial) {
                    (Some(value), _) => self.apply(fun.clone(), vec![value.clone()])?,
                    (None, Some(initial)) => initial.clone(),
                    (None, None) => return badkey(key),
                };
                let mut entries = entries.clone();
                put(&mut entries, key.clone(), updated);
                Value::Map(entries)
            }
            ("remove", [key, _]) => Value::Map(
                entries
                    .iter()
                    .filter(|(k, _)| !crate::order::exactly_equal(k, key))
                    .cloned()
                    .collect(),
            ),
            ("take", [key, _]) => {
                if let Some(pos) = entries
                    .iter()
                    .position(|(k, _)| crate::order::exactly_equal(k, key))
                {
                    let mut rest = entries.clone();
                    let (_, val) = rest.remove(pos);
                    Value::tuple(vec![val, Value::Map(rest)])
                } else {
                    Value::atom("error")
                }
            }
            ("iterator", [_]) => {
                let pairs = ordered(entries, self.program.deterministic_map_order())?
                    .iter()
                    .map(|(k, v)| Value::tuple(vec![k.clone(), v.clone()]))
                    .collect();
                Value::tuple(vec![Value::atom("__exn_map_iter__"), Value::list(pairs)])
            }
            ("merge", [_, other]) => {
                let Value::Map(more) = other else {
                    return badmap(other);
                };
                let mut entries = entries.clone();
                for (key, value) in more {
                    put(&mut entries, key.clone(), value.clone());
                }
                Value::Map(entries)
            }
            ("size", [_]) => Value::Int(entries.len() as i64),
            ("to_list", [_]) => Value::list(
                ordered(entries, self.program.deterministic_map_order())?
                    .iter()
                    .map(|(k, v)| Value::tuple(vec![k.clone(), v.clone()]))
                    .collect(),
            ),
            ("keys", [_]) => Value::list(
                ordered(entries, self.program.deterministic_map_order())?
                    .iter()
                    .map(|(k, _)| k.clone())
                    .collect(),
            ),
            ("values", [_]) => Value::list(
                ordered(entries, self.program.deterministic_map_order())?
                    .iter()
                    .map(|(_, v)| v.clone())
                    .collect(),
            ),
            ("fold", [fun, acc, _]) => {
                let mut acc = acc.clone();
                for (key, value) in ordered(entries, self.program.deterministic_map_order())? {
                    acc = self.apply(fun.clone(), vec![key.clone(), value.clone(), acc])?;
                }
                acc
            }
            ("map", [fun, _]) => {
                let mut mapped = Vec::with_capacity(entries.len());
                for (key, value) in ordered(entries, self.program.deterministic_map_order())? {
                    mapped.push((
                        key.clone(),
                        self.apply(fun.clone(), vec![key.clone(), value.clone()])?,
                    ));
                }
                Value::Map(mapped)
            }
            ("filter", [fun, _]) => {
                let mut kept = Vec::new();
                for (key, value) in ordered(entries, self.program.deterministic_map_order())? {
                    match self
                        .apply(fun.clone(), vec![key.clone(), value.clone()])?
                        .as_boolean()
                    {
                        Some(true) => kept.push((key.clone(), value.clone())),
                        Some(false) => {}
                        None => {
                            return unsupported(
                                ":maps.filter/2 with a predicate that returns other than a boolean",
                            );
                        }
                    }
                }
                Value::Map(kept)
            }
            ("with" | "without", [keys, _]) => {
                let Value::List {
                    items: keys,
                    tail: None,
                } = keys
                else {
                    return unsupported(format!(
                        ":maps.{function}/2 with keys that are not a proper list"
                    ));
                };
                let listed = |key: &Value| {
                    keys.iter()
                        .any(|listed| crate::order::exactly_equal(listed, key))
                };
                Value::Map(
                    entries
                        .iter()
                        .filter(|(key, _)| listed(key) == (function == "with"))
                        .cloned()
                        .collect(),
                )
            }
            _ => {
                return unsupported(format!(
                    ":maps.{function}/{}, which the evaluator does not run yet",
                    args.len()
                ));
            }
        })
    }
}

/// `:maps.from_list`: pairs, a later key replacing an earlier one.
fn from_list(list: &Value) -> Evaluated<Value> {
    let Value::List { items, tail: None } = list else {
        return unsupported(":maps.from_list/1 of what is not a proper list");
    };
    let mut entries = Vec::new();
    for pair in items {
        match pair {
            Value::Tuple(pair) if pair.len() == 2 => {
                put(&mut entries, pair[0].clone(), pair[1].clone())
            }
            _ => return unsupported(":maps.from_list/1 of what is not a list of pairs"),
        }
    }
    Ok(Value::Map(entries))
}

fn from_keys(list: &Value, value: &Value) -> Evaluated<Value> {
    let Value::List { items, tail: None } = list else {
        return unsupported(":maps.from_keys/2 of what is not a proper list");
    };
    let mut entries = Vec::new();
    for key in items {
        put(&mut entries, key.clone(), value.clone());
    }
    Ok(Value::Map(entries))
}

fn next_iter(iter: &Value) -> Evaluated<Value> {
    let Value::Tuple(parts) = iter else {
        return unsupported(":maps.next/1 on non-iterator");
    };
    let [Value::Atom(tag), Value::List { items, tail: None }] = parts.as_slice() else {
        return unsupported(":maps.next/1 on non-iterator");
    };
    if tag != "__exn_map_iter__" {
        return unsupported(":maps.next/1 on non-iterator");
    }
    let Some((first, rest)) = items.split_first() else {
        return Ok(Value::atom("none"));
    };
    let Value::Tuple(pair) = first else {
        return unsupported(":maps.next/1 malformed iterator");
    };
    let [k, v] = pair.as_slice() else {
        return unsupported(":maps.next/1 malformed iterator");
    };
    Ok(Value::tuple(vec![
        k.clone(),
        v.clone(),
        Value::tuple(vec![
            Value::atom("__exn_map_iter__"),
            Value::list(rest.to_vec()),
        ]),
    ]))
}
