// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_expand.erl (expand_for/4 and its helpers) and
// lib/elixir/src/elixir_utils.erl (split_opts/1).

//! Comprehensions, `for`: generators and filters, then the body, with the
//! options `into`, `uniq` and `reduce`. A comprehension whose value is
//! used collects into a list unless it says otherwise, and Elixir writes
//! that `into: []` out; one in statement position does not.

use exnative_syntax::term::Term;

use crate::clauses::{Left, Where, expand_clauses, head};
use crate::expand::{Out, expand};
use crate::meta::{self, atom, list, triple};
use crate::quoted;
use crate::scope::assert_no_match_or_guard_scope;
use crate::state::{Env, ExState};
use crate::unused::{merge_and_check_unused_vars, reset_unused_vars};
use crate::warnings::{Reason, file_warn};
use crate::{Expanded, file_error, raise, worded};

/// `expand_for/4`: `for` with `args`, `returns` when its value is used.
pub fn expand_for(meta: &Term, args: &[Term], returns: bool, s: ExState, e: Env) -> Expanded<Out> {
    assert_no_match_or_guard_scope(meta, "for", &s, &e)?;
    let (cases, mut block) = split_opts(args);
    // `validate_opts/5`: a pair whose key is not one of for's options. What
    // is not a pair it leaves for the checks after.
    for item in &block {
        if let Term::Tuple(pair) = item
            && pair.len() == 2
            && !matches!(atom(&pair[0]), Some("do" | "into" | "uniq" | "reduce"))
        {
            let message = quoted::to_string(&pair[0])
                .map(|key| format!("unsupported option {key} given to for"));
            return file_error(meta, worded("unsupported_option", message));
        }
    }
    // `lists:keytake(do, 1, Block)`: the first do; the options are the rest.
    let is_do = |item: &Term| matches!(item, Term::Tuple(pair) if pair.len() == 2 && atom(&pair[0]) == Some("do"));
    let missing = || "missing :do option in \"for\"".to_owned();
    let Some(index) = block.iter().position(is_do) else {
        return file_error(meta, worded("missing_option", missing()));
    };
    let body = match block.remove(index) {
        Term::Tuple(pair) => pair[1].clone(),
        _ => return file_error(meta, worded("missing_option", missing())),
    };
    let opts = block;
    let (opts, so, eo) = expand(&Term::list(opts), reset_unused_vars(s.clone()), e.clone())?;
    let mut generators = Vec::with_capacity(cases.len());
    let (mut sc, mut ec) = (so, eo);
    for case in cases {
        let (case, next_s, next_e) = expand_generator(case, sc, ec)?;
        generators.push(case);
        (sc, ec) = (next_s, next_e);
    }
    if !generators.first().is_some_and(is_generator) {
        let message = "for comprehensions must start with a generator";
        return file_error(meta, worded("for_generator_start", message.to_owned()));
    }
    let (reduce, opts) = validate_options(meta, list(&opts).unwrap_or_default(), returns, &e)?;
    let (body, se, ee) = match (reduce, list(&body)) {
        (false, Some([first, ..])) if is_arrow(first) => {
            let message = "the do block was written using acc -> expr clauses but the :reduce option was not given";
            return file_error(
                meta,
                worded("for_without_reduce_bad_block", message.to_owned()),
            );
        }
        (false, _) => {
            let (body, se, ee) = expand(&body, sc, ec)?;
            (body, se, ee)
        }
        (true, Some(clauses)) if !clauses.is_empty() && clauses.iter().all(is_reduce_clause) => {
            let (body, se) = expand_clauses(meta, Left::Head, Where::function(), &body, sc, &ec)?;
            (body, se, ec)
        }
        (true, _) => {
            let message = "when using :reduce with comprehensions, the do block must be written using acc -> expr clauses, where each clause expects the accumulator as a single argument";
            return file_error(
                meta,
                worded("for_with_reduce_bad_block", message.to_owned()),
            );
        }
    };
    // The variables from before the comprehension, the counter from
    // after it.
    let mut sf = merge_and_check_unused_vars(se, s, &ee);
    let counter = sf.version;
    sf.version += 1;
    let mut options = vec![Term::tuple(vec![Term::atom("do"), body])];
    options.extend(opts);
    generators.push(Term::list(options));
    let meta = meta::prepend(meta, "version", Term::int(counter));
    Ok((
        Term::call(Term::atom("for"), meta, Term::list(generators)),
        sf,
        e,
    ))
}

/// `elixir_utils:split_opts/1`: the arguments before the options, and the
/// options, those of `opts, do: ...` and `opts do ... end` joined.
fn split_opts(args: &[Term]) -> (&[Term], Vec<Term>) {
    let Some((outer_opts, outer_cases)) = args.split_last() else {
        return (args, Vec::new());
    };
    let Some(outer) = list(outer_opts) else {
        return (args, Vec::new());
    };
    match outer_cases.split_last() {
        Some((inner_opts, inner_cases)) if list(inner_opts).is_some() => {
            let mut joined = list(inner_opts).unwrap_or_default().to_vec();
            joined.extend(outer.iter().cloned());
            (inner_cases, joined)
        }
        // `split_last([])` is `{[], []}`, whose empty options are a list.
        None => (outer_cases, outer.to_vec()),
        _ => (outer_cases, outer.to_vec()),
    }
}

