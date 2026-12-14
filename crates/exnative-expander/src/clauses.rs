// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_clauses.erl.

//! Patterns and clauses: the left side of `=`, the matches it nests, the
//! heads and guards of clauses, lists of `->` clauses, and the clauses of a
//! definition.

use exnative_syntax::term::{Integer, Term};

use crate::expand::{Out, expand, expand_args};
use crate::meta::{self, atom, list, triple};
use crate::quoted;
use crate::state::{Context, Env, ExState, Prematch, Vars, merge_vars};
use crate::unused::{check_unused_vars, merge_and_check_unused_vars, reset_unused_vars};
use crate::warnings::{self, Reason, file_warn_in_file};
use crate::{Expanded, file_error, unsupported, worded};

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
    mut after: ExState,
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
        stacktrace: before.stacktrace,
        unused: std::mem::take(&mut after.unused),
    };
    let (expr, se, ee) = fun(expr, call_s, e.with_context(Context::Match))?;
    let end_s = ExState {
        prematch: before.prematch.clone(),
        read: se.read,
        write: se.write,
        version: se.version,
        stacktrace: after.stacktrace,
        unused: se.unused,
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
        return guarded_head(when_meta, args, condition, s, e);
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

/// `guarded_head/6`: arguments as a pattern, then their guard.
fn guarded_head(
    when_meta: &Term,
    args: &[Term],
    condition: &Term,
    s: ExState,
    e: Env,
) -> Expanded<(Vec<Term>, ExState, Env)> {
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
    Ok((vec![when], sg, eg.with_context(Context::None)))
}

/// `expand_catch/4`: `kind, value` or `value`, whose kind is `:throw`,
/// guarded or not.
fn catch_head(
    arrow_meta: &Term,
    left: &[Term],
    s: ExState,
    e: Env,
) -> Expanded<(Vec<Term>, ExState, Env)> {
    let throw = Term::atom("throw");
    if let [when] = left
        && let Some((Term::Atom(name), when_meta, all)) = triple(when)
        && name == "when"
        && let Some(all) = list(all)
    {
        return match all {
            [kind, value, condition] => {
                guarded_head(when_meta, &[kind.clone(), value.clone()], condition, s, e)
            }
            [value, condition] => guarded_head(when_meta, &[throw, value.clone()], condition, s, e),
            [_, _, _, _, ..] => {
                let message = try_clause_arity(arrow_meta, "catch", "one or two args");
                file_error(
                    arrow_meta,
                    worded("wrong_number_of_args_for_clause", message),
                )
            }
            _ => head(&[throw, when.clone()], s, e),
        };
    }
    match left {
        [value] => head(&[throw, value.clone()], s, e),
        [_, _] => head(left, s, e),
        _ => {
            let message = try_clause_arity(arrow_meta, "catch", "one or two args");
            file_error(
                arrow_meta,
                worded("wrong_number_of_args_for_clause", message),
            )
        }
    }
}

/// `expand_rescue/3`: what a `rescue` clause matches: a variable, an
/// exception alias or list of them, or `var in aliases`, written as Elixir
/// normalizes it, `_ in [Alias]` for a bare alias.
fn rescue_head(
    arrow_meta: &Term,
    original: &Term,
    arg: &Term,
    s: ExState,
    e: Env,
) -> Expanded<Out> {
    let invalid = || {
        quoted::to_string(original).map(|got| {
            format!(
                "invalid \"rescue\" clause. The clause should match on an alias, a variable or be in the \"var in [alias]\" format. Got: {got}"
            )
        })
    };
    let underscore_in = |right: &Term, e: &Env| {
        let module = e
            .module
            .as_deref()
            .map_or_else(|| Term::atom("nil"), Term::atom);
        let underscore = Term::call(Term::atom("_"), Term::list(vec![]), module);
        Term::call(
            Term::atom("in"),
            Term::list(vec![]),
            Term::list(vec![underscore, right.clone()]),
        )
    };
    match triple(arg) {
        Some((Term::Atom(_), meta, Term::Atom(_))) => {
            let before = s.clone();
            match_pattern(meta, arg, s, &before, e)
        }
        Some((Term::Atom(name), _, parts))
            if name == "__aliases__" && list(parts).is_some_and(|p| !p.is_empty()) =>
        {
            let normalized = underscore_in(arg, &e);
            rescue_head(arrow_meta, original, &normalized, s, e)
        }
        Some((Term::Atom(name), meta, args))
            if name == "in" && list(args).is_some_and(|a| a.len() == 2) =>
        {
            let args = list(args).unwrap_or_default();
            let (left, right) = (&args[0], &args[1]);
            if let (
                Some((Term::Atom(_), var_meta, Term::Atom(_))),
                Some((Term::Atom(u), _, Term::Atom(_))),
            ) = (triple(left), triple(right))
                && u == "_"
            {
                let before = s.clone();
                return match_pattern(var_meta, left, s, &before, e);
            }
            let before = s.clone();
            let (left, sl, el) = match_pattern(meta, left, s, &before, e)?;
            let (right, sr, er) = expand(right, sl, el)?;
            if !matches!(triple(&left), Some((Term::Atom(_), _, Term::Atom(_)))) {
                return file_error(arrow_meta, worded("invalid_rescue_clause", invalid()));
            }
            let normalized = match &right {
                Term::Atom(_) => Term::list(vec![right.clone()]),
                Term::List { items, tail: None }
                    if items.iter().all(|item| matches!(item, Term::Atom(_))) =>
                {
                    right.clone()
                }
                _ => return file_error(arrow_meta, worded("invalid_rescue_clause", invalid())),
            };
            let node = Term::call(
                Term::atom("in"),
                meta.clone(),
                Term::list(vec![left, normalized]),
            );
            Ok((node, sr, er))
        }
        Some(_) => unsupported("a rescue clause a macro may expand"),
        None => {
            let normalized = underscore_in(arg, &e);
            rescue_head(arrow_meta, original, &normalized, s, e)
        }
    }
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
    /// `expand_catch/4`.
    Catch,
    /// `expand_rescue/4`: one argument.
    Rescue,
}

/// Where clauses are, as Elixir's messages name them: the construct
/// (`case`), the kind `origin/2` gives it (the definition's, for the
/// `try` of a function body that rescues), and the key; `None` for the
/// clauses of `fn` and of `for`'s reduce, whose shape Elixir does not word.
#[derive(Clone, Copy)]
pub struct Where<'a> {
    pub construct: &'a str,
    pub kind: &'a str,
    pub key: Option<&'a str>,
}

