// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_quote.erl (validate_quote/1, unquote/1, dot/5,
// list/2, tail_list/3, shallow_valid_ast/1 and annotate/2).

//! The functions of `:elixir_quote` that the code `quote` expands to
//! calls as it runs: `unquote` puts in code it checks shallowly,
//! `unquote_splicing` puts in a list of it, and a dotted `unquote` builds
//! the call or alias it names. The checks raise an `ArgumentError` whose
//! message inspects the code, which stops the evaluator instead.

use crate::value::Value;
use crate::{Evaluated, unsupported};

/// The names `annotate/2` treats as definitions: `?defs(Kind)`.
const DEFS: &[&str] = &["def", "defp", "defmacro", "defmacrop", "@"];
/// `?lexical(Kind)`.
const LEXICAL: &[&str] = &["import", "alias", "require"];

/// `:elixir_quote.function(args)`.
pub(crate) fn call(function: &str, args: Vec<Value>) -> Evaluated<Value> {
    match (function, args.as_slice()) {
        ("validate_quote", [expr]) => Ok(expr.clone()),
        ("unquote", [expr]) if valid_ast(expr) => Ok(expr.clone()),
        ("unquote", [_]) => unsupported("unquote of a term that is not code, which raises"),
        ("dot", [dot_meta, left, right, args, context]) => {
            let built = dot(dot_meta, left, right, args)?;
            Ok(annotate(built, context))
        }
        ("list", [left, right]) => match (proper(left), proper(right)) {
            (Some(left), Some(right)) if valid_list(left) => {
                Ok(Value::list(left.iter().chain(right).cloned().collect()))
            }
            (_, Some(_)) => {
                unsupported("unquote_splicing of a term that is not a list of code, which raises")
            }
            _ => unsupported("elixir_quote.list/2 after something that is not a list"),
        },
        ("tail_list", [left, right, tail]) => tail_list(left, right, tail),
        _ => unsupported(format!(
            "elixir_quote.{function}/{}, which the evaluator does not run",
            args.len()
        )),
    }
}

/// `tail_list/3`: the items before a splice, the splice, and the tail:
/// a proper list when the tail is one, otherwise the tail after the last
/// item, `{:|, [], [last, tail]}`.
fn tail_list(left: &Value, right: &Value, tail: &Value) -> Evaluated<Value> {
    let Some(spliced) = proper(left).filter(|items| valid_list(items)) else {
        return unsupported("unquote_splicing of a term that is not a list of code, which raises");
    };
    let before = proper(tail);
    if let (Some(right), Some(before)) = (proper(right), before) {
        let items = before.iter().chain(spliced).chain(right).cloned().collect();
        return Ok(Value::list(items));
    }
    let Some(before) = before else {
        return unsupported("elixir_quote.tail_list/3 after something that is not a list");
    };
    let mut items: Vec<Value> = before.iter().chain(spliced).cloned().collect();
    let Some(last) = items.pop() else {
        return unsupported("unquote_splicing of an empty list before a tail, which raises");
    };
    items.push(node(
        Value::atom("|"),
        Value::list(vec![]),
        Value::list(vec![last, right.clone()]),
    ));
    Ok(Value::list(items))
}

/// `dot/4`: `left.right`, or `left.right(args)`, with `right` an atom, an
/// alias or a call's quoted form.
fn dot(dot_meta: &Value, left: &Value, right: &Value, args: &Value) -> Evaluated<Value> {
    let no_args = matches!(args, Value::Atom(nil) if nil == "nil");
    let call = |name: &str, call_meta: Value, call_args: Value| {
        let target = node(
            Value::atom("."),
            dot_meta.clone(),
            Value::list(vec![left.clone(), Value::atom(name)]),
        );
        node(target, call_meta, call_args)
    };
    let no_parens = || prepend(dot_meta, "no_parens", Value::atom("true"));
    match (right, no_args) {
        (Value::Tuple(parts), true) if is_atom(&parts[0], "__aliases__") && parts.len() == 3 => {
            match proper(&parts[2]) {
                Some(aliases) => {
                    let mut all = vec![left.clone()];
                    all.extend(aliases.iter().cloned());
                    Ok(node(
                        Value::atom("__aliases__"),
                        dot_meta.clone(),
                        Value::list(all),
                    ))
                }
                None => unsupported("an alias whose parts are not a list in unquote"),
            }
        }
        (Value::Atom(name), true) if name.starts_with("Elixir.") => Ok(node(
            Value::atom("__aliases__"),
            dot_meta.clone(),
            Value::list(vec![left.clone(), right.clone()]),
        )),
        (Value::Atom(name), true) => Ok(call(name, no_parens(), Value::list(vec![]))),
        (Value::Tuple(parts), true) if parts.len() == 3 => match (&parts[0], &parts[2]) {
            (Value::Atom(name), Value::Atom(_)) => Ok(call(name, no_parens(), Value::list(vec![]))),
            (Value::Atom(name), call_args) => Ok(call(name, dot_meta.clone(), call_args.clone())),
            _ => unsupported("a dotted unquote of something that is not a call, which raises"),
        },
        (Value::Atom(name), false) => Ok(call(name, dot_meta.clone(), args.clone())),
        (Value::Tuple(parts), false) if parts.len() == 3 => match (&parts[0], &parts[2]) {
            (Value::Atom(name), Value::Atom(_)) => Ok(call(name, dot_meta.clone(), args.clone())),
            _ => unsupported(
                "a dotted unquote with arguments of something that is not a name, which raises",
            ),
        },
        _ => unsupported("a dotted unquote of something that is not a name, which raises"),
    }
}

