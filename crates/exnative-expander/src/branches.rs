// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_clauses.erl ('case'/4, 'cond'/4, 'receive'/4),
// lib/elixir/src/elixir_expand.erl (expand_case/5) and
// lib/elixir/src/elixir_fn.erl (expand/4).

//! The constructs made of `->` clauses: `case`, `cond`, `receive` and
//! anonymous functions. Each takes the version counter after its clauses
//! as its own, in front of its metadata, and the next construct the one
//! after.

use exnative_syntax::term::Term;

use crate::clauses::{Left, expand_clauses};
use crate::expand::{Out, expand};
use crate::meta::{self, atom, list, triple};
use crate::scope::assert_no_match_or_guard_scope;
use crate::state::{Env, ExState};
use crate::{Expanded, file_error, unsupported};

/// `{name, [version: counter | meta], args}` and the state after it.
fn versioned(name: &str, meta: &Term, args: Vec<Term>, mut s: ExState, e: Env) -> Out {
    let counter = s.version;
    s.version += 1;
    let meta = meta::prepend(meta, "version", Term::int(counter));
    (Term::call(Term::atom(name), meta, Term::list(args)), s, e)
}

/// The keyword list of a construct's clauses, as `(key, value)` pairs.
fn options<'a>(meta: &Term, options: &'a Term) -> Expanded<Vec<(&'a str, &'a Term)>> {
    let Some(items) = list(options) else {
        return file_error(meta, "invalid_args");
    };
    items
        .iter()
        .map(|item| match item {
            Term::Tuple(pair) if pair.len() == 2 => match atom(&pair[0]) {
                Some(key) => Ok((key, &pair[1])),
                None => file_error(meta, "invalid_args"),
            },
            _ => file_error(meta, "invalid_args"),
        })
        .collect()
}

/// `assert_at_most_once/4`.
fn at_most_once(meta: &Term, options: &[(&str, &Term)], key: &str) -> Expanded<()> {
    if options.iter().filter(|(k, _)| *k == key).count() > 1 {
        return file_error(meta, format!("duplicated_clauses {key}"));
    }
    Ok(())
}

fn pair(key: &str, value: Term) -> Term {
    Term::tuple(vec![Term::atom(key), value])
}

/// `expand_case/5` and `elixir_clauses:'case'/4`: `case expr do clauses end`.
pub fn expand_case(meta: &Term, expr: &Term, opts: &Term, s: ExState, e: Env) -> Expanded<Out> {
    assert_no_match_or_guard_scope(meta, "case", &s, &e)?;
    if meta::get(meta, "optimize_boolean").is_some() {
        return unsupported("a case a macro marked optimize_boolean");
    }
    let (expr, mut s, e) = expand(expr, s, e)?;
    let opts = options(meta, opts)?;
    if opts.is_empty() {
        return file_error(meta, "missing_option case do");
    }
    at_most_once(meta, &opts, "do")?;
    let mut expanded = Vec::with_capacity(opts.len());
    for (key, clauses) in opts {
        if key != "do" {
            return file_error(meta, format!("unexpected_option case {key}"));
        }
        let (clauses, next) = expand_clauses(meta, Left::OneHead, clauses, s, &e)?;
        expanded.push(pair(key, clauses));
        s = next;
    }
    Ok(versioned(
        "case",
        meta,
        vec![expr, Term::list(expanded)],
        s,
        e,
    ))
}

/// `elixir_clauses:'cond'/4`: `cond do conditions end`, each condition an
/// expression rather than a pattern.
pub fn expand_cond(meta: &Term, opts: &Term, mut s: ExState, e: Env) -> Expanded<Out> {
    assert_no_match_or_guard_scope(meta, "cond", &s, &e)?;
    let opts = options(meta, opts)?;
    if opts.is_empty() {
        return file_error(meta, "missing_option cond do");
    }
    at_most_once(meta, &opts, "do")?;
    if let Some((_, clauses)) = opts.iter().find(|(key, _)| *key == "do")
        && let Some(last) = list(clauses).and_then(<[Term]>::last)
        && is_underscore_clause(last)
    {
        // At the last clause's arrow, as `assert_no_underscore_clause_in_cond/2`.
        let arrow_meta = triple(last).map_or(meta, |(_, arrow_meta, _)| arrow_meta);
        return file_error(arrow_meta, "underscore_in_cond");
    }
    let mut expanded = Vec::with_capacity(opts.len());
    for (key, clauses) in opts {
        if key != "do" {
            return file_error(meta, format!("unexpected_option cond {key}"));
        }
        let (clauses, next) = expand_clauses(meta, Left::OneExpression, clauses, s, &e)?;
        expanded.push(pair(key, clauses));
        s = next;
    }
    Ok(versioned("cond", meta, vec![Term::list(expanded)], s, e))
}

/// `{'->', Meta, [[{'_', _, Atom}], _]}`, which `cond` refuses last.
fn is_underscore_clause(clause: &Term) -> bool {
    let Some((Term::Atom(arrow), _, args)) = triple(clause) else {
        return false;
    };
    let Some([left, _]) = list(args) else {
        return false;
    };
    arrow == "->"
        && matches!(list(left), Some([var]) if matches!(triple(var), Some((Term::Atom(name), _, Term::Atom(_))) if name == "_"))
}

