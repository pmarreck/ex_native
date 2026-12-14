// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_clauses.erl (guard/3 and warn_zero_length_guard/2).

//! A clause head's guard: its `when` alternatives expanded in a guard's
//! context, each warned of when it compares a list's length with 0.

use exnative_syntax::term::{Integer, Term};

use crate::Expanded;
use crate::expand::{Out, expand};
use crate::meta::{list, triple};
use crate::quoted;
use crate::state::{Env, ExState};
use crate::warnings::{self, Reason, file_warn_in_file};

/// `elixir_clauses:guard/3`: a guard, `when` joining alternatives.
pub(crate) fn guard(term: &Term, s: ExState, e: Env) -> Expanded<Out> {
    if let Some((Term::Atom(name), meta, args)) = triple(term)
        && name == "when"
        && let Some([left, right]) = list(args)
    {
        let (left, sl, el) = guard(left, s, e)?;
        let (right, sr, er) = guard(right, sl, el)?;
        let when = Term::call(
            Term::atom("when"),
            meta.clone(),
            Term::list(vec![left, right]),
        );
        return Ok((when, sr, er));
    }
    let (guard, sg, eg) = expand(term, s, e)?;
    warn_zero_length_guard(&guard, &eg);
    Ok((guard, sg, eg))
}

/// `warn_zero_length_guard/2`: an expanded guard that compares a list's
/// `length/1` with `0` by `==` or `>`, warned of with the file alone at the
/// comparison; `and` and `or` are looked through. A definition's guards
/// come as a list, which never matches.
fn warn_zero_length_guard(guard: &Term, e: &Env) {
    let Some((callee, meta, args)) = triple(guard) else {
        return;
    };
    let args = list(args).unwrap_or_default();
    if let (Term::Atom(op), [left, right]) = (callee, args)
        && matches!(op.as_str(), "and" | "or")
    {
        warn_zero_length_guard(left, e);
        warn_zero_length_guard(right, e);
        return;
    }
    let (Some(op), [length, Term::Integer(Integer::Small(0))]) = (erlang_call(callee), args) else {
        return;
    };
    let Some((length_callee, _, length_args)) = triple(length) else {
        return;
    };
    let (Some("length"), Some([arg])) = (erlang_call(length_callee), list(length_args)) else {
        return;
    };
    let (reason, message) = match (op, quoted::to_string(arg)) {
        ("==", Some(arg)) => (
            Reason::ZeroListLengthInGuard,
            format!(
                "do not use \"length({arg}) == 0\" to check if a list is empty since length always traverses the whole list. Prefer to pattern match on an empty list or use \"{arg} == []\" as a guard"
            ),
        ),
        (">", Some(arg)) => (
            Reason::PositiveListLengthInGuard,
            format!(
                "do not use \"length({arg}) > 0\" to check if a list is not empty since length always traverses the whole list. Prefer to pattern match on a non-empty list, such as [_ | _], or use \"{arg} != []\" as a guard"
            ),
        ),
        ("==" | ">", None) => {
            return warnings::unsupported(
                e,
                "a warning whose message the expander cannot word yet",
            );
        }
        _ => return,
    };
    file_warn_in_file(meta, e, reason, message);
}

/// The function of a remote call to `:erlang`, `{:., _, [:erlang, name]}`.
fn erlang_call(callee: &Term) -> Option<&str> {
    match triple(callee) {
        Some((Term::Atom(dot), _, args)) if dot == "." => match list(args)? {
            [Term::Atom(module), Term::Atom(name)] if module == "erlang" => Some(name),
            _ => None,
        },
        _ => None,
    }
}
