// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_clauses.erl ('case'/4, 'cond'/4, 'receive'/4,
// 'try'/4, warn_catch_before_rescue/4),
// lib/elixir/src/elixir_expand.erl (expand_case/5) and
// lib/elixir/src/elixir_fn.erl (expand/4).

//! The constructs made of `->` clauses: `case`, `cond`, `receive` and
//! anonymous functions. Each takes the version counter after its clauses
//! as its own, in front of its metadata, and the next construct the one
//! after.

use exnative_syntax::term::Term;

use crate::booleans::{returns_boolean, rewrite_case_clauses};
use crate::clauses::{Left, Where, expand_clauses, origin};
use crate::expand::{Out, expand};
use crate::meta::{self, atom, list, triple};
use crate::quoted;
use crate::scope::assert_no_match_or_guard_scope;
use crate::state::{Env, ExState};
use crate::unused::{merge_and_check_unused_vars, reset_unused_vars};
use crate::warnings::{Reason, file_warn_in_file};
use crate::{Expanded, file_error, worded};

/// `{name, [version: counter | meta], args}` and the state after it.
pub(crate) fn versioned(name: &str, meta: &Term, args: Vec<Term>, mut s: ExState, e: Env) -> Out {
    let counter = s.version;
    s.version += 1;
    let meta = meta::prepend(meta, "version", Term::int(counter));
    (Term::call(Term::atom(name), meta, Term::list(args)), s, e)
}

