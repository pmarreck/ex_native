// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_fn.erl, lib/elixir/src/elixir_expand.erl and
// lib/elixir/src/elixir_import.erl.

//! Captures, `&`: `&fun/arity` and `&Mod.fun/arity` as Elixir writes them,
//! `&fun(&1, &2)` with its arguments in order as the function it names,
//! and every other capture as the `fn` it stands for, whose arguments are
//! variables numbered by the module's counter.

use std::collections::BTreeMap;

use exnative_syntax::term::{Integer, Term};

use crate::dispatch::{Import, dispatch_import, dispatch_require};
use crate::expand::{Out, expand};
use crate::meta::{self, list, triple};
use crate::quoted;
use crate::scope::assert_no_match_or_guard_scope;
use crate::state::{Env, ExState};
use crate::warnings::{Reason, file_warn_worded};
use crate::{Expanded, file_error, unsupported, worded};

/// `elixir_expand:expand_fn_capture/4` with the clause of `expand/3` for
/// `&`.
pub fn expand_capture(meta: &Term, arg: &Term, s: ExState, e: Env) -> Expanded<Out> {
    assert_no_match_or_guard_scope(meta, "&", &s, &e)?;
    match capture(meta, arg, s, e)? {
        Captured::Remote {
            remote,
            fun,
            arity,
            require_meta,
            dot_meta,
            s,
            e,
        } => {
            let dot = Term::call(
                Term::atom("."),
                dot_meta,
                Term::list(vec![remote, Term::atom(&fun)]),
            );
            let call = Term::call(dot, require_meta, Term::list(vec![]));
            Ok((by_arity(meta, call, arity), s, e))
        }
        Captured::Local {
            fun,
            arity,
            local_meta,
            s,
            e,
        } => {
            if e.function.is_none() {
                let message = format!("undefined function {fun}/{arity} (there is no such import)");
                return file_error(meta, worded("undefined_local_capture", message));
            }
            let call = Term::call(Term::atom(&fun), local_meta, Term::atom("nil"));
            Ok((by_arity(meta, call, arity), s, e))
        }
        Captured::Expand(fun, s, e) => expand(&fun, s, e),
    }
}

/// `{'&', Meta, [{'/', [], [Call, Arity]}]}`.
fn by_arity(meta: &Term, call: Term, arity: usize) -> Term {
    let slash = Term::call(
        Term::atom("/"),
        Term::list(vec![]),
        Term::list(vec![call, Term::int(arity as i64)]),
    );
    Term::call(Term::atom("&"), meta.clone(), Term::list(vec![slash]))
}

/// What `elixir_fn:capture/4` makes of a capture.
enum Captured {
    Remote {
        remote: Term,
        fun: String,
        arity: usize,
        require_meta: Term,
        dot_meta: Term,
        s: ExState,
        e: Env,
    },
    Local {
        fun: String,
        arity: usize,
        local_meta: Term,
        s: ExState,
        e: Env,
    },
    Expand(Term, ExState, Env),
}

/// How a capture's arguments read: `&fun/arity`'s, `&1` to `&n` in order,
/// or anything else.
#[derive(Clone, Copy, PartialEq)]
enum ArgsType {
    Arity,
    Sequential,
    NonSequential,
}

