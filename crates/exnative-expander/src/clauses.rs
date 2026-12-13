// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_clauses.erl.

//! Patterns and clauses: the left side of `=`, the matches it nests, and
//! the clauses of a definition with their guards.

use exnative_syntax::term::Term;

use crate::Expanded;
use crate::expand::{Out, expand, expand_args};
use crate::meta::{atom, list, triple};
use crate::state::{Context, Env, ExState, Prematch, Vars, merge_vars};

/// `elixir_clauses:match/6` with `fun elixir_expand:expand/3`: the pattern
/// `expr`, expanded after the right side left the state `after`, reading
/// the variables `before` had.
pub fn match_pattern(
    meta: &Term,
    expr: &Term,
    after: ExState,
    before: &ExState,
    e: Env,
) -> Expanded<Out> {
    let _ = meta;
    let context = e.context;
    let call_s = ExState {
        prematch: Prematch::Match {
            read: before.read.clone(),
            version: after.version,
        },
        read: after.read.clone(),
        write: after.write.clone(),
        version: after.version,
    };
    let (expr, se, ee) = expand(expr, call_s, e.with_context(Context::Match))?;
    let end_s = ExState {
        prematch: before.prematch.clone(),
        read: se.read,
        write: se.write,
        version: se.version,
    };
    Ok((expr, end_s, ee.with_context(context)))
}

/// `elixir_clauses:parallel_match/4`: `left = right` inside a pattern,
/// where each side matches the same value, each expanded on its own and
/// the variables they define gathered.
pub fn parallel_match(meta: &Term, expr: &Term, s: ExState, e: Env) -> Expanded<Out> {
    let write = s.write.clone();
    let mut matches = Vec::new();
    unpack_match(expr, meta, &mut matches);
    // Elixir folds over the matches from the left, collecting them in
    // reverse; the last one expanded is the innermost right side.
    let mut expanded = Vec::with_capacity(matches.len());
    let mut writes: Vec<Vars> = Vec::with_capacity(matches.len());
    let (mut si, mut ei) = (s, e);
    for (match_meta, node) in matches {
        let reset = ExState {
            write: Some(Vars::new()),
            ..si
        };
        let (node, sm, em) = expand(&node, reset, ei)?;
        writes.push(sm.write.clone().unwrap_or_default());
        expanded.push((match_meta, node));
        (si, ei) = (sm, em);
    }
    let (_, head) = expanded
        .pop()
        .unwrap_or_else(|| (meta.clone(), Term::atom("nil")));
    let pattern = expanded
        .into_iter()
        .rev()
        .fold(head, |acc, (match_meta, node)| {
            Term::call(Term::atom("="), match_meta, Term::list(vec![node, acc]))
        });
    // `store_cycles/3` merges the writes last expanded first, so that an
    // earlier one wins where two hold the same variable.
    let written = writes.iter().rev().fold(Vars::new(), |mut acc, w| {
        acc.extend(w.iter().map(|(var, &version)| (var.clone(), version)));
        acc
    });
    si.write = write.map(|upper| merge_vars(upper, &written));
    Ok((pattern, si, ei))
}

/// `unpack_match/4`: the sides of nested `=`, outermost left first, each
/// with the metadata of the `=` it was a side of.
fn unpack_match(node: &Term, meta: &Term, acc: &mut Vec<(Term, Term)>) {
    if let Some((Term::Atom(name), match_meta, args)) = triple(node)
        && name == "="
        && let Some([left, right]) = list(args)
    {
        if triple(left).is_some() && left == right {
            // Elixir warns of `x = x` and keeps one side.
            unpack_match(left, match_meta, acc);
            return;
        }
        unpack_match(left, match_meta, acc);
        unpack_match(right, match_meta, acc);
        return;
    }
    acc.push((meta.clone(), node.clone()));
}

/// `elixir_clauses:def/3`: a clause of a definition, its arguments a
/// pattern that starts afresh, its guards, then its body.
pub fn def(
    meta: &Term,
    args: &[Term],
    guards: &[Term],
    body: &Term,
    s: ExState,
    e: Env,
) -> Expanded<Term> {
    let s = ExState {
        prematch: Prematch::Match {
            read: Vars::new(),
            version: 0,
        },
        ..s
    };
    let (args, sa, ea) = expand_args(args, s, e.with_context(Context::Match))?;
    let sa = ExState {
        prematch: Prematch::None,
        ..sa
    };
    let (guards, sg, eg) = expand(
        &Term::list(guards.to_vec()),
        sa,
        ea.with_context(Context::Guard),
    )?;
    let (body, _, _) = expand(body, sg, eg.with_context(Context::None))?;
    Ok(Term::tuple(vec![
        meta.clone(),
        Term::list(args),
        guards,
        body,
    ]))
}

/// `elixir_utils:extract_guards/1`: a head without its `when` guards, and
/// the guards, one for each `when`.
pub fn extract_guards(call: &Term) -> (&Term, Vec<Term>) {
    match triple(call) {
        Some((name, _, args)) if atom(name) == Some("when") => match list(args) {
            Some([left, right]) => (left, or_guards(right)),
            _ => (call, Vec::new()),
        },
        _ => (call, Vec::new()),
    }
}

fn or_guards(term: &Term) -> Vec<Term> {
    match triple(term) {
        Some((name, _, args)) if atom(name) == Some("when") => match list(args) {
            Some([left, right]) => {
                let mut guards = vec![left.clone()];
                guards.extend(or_guards(right));
                guards
            }
            _ => vec![term.clone()],
        },
        _ => vec![term.clone()],
    }
}