/// The keyword list of a construct's clauses, as `(key, value)` pairs.
fn options<'a>(
    meta: &Term,
    construct: &str,
    options: &'a Term,
) -> Expanded<Vec<(&'a str, &'a Term)>> {
    let Some(items) = list(options) else {
        let message = format!("invalid arguments for \"{construct}\"");
        return file_error(meta, worded("invalid_args", message));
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
fn at_most_once(
    meta: &Term,
    construct: &str,
    options: &[(&str, &Term)],
    key: &str,
) -> Expanded<()> {
    if options.iter().filter(|(k, _)| *k == key).count() > 1 {
        let message = format!("duplicate \"{key}\" clauses given for \"{construct}\"");
        return file_error(meta, worded("duplicated_clauses", message));
    }
    Ok(())
}

/// The message of `{missing_option, Construct, Opts}`.
pub(crate) fn missing(construct: &str, keys: &[&str]) -> String {
    let keys: Vec<String> = keys.iter().map(|key| format!(":{key}")).collect();
    format!("missing {} option in \"{construct}\"", keys.join("/"))
}

/// The message of `{unexpected_option, Kind, Option}`.
pub(crate) fn unexpected(construct: &str, key: &str) -> Option<String> {
    quoted::inspect_atom(key).map(|key| format!("unexpected option {key} in \"{construct}\""))
}

fn pair(key: &str, value: Term) -> Term {
    Term::tuple(vec![Term::atom(key), value])
}

/// `expand_case/5` and `elixir_clauses:'case'/4`: `case expr do clauses end`.
pub fn expand_case(meta: &Term, expr: &Term, opts: &Term, s: ExState, e: Env) -> Expanded<Out> {
    assert_no_match_or_guard_scope(meta, "case", &s, &e)?;
    let (expr, mut s, e) = expand(expr, s, e)?;
    let rewritten;
    let opts = if meta::is_true(meta, "optimize_boolean") && returns_boolean(&expr) {
        rewritten = rewrite_case_clauses(opts);
        &rewritten
    } else {
        opts
    };
    let opts = options(meta, "case", opts)?;
    if opts.is_empty() {
        return file_error(meta, worded("missing_option", missing("case", &["do"])));
    }
    at_most_once(meta, "case", &opts, "do")?;
    let mut expanded = Vec::with_capacity(opts.len());
    for (key, clauses) in opts {
        if key != "do" {
            return file_error(meta, worded("unexpected_option", unexpected("case", key)));
        }
        let at = Where::of("case", meta, "do");
        let (clauses, next) = expand_clauses(meta, Left::OneHead, at, clauses, s, &e)?;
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
    let opts = options(meta, "cond", opts)?;
    if opts.is_empty() {
        return file_error(meta, worded("missing_option", missing("cond", &["do"])));
    }
    at_most_once(meta, "cond", &opts, "do")?;
    if let Some((_, clauses)) = opts.iter().find(|(key, _)| *key == "do")
        && let Some(last) = list(clauses).and_then(<[Term]>::last)
        && is_underscore_clause(last)
    {
        // At the last clause's arrow, as `assert_no_underscore_clause_in_cond/2`.
        let arrow_meta = triple(last).map_or(meta, |(_, arrow_meta, _)| arrow_meta);
        let message = "invalid use of _ inside \"cond\". If you want the last clause to always match, you probably meant to use: true ->";
        return file_error(arrow_meta, worded("underscore_in_cond", message.to_owned()));
    }
    let mut expanded = Vec::with_capacity(opts.len());
    for (key, clauses) in opts {
        if key != "do" {
            return file_error(meta, worded("unexpected_option", unexpected("cond", key)));
        }
        let at = Where::of("cond", meta, "do");
        let (clauses, next) = expand_clauses(meta, Left::OneExpression, at, clauses, s, &e)?;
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
    let opts = options(meta, "receive", opts)?;
    if opts.is_empty() {
        return file_error(
            meta,
            worded("missing_option", missing("receive", &["do", "after"])),
        );
    }
    at_most_once(meta, "receive", &opts, "do")?;
    at_most_once(meta, "receive", &opts, "after")?;
    let mut expanded = Vec::with_capacity(opts.len());
    for (key, clauses) in opts {
        match key {
            // `do` with an empty block waits only for `after`.
            "do" if matches!(triple(clauses), Some((Term::Atom(name), _, args)) if name == "__block__" && list(args).is_some_and(<[Term]>::is_empty)) =>
            {
                expanded.push(pair(key, clauses.clone()));
            }
            "do" => {
                let at = Where::of("receive", meta, "do");
                let (clauses, next) = expand_clauses(meta, Left::OneHead, at, clauses, s, &e)?;
                expanded.push(pair(key, clauses));
                s = next;
            }
            "after" if list(clauses).is_some_and(|items| items.len() == 1) => {
                let at = Where::of("receive", meta, "after");
                let (clauses, next) =
                    expand_clauses(meta, Left::OneExpression, at, clauses, s, &e)?;
                expanded.push(pair(key, clauses));
                s = next;
            }
            "after" => {
                let message = "expected a single -> clause for :after in \"receive\"";
                return file_error(
                    meta,
                    worded("multiple_after_clauses_in_receive", message.to_owned()),
                );
            }
            _ => {
                return file_error(
                    meta,
                    worded("unexpected_option", unexpected("receive", key)),
                );
            }
        }
    }
    Ok(versioned("receive", meta, vec![Term::list(expanded)], s, e))
}

/// `elixir_fn:expand/4`: `fn clauses end`, whose clauses must take the same
/// number of arguments.
pub fn expand_fn(meta: &Term, clauses: &Term, s: ExState, e: Env) -> Expanded<Out> {
    assert_no_match_or_guard_scope(meta, "fn", &s, &e)?;
    let Some(items) = list(clauses) else {
        return file_error(
            meta,
            worded("invalid_args", "invalid arguments for \"fn\"".to_owned()),
        );
    };
    for item in items {
        let left = triple(item)
            .and_then(|(_, _, args)| list(args))
            .and_then(|args| match args {
                [left, _] => list(left),
                _ => None,
            });
        let Some(left) = left else {
            return file_error(meta, "bad_or_missing_clauses");
        };
        if left
            .iter()
            .any(|arg| matches!(triple(arg), Some((Term::Atom(name), _, _)) if name == "\\\\"))
        {
            let message = "anonymous functions cannot have optional arguments";
            return file_error(meta, worded("defaults_in_args", message.to_owned()));
        }
    }
    let (expanded, s) = expand_clauses(meta, Left::Head, Where::function(), clauses, s, &e)?;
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
        let message = "cannot mix clauses with different arities in anonymous functions";
        return file_error(
            meta,
            worded("clauses_with_different_arities", message.to_owned()),
        );
    }
    let clauses = list(&expanded).unwrap_or_default().to_vec();
    Ok(versioned("fn", meta, clauses, s, e))
}

/// `warn_catch_before_rescue/4`: the first `rescue` after a `catch` is
/// warned of, once.
fn warn_catch_before_rescue(meta: &Term, opts: &[(&str, &Term)], e: &Env) {
    let mut caught = false;
    for (key, _) in opts {
        match *key {
            "catch" => caught = true,
            "rescue" if caught => {
                let message = format!(
                    "\"catch\" should always come after \"rescue\" in {}",
                    origin(meta, "try")
                );
                file_warn_in_file(meta, e, Reason::CatchBeforeRescue, message);
                return;
            }
            _ => {}
        }
    }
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
/// them; `catch` and `rescue` may read `__STACKTRACE__`. A `try` of `do`
/// and `else` alone is warned of before its options are checked, and a
/// `rescue` after a `catch` once they are.
pub fn expand_try(meta: &Term, opts: &Term, mut s: ExState, e: Env) -> Expanded<Out> {
    assert_no_match_or_guard_scope(meta, "try", &s, &e)?;
    let opts = options(meta, "try", opts)?;
    match opts.as_slice() {
        [] => return file_error(meta, worded("missing_option", missing("try", &["do"]))),
        [("do", _)] => {
            let message = missing("try", &["catch", "rescue", "after"]);
            return file_error(meta, worded("missing_option", message));
        }
        [("do", _), ("else", _)] => {
            let message = format!(
                "\"else\" shouldn't be used as the only clause in \"{}\", use \"case\" instead",
                origin(meta, "try")
            );
            file_warn_in_file(meta, &e, Reason::TryWithOnlyElseClause, message);
        }
        _ => {}
    }
    for key in ["do", "rescue", "catch", "else", "after"] {
        at_most_once(meta, "try", &opts, key)?;
    }
    warn_catch_before_rescue(meta, &opts, &e);
    let mut expanded = Vec::with_capacity(opts.len());
    for (key, value) in opts {
        let value = match key {
            "do" | "after" => {
                let reset = reset_unused_vars(s.clone());
                let (value, se, ee) = expand(value, reset, e.clone())?;
                s = merge_and_check_unused_vars(se, s, &ee);
                value
            }
            "else" => {
                let at = Where::of("try", meta, "else");
                let (clauses, next) = expand_clauses(meta, Left::OneHead, at, value, s, &e)?;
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
                    Where::of("try", meta, key),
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
            _ => return file_error(meta, worded("unexpected_option", unexpected("try", key))),
        };
        expanded.push(pair(key, value));
    }
    Ok(versioned("try", meta, vec![Term::list(expanded)], s, e))
}