impl<'a> Where<'a> {
    /// The clauses under `key` of `construct`, whose metadata is `meta`.
    pub fn of(construct: &'a str, meta: &'a Term, key: &'a str) -> Self {
        Self {
            construct,
            kind: origin(meta, construct),
            key: Some(key),
        }
    }

    /// The clauses of `fn` and of `for`'s reduce.
    pub fn function() -> Self {
        Self {
            construct: "fn",
            kind: "fn",
            key: None,
        }
    }

    /// The message of `{bad_or_missing_clauses, {Kind, Key}}`.
    fn bad_or_missing(&self) -> Option<String> {
        let key = self.key?;
        let kind = self.kind;
        Some(format!(
            "invalid \"{key}\" block in \"{kind}\", it expects \"pattern -> expr\" clauses"
        ))
    }

    /// The message of `{wrong_number_of_args_for_clause, Expected, Kind,
    /// Key}`, the kind the construct's own name.
    fn wrong_number(&self, expected: &str) -> Option<String> {
        let key = self.key?;
        let construct = self.construct;
        Some(format!(
            "expected {expected} for \"{key}\" clauses (->) in \"{construct}\""
        ))
    }
}

/// The message of a `catch` or `rescue` clause of the wrong arity, whose
/// kind is `origin/2` of the clause's own metadata.
fn try_clause_arity(arrow_meta: &Term, key: &str, expected: &str) -> Option<String> {
    let kind = origin(arrow_meta, "try");
    Some(format!(
        "expected {expected} for \"{key}\" clauses (->) in \"{kind}\""
    ))
}

/// `origin/2`: the kind of the definition `meta` is the body of, or
/// `default`.
pub fn origin<'a>(meta: &'a Term, default: &'a str) -> &'a str {
    match meta::get(meta, "definition") {
        Some(Term::Atom(kind)) => kind,
        _ => default,
    }
}

/// `elixir_clauses:clause/6`: `left -> right`. An error in a clause's head
/// is placed at its arrow; one in the clause's shape, at the construct.
fn clause(
    meta: &Term,
    left_kind: Left,
    at: Where,
    clause: &Term,
    s: ExState,
    e: Env,
) -> Expanded<Out> {
    let Some((Term::Atom(arrow), arrow_meta, args)) = triple(clause) else {
        return file_error(meta, worded("bad_or_missing_clauses", at.bad_or_missing()));
    };
    let Some([left, right]) = list(args).filter(|_| arrow == "->") else {
        return file_error(meta, worded("bad_or_missing_clauses", at.bad_or_missing()));
    };
    let Some(left) = list(left) else {
        return file_error(meta, worded("bad_or_missing_clauses", at.bad_or_missing()));
    };
    let (left, sl, el) = match (left_kind, left) {
        (Left::OneHead, [when]) if is_when_of_more_than_one(when) => {
            let message = at.wrong_number("one argument");
            return file_error(
                arrow_meta,
                worded("wrong_number_of_args_for_clause", message),
            );
        }
        (Left::OneHead, [_]) | (Left::Head, _) => head(left, s, e)?,
        (Left::OneExpression, [_]) => expand_args(left, s, e)?,
        (Left::Catch, _) => catch_head(arrow_meta, left, s, e)?,
        (Left::Rescue, [arg]) => {
            let (arg, sa, ea) = rescue_head(arrow_meta, arg, arg, s, e)?;
            (vec![arg], sa, ea)
        }
        (Left::Rescue, _) => {
            let message = try_clause_arity(arrow_meta, "rescue", "one argument");
            return file_error(
                arrow_meta,
                worded("wrong_number_of_args_for_clause", message),
            );
        }
        _ => {
            let message = at.wrong_number("one argument");
            return file_error(
                arrow_meta,
                worded("wrong_number_of_args_for_clause", message),
            );
        }
    };
    let (right, sr, er) = expand(right, sl, el)?;
    let arrow = Term::call(
        Term::atom("->"),
        arrow_meta.clone(),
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
    meta: &Term,
    left: Left,
    at: Where,
    clauses: &Term,
    mut s: ExState,
    e: &Env,
) -> Expanded<(Term, ExState)> {
    let Some(clauses) = list(clauses).filter(|clauses| !clauses.is_empty()) else {
        return file_error(meta, worded("bad_or_missing_clauses", at.bad_or_missing()));
    };
    let mut expanded = Vec::with_capacity(clauses.len());
    for item in clauses {
        let reset = reset_unused_vars(s.clone());
        let (item, sc, ec) = clause(meta, left, at, item, reset, e.clone())?;
        expanded.push(item);
        s = merge_and_check_unused_vars(sc, s, &ec);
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
    let (body, sb, eb) = expand(body, sg, eg.with_context(Context::None))?;
    check_unused_vars(&sb, &eb);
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
