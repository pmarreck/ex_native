// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_parser.yrl (decision 0013).

//! Clauses (`->`), blocks and anonymous functions, and the errors the
//! grammar's actions report, adapted from Elixir's grammar. A list of
//! clauses arrives reversed, as the grammar collects it.

use super::messages;
use super::terms::{append, el, into_items, is_atom, is_empty_list, items, location, node};
use super::{Context, Failure};
use crate::term::Term;

enum Shape {
    Stab,
    Block,
}

/// `check_stab/2` over reversed clauses: all clauses, or all expressions;
/// an expression before the first clause is an error at the clause after
/// it.
fn check_stab(stab: &[Term]) -> Result<Shape, Failure> {
    let is_clause = |t: &Term| {
        matches!(t, Term::Tuple(p) if p.len() == 3 && is_atom(&p[0], "->")
            && matches!(&p[2], Term::List { items, tail: None } if items.len() == 2))
    };
    let mut seen: Option<&Term> = None;
    for (i, term) in stab.iter().enumerate() {
        let last = i + 1 == stab.len();
        if last {
            return match (is_clause(term), seen) {
                (true, _) => Ok(Shape::Stab),
                (false, None) => Ok(Shape::Block),
                (false, Some(meta)) => Err(messages::with_meta(
                    meta,
                    messages::text(messages::INVALID_STAB),
                    "'->'",
                )),
            };
        }
        if is_clause(term) {
            seen = Some(el(term, 1));
        }
    }
    Ok(Shape::Block)
}

/// `collect_stab/3`: each clause with the expressions after it as a block.
fn collect_stab(ctx: &Context, stab: Vec<Term>) -> Term {
    let (mut exprs, mut stabs) = (Vec::new(), Vec::new());
    for term in stab {
        match term {
            Term::Tuple(parts) if parts.len() == 3 && is_atom(&parts[0], "->") => {
                let [op, meta, args]: [Term; 3] = parts.try_into().unwrap();
                let [left, right]: [Term; 2] = into_items(args).try_into().unwrap();
                let mut body = vec![right];
                body.append(&mut exprs);
                let block = ctx.build_block(Term::list(body), vec![]);
                stabs.insert(0, node(op, into_items(meta), Term::list(vec![left, block])));
            }
            other => exprs.insert(0, other),
        }
    }
    Term::list(stabs)
}

impl Context {
    pub(super) fn build_stab(&self, stab: Term, block_meta: Vec<Term>) -> Result<Term, Failure> {
        let list = into_items(stab);
        match check_stab(&list)? {
            Shape::Block => {
                let mut reversed = list;
                reversed.reverse();
                Ok(self.build_block(Term::list(reversed), block_meta))
            }
            Shape::Stab => Ok(collect_stab(self, list)),
        }
    }

    pub(super) fn build_paren_stab(
        &self,
        before: &Term,
        stab: Term,
        after: &Term,
    ) -> Result<Term, Failure> {
        let list = into_items(stab);
        if let [Term::Tuple(p)] = list.as_slice()
            && p.len() == 3
            && (is_atom(&p[0], "not") || is_atom(&p[0], "!"))
            && matches!(&p[2], Term::List { items, tail: None } if items.len() == 1)
        {
            return Ok(node(Term::atom("__block__"), vec![], Term::list(list)));
        }
        match check_stab(&list)? {
            Shape::Block => {
                let mut reversed = list;
                reversed.reverse();
                Ok(self.build_block(
                    Term::list(reversed),
                    self.meta_from_token_with_closing(before, after),
                ))
            }
            Shape::Stab => Ok(collect_stab(self, list)),
        }
    }

    pub(super) fn build_fn(
        &self,
        fn_token: &Term,
        stab: Term,
        end: &Term,
    ) -> Result<Term, Failure> {
        let list = into_items(stab);
        match check_stab(&list)? {
            Shape::Stab => {
                let mut meta = self.newlines_op(location(fn_token));
                meta.extend(self.meta_from_token_with_closing(fn_token, end));
                Ok(node(Term::atom("fn"), meta, collect_stab(self, list)))
            }
            Shape::Block => Err(messages::at(
                location(fn_token),
                messages::text(messages::FN_WITHOUT_CLAUSES),
                "'fn'",
            )),
        }
    }
}

/// `unwrap_splice/1`: `(unquote_splicing(...)) -> ...` passes its
/// arguments, not a block.
pub(super) fn unwrap_splice(args: Term) -> Term {
    if let [Term::Tuple(p)] = items(&args)
        && p.len() == 3
        && is_atom(&p[0], "__block__")
        && let [Term::Tuple(s)] = items(&p[2])
        && s.len() == 3
        && is_atom(&s[0], "unquote_splicing")
    {
        return p[2].clone();
    }
    args
}

/// `unwrap_when/1`: `a, b when c` is one `when` over all arguments.
pub(super) fn unwrap_when(args: Term) -> Term {
    let mut list = into_items(args);
    if let Some(Term::Tuple(last)) = list.last()
        && last.len() == 3
        && is_atom(&last[0], "when")
        && items(&last[2]).len() == 2
    {
        let Some(Term::Tuple(last)) = list.pop() else {
            unreachable!()
        };
        let [op, meta, args]: [Term; 3] = last.try_into().unwrap();
        let args = append(Term::list(list), args);
        return Term::list(vec![node(op, into_items(meta), args)]);
    }
    Term::list(list)
}

/// `maybe_bad_keyword_*_follow_up/3`: an expression after keywords is an
/// error at the comma, with the call's or the data's `message`, but for the
/// cursor of code completion, the call `__cursor__()`: the variable
/// `__cursor__`, whose arguments are `nil`, is an error like any other.
pub(super) fn keyword_follow_up(
    comma: &Term,
    keywords: Term,
    expr: Term,
    message: &str,
) -> Result<Term, Failure> {
    match &expr {
        Term::Tuple(p) if p.len() == 3 && is_atom(&p[0], "__cursor__") && is_empty_list(&p[2]) => {
            let mut list = into_items(keywords);
            list.insert(0, expr);
            list.reverse();
            Ok(Term::list(list))
        }
        _ => Err(messages::at(
            location(comma),
            messages::text(message),
            "','",
        )),
    }
}