/// `elixir_fn:capture/4`.
fn capture(meta: &Term, arg: &Term, s: ExState, e: Env) -> Expanded<Captured> {
    if let Some((Term::Atom(slash), _, parts)) = triple(arg)
        && slash == "/"
        && let Some([call, Term::Integer(arity)]) = list(parts)
    {
        let arity = small(arity);
        if let Some((dot, require_meta, Term::List { items, tail: None })) = triple(call)
            && items.is_empty()
            && let Some((Term::Atom(dot_name), _, dot_args)) = triple(dot)
            && dot_name == "."
            && let Some([module, Term::Atom(fun)]) = list(dot_args)
        {
            let args = args_from_arity(meta, arity)?;
            // `handle_capture_possible_warning/6`.
            if args.is_empty() && !meta::is_true(require_meta, "no_parens") {
                let message = quoted::to_string(module).map(|module| {
                    format!(
                        "extra parentheses on a remote function capture &{module}.{fun}()/0 have been deprecated. Please remove the parentheses: &{module}.{fun}/0"
                    )
                });
                file_warn_worded(meta, &e, Reason::ParensRemoteCapture, message);
            }
            let call = Term::call(dot.clone(), require_meta.clone(), Term::list(args));
            return capture_require(&call, s, e, ArgsType::Arity);
        }
        if let Some((Term::Atom(name), import_meta, Term::Atom(_))) = triple(call) {
            let args = args_from_arity(meta, arity)?;
            let call = Term::call(Term::atom(name), import_meta.clone(), Term::list(args));
            return capture_import(&call, s, e, ArgsType::Arity);
        }
    }
    match triple(arg) {
        Some((dot, _, args)) if is_remote_dot(dot) && list(args).is_some() => {
            let args_type = check_sequential(list(args).unwrap_or_default());
            capture_require(arg, s, e, args_type)
        }
        Some((dot, _, args)) if is_dot_of_one(dot) && list(args).is_some() => {
            capture_expr(meta, arg, s, e, BTreeMap::new(), ArgsType::NonSequential)
        }
        Some((Term::Atom(name), _, args)) if name == "__block__" => match list(args) {
            Some([expr]) => capture(meta, expr, s, e),
            _ => {
                let message = quoted::to_string(arg).map(|expr| {
                    format!("block expressions are not allowed inside the capture operator &, got: {expr}")
                });
                file_error(meta, worded("block_expr_in_capture", message))
            }
        },
        Some((Term::Atom(_), _, args)) if list(args).is_some() => {
            let args_type = check_sequential(list(args).unwrap_or_default());
            capture_import(arg, s, e, args_type)
        }
        _ => match arg {
            Term::Tuple(pair) if pair.len() == 2 => {
                let tuple = Term::call(Term::atom("{}"), meta.clone(), Term::list(pair.clone()));
                capture(meta, &tuple, s, e)
            }
            Term::List { items, tail: None } => {
                let args_type = check_sequential(items);
                capture_expr(meta, arg, s, e, BTreeMap::new(), args_type)
            }
            Term::Integer(_) => {
                let message = quoted::to_string(arg).map(|position| {
                    format!(
                        "capture argument &{position} must be used within the capture operator &"
                    )
                });
                file_error(meta, worded("capture_arg_outside_of_capture", message))
            }
            _ => file_error(meta, worded("invalid_args_for_capture", invalid_args(arg))),
        },
    }
}

fn small(integer: &Integer) -> Option<i64> {
    match integer {
        Integer::Small(value) => Some(*value),
        _ => None,
    }
}

/// `{'.', _, [_, Fun]}` with an atom `Fun`.
fn is_remote_dot(dot: &Term) -> bool {
    matches!(triple(dot), Some((Term::Atom(name), _, args)) if name == "." && matches!(list(args), Some([_, Term::Atom(_)])))
}

/// `{'.', _, [_]}`: an anonymous function's call.
fn is_dot_of_one(dot: &Term) -> bool {
    matches!(triple(dot), Some((Term::Atom(name), _, args)) if name == "." && matches!(list(args), Some([_])))
}

/// `args_from_arity/3`: `&1` to `&arity`.
fn args_from_arity(meta: &Term, arity: Option<i64>) -> Expanded<Vec<Term>> {
    match arity {
        Some(arity @ 0..=255) => Ok((1..=arity)
            .map(|position| {
                Term::call(
                    Term::atom("&"),
                    Term::list(vec![]),
                    Term::list(vec![Term::int(position)]),
                )
            })
            .collect()),
        _ => {
            let message = arity.map(|arity| {
                format!("capture argument &{arity} must be numbered between 1 and 255")
            });
            file_error(meta, worded("invalid_arity_for_capture", message))
        }
    }
}

