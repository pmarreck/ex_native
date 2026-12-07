// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_parser.yrl (decision 0013).

//! The metadata helpers of Elixir's grammar, adapted: positions, newline
//! counts, closing tokens, the end of an expression, delimiters. Columns
//! appear only with the `columns` option; most other entries only with
//! `token_metadata`.

use super::Context;
use super::terms::{el, is_atom, is_list, kv, location, small};
use crate::term::Term;

impl Context {
    /// `meta_from_location/1`: the line, and the column with `columns`.
    pub(super) fn meta_from_location(&self, location: &Term) -> Vec<Term> {
        let mut meta = vec![kv("line", el(location, 0).clone())];
        if self.columns {
            meta.push(kv("column", el(location, 1).clone()));
        }
        meta
    }

    pub(super) fn meta_from_token(&self, token: &Term) -> Vec<Term> {
        self.meta_from_location(location(token))
    }

    pub(super) fn do_end_meta(&self, do_token: &Term, end: &Term) -> Vec<Term> {
        match self.token_metadata {
            true => vec![
                kv("do", Term::list(self.meta_from_token(do_token))),
                kv("end", Term::list(self.meta_from_token(end))),
            ],
            false => vec![],
        }
    }

    pub(super) fn meta_from_token_with_closing(&self, begin: &Term, end: &Term) -> Vec<Term> {
        let meta = self.meta_from_token(begin);
        match self.token_metadata {
            true => prepend(kv("closing", Term::list(self.meta_from_token(end))), meta),
            false => meta,
        }
    }

    /// `newlines_pair/2`: the newlines after an opening token and its
    /// closing token, with `token_metadata`.
    pub(super) fn newlines_pair(&self, left: &Term, right: &Term) -> Vec<Term> {
        match self.token_metadata {
            true => newlines(
                location(left),
                vec![kv("closing", Term::list(self.meta_from_token(right)))],
            ),
            false => vec![],
        }
    }

    pub(super) fn newlines_op(&self, location: &Term) -> Vec<Term> {
        match self.token_metadata {
            true => newlines(location, vec![]),
            false => vec![],
        }
    }

    /// `annotate_eoe/2`: the end of the expression at the head of a
    /// reversed list of expressions, or of the body of its clause.
    pub(super) fn annotate_eoe(&self, token: &Term, stack: Term) -> Term {
        if !self.token_metadata {
            return stack;
        }
        let Term::List {
            mut items,
            tail: None,
        } = stack
        else {
            return stack;
        };
        let end = kv(
            "end_of_expression",
            Term::list(self.end_of_expression(location(token))),
        );
        if let Some(Term::Tuple(head)) = items.first_mut() {
            if head.len() == 3 && is_atom(&head[0], "->") {
                if let Term::List { items: args, .. } = &mut head[2]
                    && args.len() == 2
                    && let Term::Tuple(right) = &mut args[1]
                    && right.len() == 3
                    && is_list(&right[1])
                {
                    annotate(&mut right[1], end);
                }
            } else if head.len() == 3 && is_list(&head[1]) {
                annotate(&mut head[1], end);
            }
        }
        Term::list(items)
    }

    fn end_of_expression(&self, location: &Term) -> Vec<Term> {
        let meta = self.meta_from_location(location);
        match el(location, 2) {
            count @ Term::Integer(_) => prepend(kv("newlines", count.clone()), meta),
            _ => meta,
        }
    }

    /// `parens_meta/1` of `{Open, Close}` or `{Open, Args, Close}`.
    pub(super) fn parens_meta(&self, parens: &Term) -> Vec<Term> {
        if !self.token_metadata {
            return vec![];
        }
        let parts = super::terms::elements(parens);
        let (open, close) = (&parts[0], &parts[parts.len() - 1]);
        let entry = prepend(
            kv("closing", Term::list(self.meta_from_token(close))),
            self.meta_from_token(open),
        );
        vec![kv("parens", Term::list(entry))]
    }

    pub(super) fn delimiter(&self, delimiter: &str) -> Vec<Term> {
        match self.token_metadata {
            true => vec![kv("delimiter", Term::binary(delimiter))],
            false => vec![],
        }
    }

    pub(super) fn atom_delimiter_meta(&self, token: &Term) -> Vec<Term> {
        match (self.token_metadata, small(el(location(token), 2))) {
            (true, Some(quote)) => vec![kv("delimiter", quote_binary(quote))],
            _ => vec![],
        }
    }

    pub(super) fn kw_identifier_meta(&self, token: &Term) -> Vec<Term> {
        let meta = vec![kv("format", Term::atom("keyword"))];
        match (self.token_metadata, small(el(location(token), 2))) {
            (true, Some(quote)) => prepend(kv("delimiter", quote_binary(quote)), meta),
            _ => meta,
        }
    }

    /// `with_assoc_meta/2`: the `=>` of a map key, on a node key.
    pub(super) fn with_assoc_meta(&self, left: Term, assoc: &Term) -> Term {
        match left {
            Term::Tuple(mut parts)
                if self.token_metadata && parts.len() == 3 && is_list(&parts[1]) =>
            {
                let entry = kv("assoc", Term::list(self.meta_from_token(assoc)));
                annotate(&mut parts[1], entry);
                Term::Tuple(parts)
            }
            other => other,
        }
    }
}

/// A one-byte binary of a quote character.
fn quote_binary(quote: i64) -> Term {
    Term::Binary(vec![quote as u8])
}

pub(super) fn prepend(entry: Term, mut meta: Vec<Term>) -> Vec<Term> {
    meta.insert(0, entry);
    meta
}

/// Puts `entry` at the front of the metadata list `meta`.
fn annotate(meta: &mut Term, entry: Term) {
    if let Term::List { items, .. } = meta {
        items.insert(0, entry);
    }
}

/// `newlines/2`: a positive newline count in a location, before `meta`.
pub(super) fn newlines(location: &Term, meta: Vec<Term>) -> Vec<Term> {
    match small(el(location, 2)) {
        Some(count) if count > 0 => prepend(kv("newlines", Term::int(count)), meta),
        _ => meta,
    }
}

/// `next_is_eol/2`: a token with the newline count of the `eol` after it.
pub(super) fn next_is_eol(token: Term, eol: &Term) -> Term {
    let count = el(location(eol), 2).clone();
    let Term::Tuple(mut parts) = token else {
        unreachable!()
    };
    let at = super::terms::elements(&parts[1]).to_vec();
    parts[1] = Term::tuple(vec![at[0].clone(), at[1].clone(), count]);
    Term::Tuple(parts)
}
