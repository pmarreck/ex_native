// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_clauses.erl (with/4, expand_with/2,
// expand_with_do/5 and expand_with_else/5),
// lib/elixir/src/elixir_expand.erl (expand/3 of with) and
// lib/elixir/src/elixir_utils.erl (split_opts/1).

//! `with`: its clauses in turn, each `pattern <- expression`, whose
//! pattern binds what the next clauses and `do` see, or an expression;
//! then `do`, and the `else` clauses, which see none of it. `with` takes
//! the version counter after them all, and leaves no variable behind.

use exnative_syntax::term::Term;

use crate::branches::{missing, unexpected, versioned};
use crate::clauses::{Left, Where, expand_clauses, head};
use crate::expand::{Out, expand};
use crate::meta::{list, triple};
use crate::scope::assert_no_match_or_guard_scope;
use crate::state::{Env, ExState};
use crate::unused::{merge_and_check_unused_vars, reset_unused_vars};
use crate::warnings::{Reason, file_warn_in_file};
use crate::{Expanded, file_error, unsupported, worded};

/// `expand/3` of `with` and `elixir_clauses:with/4`.
pub fn expand_with(meta: &Term, args: &[Term], s: ExState, e: Env) -> Expanded<Out> {
    assert_no_match_or_guard_scope(meta, "with", &s, &e)?;
    let (exprs, mut opts) = split_opts(args)?;
    let before = s.clone();
    let (mut acc, mut env) = (reset_unused_vars(s), e.clone());
    let mut has_match = false;
    let mut expanded = Vec::with_capacity(exprs.len() + 1);
    for expr in exprs {
        // `expand_with/2`.
        match triple(expr) {
            Some((Term::Atom(name), arrow_meta, sides))
                if name == "<-" && list(sides).is_some_and(|sides| sides.len() == 2) =>
            {
                let sides = list(sides).unwrap_or_default();
                let (right, sr, er) = expand(&sides[1], acc.clone(), env)?;
                let sm = sr.reset_read(&acc);
                let (mut left, sl, el) = head(arrow_meta, &sides[..1], sm, er)?;
                let Some(left) = left.pop() else {
                    return unsupported("a with clause whose pattern expands to nothing");
                };
                has_match |= !is_var(&left);
                expanded.push(Term::call(
                    Term::atom("<-"),
                    arrow_meta.clone(),
                    Term::list(vec![left, right]),
                ));
                (acc, env) = (sl, el);
            }
            _ => {
                let (value, sv, ev) = expand(expr, acc, env)?;
                expanded.push(value);
                (acc, env) = (sv, ev);
            }
        }
    }
    // `expand_with_do/5`: `do`, from the clauses' variables, whose unused
    // ones warn.
    let Some(body) = take(&mut opts, "do") else {
        return file_error(meta, worded("missing_option", missing("with", &["do"])));
    };
    let (body, s_do, e_do) = expand(&body, acc, env)?;
    let mut s = merge_and_check_unused_vars(s_do, before, &e_do);
    let mut options = vec![pair("do", body)];
    // `expand_with_else/5`: the `else` clauses, from the variables before
    // `with`; they never match when every clause binds a variable alone.
    if let Some(clauses) = take(&mut opts, "else") {
        if !has_match {
            let message = "\"else\" clauses will never match because all patterns in \"with\" will always match";
            file_warn_in_file(meta, &e, Reason::UnmatchableElseInWith, message.to_owned());
        }
        let at = Where::of("with", meta, "else");
        let (clauses, next) = expand_clauses(meta, Left::OneHead, at, &clauses, s, &e)?;
        options.push(pair("else", clauses));
        s = next;
    }
    if let Some((key, _)) = opts.first() {
        return file_error(meta, worded("unexpected_option", unexpected("with", key)));
    }
    expanded.push(Term::list(options));
    Ok(versioned("with", meta, expanded, s, e))
}

/// A construct's options, `(key, value)` in the order written.
type Options = Vec<(String, Term)>;

/// `elixir_utils:split_opts/1`: the expressions, and the options of the
/// last argument when it is a list, joined to the one before it when that
/// is a list too.
fn split_opts(args: &[Term]) -> Expanded<(&[Term], Options)> {
    let Some((outer, rest)) = args.split_last().filter(|(last, _)| is_list(last)) else {
        return Ok((args, Vec::new()));
    };
    match rest.split_last().filter(|(last, _)| is_list(last)) {
        Some((inner, inner_rest)) => {
            let mut options = keywords(inner)?;
            options.extend(keywords(outer)?);
            Ok((inner_rest, options))
        }
        None => Ok((rest, keywords(outer)?)),
    }
}

fn is_list(term: &Term) -> bool {
    matches!(term, Term::List { .. })
}

/// A proper list of `{atom, value}` pairs as pairs; anything else stops.
fn keywords(term: &Term) -> Expanded<Options> {
    let Some(items) = list(term) else {
        return unsupported("with options that are not a proper list");
    };
    items
        .iter()
        .map(|item| match item {
            Term::Tuple(pair) if pair.len() == 2 => match &pair[0] {
                Term::Atom(key) => Ok((key.clone(), pair[1].clone())),
                _ => unsupported("a with option whose key is not an atom"),
            },
            _ => unsupported("a with option that is not a pair"),
        })
        .collect()
}

/// `lists:keytake/3`: the first option under `key`, taken out.
fn take(options: &mut Options, key: &str) -> Option<Term> {
    let at = options.iter().position(|(name, _)| name == key)?;
    Some(options.remove(at).1)
}

/// `{Var, _, Ctx}` with both atoms: a pattern that always matches.
fn is_var(term: &Term) -> bool {
    matches!(triple(term), Some((Term::Atom(_), _, Term::Atom(_))))
}

fn pair(key: &str, value: Term) -> Term {
    Term::tuple(vec![Term::atom(key), value])
}