/// The message of `{invalid_args_for_capture, Arg}`.
fn invalid_args(arg: &Term) -> Option<String> {
    quoted::to_string(arg).map(|arg| {
        format!(
            "invalid args for &, expected one of:\n\n  * &Mod.fun/arity to capture a remote function, such as &Enum.map/2\n  * &fun/arity to capture a local or imported function, such as &is_atom/1\n  * &some_code(&1, ...) containing at least one argument as &1, such as &List.flatten(&1)\n\nGot: {arg}"
        )
    })
}

/// `check_sequential_and_not_empty/1`.
fn check_sequential(args: &[Term]) -> ArgsType {
    if args.is_empty() {
        return ArgsType::NonSequential;
    }
    let sequential = args.iter().zip(1..).all(|(arg, position)| {
        matches!(triple(arg), Some((Term::Atom(name), _, parts)) if name == "&" && matches!(list(parts), Some([Term::Integer(Integer::Small(p))]) if *p == position))
    });
    if sequential {
        ArgsType::Sequential
    } else {
        ArgsType::NonSequential
    }
}

/// `capture_import/4`.
fn capture_import(expr: &Term, s: ExState, e: Env, args_type: ArgsType) -> Expanded<Captured> {
    let Some((Term::Atom(name), import_meta, args)) = triple(expr) else {
        return file_error(&Term::list(vec![]), "invalid_args_for_capture");
    };
    let arity = list(args).map_or(0, <[Term]>::len);
    if name == "super" {
        let (kind, fun) = crate::definitions::overridable::target(import_meta, arity, &e)?;
        // Macro captures expand to a closure that invokes the macro.
        // Reordered arguments also need a closure, with a local call to
        // the private implementation, not a capture of its full arity.
        if kind == "defmacrop" {
            return capture_expr(import_meta, expr, s, e, BTreeMap::new(), args_type);
        }
        if args_type == ArgsType::NonSequential {
            let call = Term::call(Term::atom(&fun), import_meta.clone(), args.clone());
            return capture_expr(import_meta, &call, s, e, BTreeMap::new(), args_type);
        }
        return Ok(Captured::Local {
            fun,
            arity,
            local_meta: import_meta.clone(),
            s,
            e,
        });
    }
    if args_type != ArgsType::NonSequential && !is_special_form(name, arity) {
        return Ok(match dispatch_import(import_meta, name, arity, &e)? {
            Import::Function { receiver, name } => Captured::Remote {
                remote: Term::atom(&receiver),
                fun: name,
                arity,
                require_meta: import_meta.clone(),
                dot_meta: import_meta.clone(),
                s,
                e,
            },
            Import::Defined { receiver, .. }
                if receiver == "Elixir.Kernel"
                    && let Some(fun) =
                        crate::kernel_macros::capture_macro(name, arity, import_meta) =>
            {
                Captured::Expand(fun, s, e)
            }
            Import::Macro { .. } | Import::Defined { .. } => {
                return unsupported("a capture of a macro, which is an error");
            }
            Import::Local => Captured::Local {
                fun: name.clone(),
                arity,
                local_meta: import_meta.clone(),
                s,
                e,
            },
        });
    }
    capture_expr(import_meta, expr, s, e, BTreeMap::new(), args_type)
}