/// `expand_for_generator/3`: `pattern <- enumerable`, whose enumerable
/// cannot read what it defines, or a filter.
fn expand_generator(case: &Term, s: ExState, e: Env) -> Expanded<Out> {
    match triple(case) {
        Some((Term::Atom(name), meta, args)) if name == "<-" => {
            let Some([left, right]) = list(args) else {
                return expand(case, s, e);
            };
            let before = s.clone();
            let (right, sr, er) = expand(right, s, e)?;
            let sm = sr.reset_read(&before);
            let (mut left, sl, el) = head(meta, std::slice::from_ref(left), sm, er)?;
            let left = left.remove(0);
            let generator = Term::call(
                Term::atom("<-"),
                meta.clone(),
                Term::list(vec![left, right]),
            );
            Ok((generator, sl, el))
        }
        Some((Term::Atom(name), meta, args))
            if name == "<<>>"
                && let Some((last, prefix)) = list(args).and_then(<[_]>::split_last)
                && let Some((op, arrow, pair)) = triple(last)
                && atom(op) == Some("<-")
                && let Some([last, input]) = list(pair) =>
        {
            // In <<a, b <- input>> only b is on the arrow's left.
            // The expanded arrow has the entire bitstring as its pattern.
            let mut segments = prefix.to_vec();
            segments.push(last.clone());
            let before = s.clone();
            let (input, state, e) = expand(input, s, e)?;
            let state = state.reset_read(&before);
            let (pattern, state, e) = crate::clauses::match_with(
                |args, s, e| crate::bitstrings::expand_bitstring(meta, args, true, s, e),
                arrow,
                segments.as_slice(),
                || {
                    Term::call(
                        Term::atom("<<>>"),
                        meta.clone(),
                        Term::list(segments.clone()),
                    )
                },
                state.clone(),
                &state,
                e,
            )?;
            let arrow = Term::call(
                Term::atom("<-"),
                arrow.clone(),
                Term::list(vec![pattern, input]),
            );
            let generator = Term::call(Term::atom("<<>>"), meta.clone(), Term::list(vec![arrow]));
            Ok((generator, state, e))
        }
        _ => expand(case, s, e),
    }
}

/// `assert_generator_start/3`: whether a comprehension begins with a
/// generator.
fn is_generator(case: &Term) -> bool {
    match triple(case) {
        Some((Term::Atom(name), _, args)) if name == "<-" => {
            list(args).is_some_and(|a| a.len() == 2)
        }
        Some((Term::Atom(name), _, args)) if name == "<<>>" => {
            matches!(list(args), Some([inner]) if is_generator(inner))
        }
        _ => false,
    }
}

fn is_arrow(term: &Term) -> bool {
    matches!(triple(term), Some((Term::Atom(name), _, _)) if name == "->")
}

/// A `reduce` clause takes one argument, guarded or not.
fn is_reduce_clause(clause: &Term) -> bool {
    let Some((Term::Atom(arrow), _, args)) = triple(clause) else {
        return false;
    };
    let Some([left, _]) = list(args) else {
        return false;
    };
    arrow == "->"
        && match list(left) {
            Some([when]) => match triple(when) {
                Some((Term::Atom(name), _, all)) if name == "when" => {
                    list(all).is_some_and(|a| a.len() == 2)
                }
                _ => true,
            },
            _ => false,
        }
}

/// `validate_for_options/8`: whether it reduces, and its options as Elixir
/// keeps them, `into: []` added when its value is used and nothing else
/// says where it goes, and `uniq: true` dropped where its value is not.
fn validate_options(
    meta: &Term,
    opts: &[Term],
    returns: bool,
    e: &Env,
) -> Expanded<(bool, Vec<Term>)> {
    let key = |item: &Term| match item {
        Term::Tuple(pair) if pair.len() == 2 => atom(&pair[0]).map(str::to_owned),
        _ => None,
    };
    let (mut into, mut uniq, mut reduce) = (false, None, false);
    let mut kept = Vec::new();
    for item in opts {
        match key(item).as_deref() {
            Some("into") => into = true,
            Some("uniq") => {
                match item {
                    Term::Tuple(pair) if matches!(atom(&pair[1]), Some("true" | "false")) => {
                        uniq = Some(atom(&pair[1]) == Some("true"))
                    }
                    _ => {
                        let value = match item {
                            Term::Tuple(pair) => quoted::to_string(&pair[1]),
                            _ => None,
                        };
                        let message = value.map(|value| {
                        format!(":uniq option for comprehensions only accepts a boolean, got: {value}")
                    });
                        return file_error(meta, worded("for_invalid_uniq", message));
                    }
                }
            }
            Some("reduce") => reduce = true,
            // `validate_for_options/8` has no clause for anything else, a
            // second do or what is not a pair, and Elixir's compilation
            // crashes on it.
            _ => return raise("Elixir.FunctionClauseError"),
        }
        kept.push(item.clone());
    }
    if reduce && (into || uniq.is_some()) {
        let message = "cannot use :reduce alongside :into/:uniq in comprehension";
        return file_error(
            meta,
            worded("for_conflicting_reduce_into_uniq", message.to_owned()),
        );
    }
    if !into && !reduce && returns {
        kept.push(Term::tuple(vec![Term::atom("into"), Term::list(vec![])]));
    } else if !into && !reduce && !returns && uniq == Some(true) {
        // Elixir warns that uniq has no effect, and drops it.
        let message =
            "the :uniq option has no effect since the result of the for comprehension is not used";
        file_warn(meta, e, Reason::ForWithUnusedUniq, message.to_owned());
        if let Some(at) = kept
            .iter()
            .position(|item| key(item).as_deref() == Some("uniq"))
        {
            kept.remove(at);
        }
    }
    Ok((reduce, kept))
}
