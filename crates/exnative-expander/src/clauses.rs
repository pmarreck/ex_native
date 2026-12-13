// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_clauses.erl.

//! Patterns and clauses: the left side of `=`, the matches it nests, the
//! heads and guards of clauses, lists of `->` clauses, and the clauses of a
//! definition.

use exnative_syntax::term::Term;

use crate::expand::{Out, expand, expand_args};
use crate::meta::{atom, list, triple};
use crate::state::{Context, Env, ExState, Prematch, Vars, merge_vars};
use crate::{Expanded, error};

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
    match_with(expand, expr, after, before, e)
}

/// `elixir_clauses:match/6`: `fun` expands `expr` in a match.
fn match_with<T: ?Sized, R>(
    fun: impl FnOnce(&T, ExState, Env) -> Expanded<(R, ExState, Env)>,
    expr: &T,
    after: ExState,
    before: &ExState,
    e: Env,
) -> Expanded<(R, ExState, Env)> {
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
    let (expr, se, ee) = fun(expr, call_s, e.with_context(Context::Match))?;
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

/// `elixir_clauses:head/4`: the arguments of a clause as a pattern, and
/// its guard after `when`.
pub fn head(args: &[Term], s: ExState, e: Env) -> Expanded<(Vec<Term>, ExState, Env)> {
    if let [when] = args
        && let Some((Term::Atom(name), when_meta, all)) = triple(when)
        && name == "when"
        && let Some(all) = list(all)
        && let Some((condition, args)) = all.split_last()
    {
        let before = s.clone();
        let (args, sa, ea) = match_with(
            |args: &[Term], s, e| expand_args(args, s, e),
            args,
            s,
            &before,
            e,
        )?;
        let (condition, sg, eg) = guard(condition, sa, ea.with_context(Context::Guard))?;
        let mut all = args;
        all.push(condition);
        let when = Term::call(Term::atom("when"), when_meta.clone(), Term::list(all));
        return Ok((vec![when], sg, eg.with_context(Context::None)));
    }
    let before = s.clone();
    match_with(
        |args: &[Term], s, e| expand_args(args, s, e),
        args,
        s,
        &before,
        e,
    )
}

/// `elixir_clauses:guard/3`: a guard, `when` joining alternatives.
fn guard(term: &Term, s: ExState, e: Env) -> Expanded<Out> {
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
    expand(term, s, e)
}

/// How the left side of a `->` clause expands: as a head, a pattern with
/// its guard, or as plain arguments, as `cond`'s conditions do.
#[derive(Clone, Copy)]
pub enum Left {
    /// `expand_head/2`: exactly one argument, matched.
    OneHead,
    /// `elixir_clauses:head/4` over any number of arguments, as `fn`'s.
    Head,
    /// `expand_one/4` with `elixir_expand:expand_args/3`: one argument,
    /// expanded as an expression.
    OneExpression,
}

/// `elixir_clauses:clause/6`: `left -> right`.
fn clause(left_kind: Left, clause: &Term, s: ExState, e: Env) -> Expanded<Out> {
    let Some((Term::Atom(arrow), meta, args)) = triple(clause) else {
        return error("bad_or_missing_clauses");
    };
    let Some([left, right]) = list(args).filter(|_| arrow == "->") else {
        return error("bad_or_missing_clauses");
    };
    let Some(left) = list(left) else {
        return error("bad_or_missing_clauses");
    };
    let (left, sl, el) = match (left_kind, left) {
        (Left::OneHead, [when]) if is_when_of_more_than_one(when) => {
            return error("wrong_number_of_args_for_clause");
        }
        (Left::OneHead, [_]) | (Left::Head, _) => head(left, s, e)?,
        (Left::OneExpression, [_]) => expand_args(left, s, e)?,
        _ => return error("wrong_number_of_args_for_clause"),
    };
    let (right, sr, er) = expand(right, sl, el)?;
    let arrow = Term::call(
        Term::atom("->"),
        meta.clone(),
        Term::list(vec![Term::list(left), right]),
    );
    Ok((arrow, sr, er))
}

/// `[{'when', _, [_, _, _ | _]}]`: a guarded head of two arguments or more.
fn is_when_of_more_than_one(when: &Term) -> bool {
    matches!(triple(when), Some((Term::Atom(name), _, args)) if name == "when" && list(args).is_some_and(|a| a.len() >= 3))
}

/// `expand_clauses/6`: the `->` clauses under one key, each expanded from
/// the variables before the construct, which none of them leaves behind;
/// the version counter keeps counting across them.
pub fn expand_clauses(
    left: Left,
    clauses: &Term,
    mut s: ExState,
    e: &Env,
) -> Expanded<(Term, ExState)> {
    let Some(clauses) = list(clauses).filter(|clauses| !clauses.is_empty()) else {
        return error("bad_or_missing_clauses");
    };
    let mut expanded = Vec::with_capacity(clauses.len());
    for item in clauses {
        let (item, sc, _) = clause(left, item, s.clone(), e.clone())?;
        expanded.push(item);
        // `elixir_env:merge_and_check_unused_vars/3`: the clause's state
        // with the variables from before it.
        s = ExState {
            read: s.read,
            write: s.write,
            ..sc
        };
    }
    Ok((Term::list(expanded), s))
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