/// `capture_require/4`.
fn capture_require(expr: &Term, s: ExState, e: Env, args_type: ArgsType) -> Expanded<Captured> {
    let Some((dot, require_meta, args)) = triple(expr) else {
        return file_error(&Term::list(vec![]), "invalid_args_for_capture");
    };
    let Some((_, dot_meta, dot_args)) = triple(dot) else {
        return file_error(require_meta, "invalid_args_for_capture");
    };
    let Some([left, Term::Atom(right)]) = list(dot_args) else {
        return file_error(require_meta, "invalid_args_for_capture");
    };
    let arity = list(args).map_or(0, <[Term]>::len);
    let mut dict = BTreeMap::new();
    let escaped_left = escape(left, &e, &mut dict)?;
    if !dict.is_empty() {
        let dot = Term::call(
            Term::atom("."),
            dot_meta.clone(),
            Term::list(vec![escaped_left, Term::atom(right)]),
        );
        let call = Term::call(dot, require_meta.clone(), args.clone());
        return capture_expr(require_meta, &call, s, e, dict, args_type);
    }
    let (expanded_left, se, ee) = expand(&escaped_left, s, e)?;
    // Elixir warns of a capture by arity whose module is neither an atom
    // nor a variable, printing the module as written.
    if args_type == ArgsType::Arity
        && !matches!(expanded_left, Term::Atom(_))
        && !matches!(
            triple(&expanded_left),
            Some((Term::Atom(_), _, Term::Atom(_)))
        )
    {
        let message = quoted::to_string(left).map(|left| {
            format!(
                "expected the module in &module.fun/arity to expand to a variable or an atom, got: {left}\nYou can either compute the module name outside of & or convert it to a regular anonymous function."
            )
        });
        file_warn_worded(require_meta, &ee, Reason::ComplexModuleCapture, message);
    }
    let left = expanded_left;
    if args_type != ArgsType::NonSequential {
        match &left {
            Term::Atom(receiver) => {
                if receiver == "Elixir.Kernel"
                    && let Some(fun) =
                        crate::kernel_macros::capture_macro(right, arity, require_meta)
                {
                    return Ok(Captured::Expand(fun, se, ee));
                }
                let (module, function) =
                    dispatch_require(require_meta, receiver, right, arity, &ee)?;
                return Ok(Captured::Remote {
                    remote: Term::atom(&module),
                    fun: function,
                    arity,
                    require_meta: require_meta.clone(),
                    dot_meta: dot_meta.clone(),
                    s: se,
                    e: ee,
                });
            }
            _ if matches!(triple(&left), Some((Term::Atom(_), _, Term::Atom(_)))) => {
                return Ok(Captured::Remote {
                    remote: left,
                    fun: right.clone(),
                    arity,
                    require_meta: require_meta.clone(),
                    dot_meta: dot_meta.clone(),
                    s: se,
                    e: ee,
                });
            }
            _ => {}
        }
    }
    let dot = Term::call(
        Term::atom("."),
        dot_meta.clone(),
        Term::list(vec![left, Term::atom(right)]),
    );
    let call = Term::call(dot, require_meta.clone(), args.clone());
    capture_expr(require_meta, &call, se, ee, BTreeMap::new(), args_type)
}

/// `capture_expr/6`: the `fn` a capture stands for.
fn capture_expr(
    meta: &Term,
    expr: &Term,
    s: ExState,
    e: Env,
    mut dict: BTreeMap<i64, Term>,
    args_type: ArgsType,
) -> Expanded<Captured> {
    let escaped = escape(expr, &e, &mut dict)?;
    if dict.is_empty() {
        if args_type == ArgsType::NonSequential {
            return file_error(meta, worded("invalid_args_for_capture", invalid_args(expr)));
        }
        if let Some((dot, _, args)) = triple(&escaped)
            && matches!(triple(dot), Some((Term::Atom(name), _, dot_args)) if name == "." && matches!(list(dot_args), Some([_, _])))
        {
            let meta = meta::delete(meta, "no_parens");
            let call = Term::call(dot.clone(), meta.clone(), args.clone());
            let clause = Term::call(
                Term::atom("->"),
                meta.clone(),
                Term::list(vec![Term::list(vec![]), call]),
            );
            let fun = Term::call(Term::atom("fn"), meta, Term::list(vec![clause]));
            return Ok(Captured::Expand(fun, s, e));
        }
    }
    let mut vars = Vec::with_capacity(dict.len());
    for (expected, (position, var)) in (1..).zip(dict) {
        if position != expected {
            let message = format!(
                "capture argument &{position} cannot be defined without &{expected} (you cannot skip arguments, all arguments must be numbered)"
            );
            return file_error(meta, worded("capture_arg_without_predecessor", message));
        }
        vars.push(var);
    }
    let clause = Term::call(
        Term::atom("->"),
        meta.clone(),
        Term::list(vec![Term::list(vars), escaped]),
    );
    let fn_meta = meta::prepend(meta, "capture", Term::atom("true"));
    let fun = Term::call(Term::atom("fn"), fn_meta, Term::list(vec![clause]));
    Ok(Captured::Expand(fun, s, e))
}