/// `annotate/2`: a definition's head, and a directive, take the context.
fn annotate(tree: Value, context: &Value) -> Value {
    let Value::Tuple(parts) = &tree else {
        return tree;
    };
    if parts.len() != 3 {
        return tree;
    }
    let (head, tree_meta, rest) = (&parts[0], &parts[1], &parts[2]);
    let defines = match head {
        Value::Atom(name) => DEFS.contains(&name.as_str()),
        Value::Tuple(target) if target.len() == 3 && is_atom(&target[0], ".") => {
            matches!(proper(&target[2]), Some([_, Value::Atom(def)]) if DEFS.contains(&def.as_str()))
        }
        _ => false,
    };
    match proper(rest) {
        Some([first, others @ ..]) if defines => {
            let mut args = vec![annotate_def(first, context)];
            args.extend(others.iter().cloned());
            node(head.clone(), tree_meta.clone(), Value::list(args))
        }
        Some([_, ..]) if matches!(head, Value::Atom(name) if LEXICAL.contains(&name.as_str())) => {
            let tree_meta = keystore(&keydelete(tree_meta, "counter"), "context", context.clone());
            node(head.clone(), tree_meta, rest.clone())
        }
        _ => tree,
    }
}

/// `annotate_def/2`.
fn annotate_def(def: &Value, context: &Value) -> Value {
    let Value::Tuple(parts) = def else {
        return def.clone();
    };
    if parts.len() != 3 {
        return def.clone();
    }
    if is_atom(&parts[0], "when")
        && let Some([left, right]) = proper(&parts[2])
    {
        return node(
            parts[0].clone(),
            parts[1].clone(),
            Value::list(vec![annotate_def(left, context), right.clone()]),
        );
    }
    node(
        parts[0].clone(),
        keystore(&parts[1], "context", context.clone()),
        parts[2].clone(),
    )
}

/// `shallow_valid_ast/1`.
fn valid_ast(expr: &Value) -> bool {
    match proper(expr) {
        Some(items) => valid_list(items),
        None => valid_elem(expr),
    }
}

/// `shallow_valid_list/1`, of a proper list's items.
fn valid_list(items: &[Value]) -> bool {
    items.iter().all(valid_elem)
}

/// `shallow_valid_elem/1`.
fn valid_elem(expr: &Value) -> bool {
    match expr {
        Value::List { tail: None, .. }
        | Value::Atom(_)
        | Value::Binary(_)
        | Value::Int(_)
        | Value::Big(_)
        | Value::Float(_)
        | Value::Fun(_) => true,
        // An improper list is a list too.
        Value::List { .. } => true,
        Value::Tuple(parts) if parts.len() == 2 => valid_elem(&parts[0]) && valid_elem(&parts[1]),
        Value::Tuple(parts) if parts.len() == 3 => {
            let meta_list = is_list(&parts[1]);
            match (&parts[0], &parts[2]) {
                (Value::Atom(_), Value::Atom(_)) => meta_list,
                (Value::Atom(_), args) if is_list(args) => meta_list,
                (call, args) => meta_list && is_list(args) && valid_ast(call),
            }
        }
        _ => false,
    }
}

fn node(head: Value, node_meta: Value, rest: Value) -> Value {
    Value::tuple(vec![head, node_meta, rest])
}

/// `is_list/1`: a list, proper or not.
fn is_list(value: &Value) -> bool {
    matches!(value, Value::List { .. })
}

fn is_atom(value: &Value, name: &str) -> bool {
    matches!(value, Value::Atom(atom) if atom == name)
}

/// A proper list's items.
fn proper(value: &Value) -> Option<&[Value]> {
    match value {
        Value::List { items, tail: None } => Some(items),
        _ => None,
    }
}

/// `[{key, value} | meta]`.
fn prepend(meta: &Value, key: &str, value: Value) -> Value {
    let mut items = vec![Value::tuple(vec![Value::atom(key), value])];
    items.extend(proper(meta).unwrap_or_default().iter().cloned());
    Value::list(items)
}

fn key_is(item: &Value, key: &str) -> bool {
    matches!(item, Value::Tuple(pair) if !pair.is_empty() && is_atom(&pair[0], key))
}

/// `lists:keydelete/3`.
fn keydelete(meta: &Value, key: &str) -> Value {
    let mut items = proper(meta).unwrap_or_default().to_vec();
    if let Some(at) = items.iter().position(|item| key_is(item, key)) {
        items.remove(at);
    }
    Value::list(items)
}

/// `keystore/3`: the pair for `key` replaced where it is, or added at the
/// end.
fn keystore(meta: &Value, key: &str, value: Value) -> Value {
    let mut items = proper(meta).unwrap_or_default().to_vec();
    let pair = Value::tuple(vec![Value::atom(key), value]);
    match items.iter().position(|item| key_is(item, key)) {
        Some(at) => items[at] = pair,
        None => items.push(pair),
    }
    Value::list(items)
}