/// `elixir_clauses:'receive'/4`: `receive do clauses after timeout -> body end`.
pub fn expand_receive(meta: &Term, opts: &Term, mut s: ExState, e: Env) -> Expanded<Out> {
    assert_no_match_or_guard_scope(meta, "receive", &s, &e)?;
    let opts = options(meta, opts)?;
    if opts.is_empty() {
        return file_error(meta, "missing_option receive do after");
    }
    at_most_once(meta, &opts, "do")?;
    at_most_once(meta, &opts, "after")?;
    let mut expanded = Vec::with_capacity(opts.len());
    for (key, clauses) in opts {
        match key {
            // `do` with an empty block waits only for `after`.
            "do" if matches!(triple(clauses), Some((Term::Atom(name), _, args)) if name == "__block__" && list(args).is_some_and(<[Term]>::is_empty)) =>
            {
                expanded.push(pair(key, clauses.clone()));
            }
            "do" => {
                let (clauses, next) = expand_clauses(meta, Left::OneHead, clauses, s, &e)?;
                expanded.push(pair(key, clauses));
                s = next;
            }
            "after" if list(clauses).is_some_and(|items| items.len() == 1) => {
                let (clauses, next) = expand_clauses(meta, Left::OneExpression, clauses, s, &e)?;
                expanded.push(pair(key, clauses));
                s = next;
            }
            "after" => return file_error(meta, "multiple_after_clauses_in_receive"),
            _ => return file_error(meta, format!("unexpected_option receive {key}")),
        }
    }
    Ok(versioned("receive", meta, vec![Term::list(expanded)], s, e))
}

/// `elixir_fn:expand/4`: `fn clauses end`, whose clauses must take the same
/// number of arguments.
pub fn expand_fn(meta: &Term, clauses: &Term, s: ExState, e: Env) -> Expanded<Out> {
    assert_no_match_or_guard_scope(meta, "fn", &s, &e)?;
    let Some(items) = list(clauses) else {
        return file_error(meta, "invalid_args fn");
    };
    for item in items {
        let left = triple(item)
            .and_then(|(_, _, args)| list(args))
            .and_then(|args| match args {
                [left, _] => list(left),
                _ => None,
            });
        let Some(left) = left else {
            return file_error(meta, "bad_or_missing_clauses fn");
        };
        if left
            .iter()
            .any(|arg| matches!(triple(arg), Some((Term::Atom(name), _, _)) if name == "\\\\"))
        {
            return file_error(meta, "defaults_in_args");
        }
    }
    let (expanded, s) = expand_clauses(meta, Left::Head, clauses, s, &e)?;
    let arities: std::collections::BTreeSet<usize> = list(&expanded)
        .unwrap_or_default()
        .iter()
        .filter_map(|clause| {
            triple(clause)
                .and_then(|(_, _, args)| list(args))
                .and_then(|args| list(&args[0]))
        })
        .map(fn_arity)
        .collect();
    if arities.len() != 1 {
        return file_error(meta, "clauses_with_different_arities");
    }
    let clauses = list(&expanded).unwrap_or_default().to_vec();
    Ok(versioned("fn", meta, clauses, s, e))
}

/// `fn_arity/1`: a guarded head's arguments are all but its guard.
fn fn_arity(args: &[Term]) -> usize {
    match args {
        [when] => match triple(when) {
            Some((Term::Atom(name), _, all)) if name == "when" => {
                list(all).map_or(1, |all| all.len() - 1)
            }
            _ => 1,
        },
        _ => args.len(),
    }
}

/// `elixir_clauses:'try'/4`: `try do ... rescue ... catch ... else ... after
/// ... end`. `do` and `after` are bodies whose variables do not outlive
/// them; `catch` and `rescue` may read `__STACKTRACE__`.
pub fn expand_try(meta: &Term, opts: &Term, mut s: ExState, e: Env) -> Expanded<Out> {
    assert_no_match_or_guard_scope(meta, "try", &s, &e)?;
    let opts = options(meta, opts)?;
    match opts.as_slice() {
        [] => return file_error(meta, "missing_option try do"),
        [("do", _)] => return file_error(meta, "missing_option try catch rescue after"),
        _ => {}
    }
    for key in ["do", "rescue", "catch", "else", "after"] {
        at_most_once(meta, &opts, key)?;
    }
    let mut expanded = Vec::with_capacity(opts.len());
    for (key, value) in opts {
        let value = match key {
            "do" | "after" => {
                let (value, se, _) = expand(value, s.clone(), e.clone())?;
                s = ExState {
                    read: s.read,
                    write: s.write,
                    ..se
                };
                value
            }
            "else" => {
                let (clauses, next) = expand_clauses(meta, Left::OneHead, value, s, &e)?;
                s = next;
                clauses
            }
            "catch" | "rescue" => {
                let left = if key == "catch" {
                    Left::Catch
                } else {
                    Left::Rescue
                };
                let stacktrace = s.stacktrace;
                let (clauses, next) = expand_clauses(
                    meta,
                    left,
                    value,
                    ExState {
                        stacktrace: true,
                        ..s
                    },
                    &e,
                )?;
                s = ExState { stacktrace, ..next };
                clauses
            }
            _ => return file_error(meta, format!("unexpected_option try {key}")),
        };
        expanded.push(pair(key, value));
    }
    Ok(versioned("try", meta, vec![Term::list(expanded)], s, e))
}