/// `escape/3`: each `&n` made the variable that stands for it, numbered
/// by the module's counter the first time it appears.
fn escape(term: &Term, e: &Env, dict: &mut BTreeMap<i64, Term>) -> Expanded<Term> {
    if let Some((Term::Atom(name), meta, args)) = triple(term)
        && name == "&"
    {
        return match list(args) {
            Some([Term::Integer(Integer::Small(position))]) if *position > 0 => {
                if let Some(var) = dict.get(position) {
                    return Ok(var.clone());
                }
                let counter = e.next_counter()?;
                let meta = meta::prepend(
                    &meta::prepend(meta, "capture", Term::int(*position)),
                    "counter",
                    counter,
                );
                let var = Term::call(Term::atom("_&"), meta, Term::atom("elixir_fn"));
                dict.insert(*position, var.clone());
                Ok(var)
            }
            Some([position @ Term::Integer(_)]) => {
                let message = quoted::to_string(position).map(|position| {
                    format!("capture argument &{position} must be numbered between 1 and 255")
                });
                file_error(meta, worded("invalid_arity_for_capture", message))
            }
            _ => {
                let message = quoted::to_string(term).map(|arg| {
                    format!(
                        "nested captures are not allowed. You cannot define a function using the capture operator & inside another function defined via &. Got invalid nested capture: {arg}"
                    )
                });
                file_error(meta, worded("nested_capture", message))
            }
        };
    }
    match term {
        Term::Tuple(items) if items.len() == 3 => {
            let left = escape(&items[0], e, dict)?;
            let right = escape(&items[2], e, dict)?;
            Ok(Term::Tuple(vec![left, items[1].clone(), right]))
        }
        Term::Tuple(items) if items.len() == 2 => {
            let left = escape(&items[0], e, dict)?;
            let right = escape(&items[1], e, dict)?;
            Ok(Term::Tuple(vec![left, right]))
        }
        Term::List { items, tail } => {
            let items = items
                .iter()
                .map(|item| escape(item, e, dict))
                .collect::<Expanded<Vec<_>>>()?;
            let tail = match tail {
                Some(tail) => Some(Box::new(escape(tail, e, dict)?)),
                None => None,
            };
            Ok(Term::List { items, tail })
        }
        _ => Ok(term.clone()),
    }
}

/// `elixir_import:special_form/2`.
fn is_special_form(name: &str, arity: usize) -> bool {
    matches!(
        (name, arity),
        ("&" | "^", 1)
            | ("=" | "%" | "|" | "." | "::", 2)
            | (
                "__aliases__" | "__block__" | "__cursor__" | "->" | "<<>>" | "{}" | "%{}",
                _
            )
            | ("alias" | "require" | "import", 1 | 2)
            | (
                "__ENV__" | "__CALLER__" | "__STACKTRACE__" | "__MODULE__" | "__DIR__",
                0
            )
            | ("quote", 1 | 2)
            | ("unquote" | "unquote_splicing", 1)
            | ("fn" | "super" | "for" | "with", _)
            | ("cond" | "try" | "receive", 1)
            | ("case", 2)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn special_forms_of_any_arity() {
        assert!(is_special_form("{}", 2));
        assert!(is_special_form("case", 2));
        assert!(!is_special_form("case", 1));
        assert!(!is_special_form("length", 1));
    }
}
