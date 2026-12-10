// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_parser.yrl (decision 0013).

//! The builders of Elixir's grammar, adapted: operators, containers,
//! blocks, aliases and dots, calls and access. Each takes the terms the
//! grammar's action passes and returns the quoted form its Erlang
//! counterpart returns.

use super::messages;
use super::meta::prepend;
use super::terms::{
    append, el, elements, into_items, is_atom, items, kv, location, nil, node, third,
};
use super::{Context, Failure};
use crate::term::Term;

impl Context {
    /// `build_op/2` of `{OpToken, Right}`.
    pub(super) fn build_op_pair(&self, left: Term, pair: Term) -> Result<Term, Failure> {
        let [op, right] = pair_of(pair);
        self.build_op(left, &op, right)
    }

    pub(super) fn build_op_with_meta(
        &self,
        left: Term,
        pair: Term,
        meta: Vec<Term>,
    ) -> Result<Term, Failure> {
        let built = self.build_op_pair(left, pair)?;
        let [op, op_meta, args] = triple(built);
        let mut all = meta;
        all.extend(into_items(op_meta));
        Ok(node(op, all, args))
    }

    /// `build_op/3`.
    pub(super) fn build_op(&self, left: Term, op: &Term, right: Term) -> Result<Term, Failure> {
        let parts = elements(op);
        let at = location(op);
        if is_atom(&parts[2], "//") {
            return match left {
                Term::Tuple(l)
                    if l.len() == 3
                        && is_atom(&l[0], "..")
                        && matches!(&l[2], Term::List { items, tail: None } if items.len() == 2) =>
                {
                    let [first, middle] = two(l[2].clone());
                    Ok(Term::tuple(vec![
                        Term::atom("..//"),
                        l[1].clone(),
                        Term::list(vec![first, middle, right]),
                    ]))
                }
                _ => Err(messages::at(
                    at,
                    messages::text(messages::RANGE_STEP),
                    "'//'",
                )),
            };
        }
        // `not a in b` and `!a in b`: the `in` goes under the unary
        // operator (deprecated by Elixir, still accepted).
        if parts.len() == 3
            && is_atom(&parts[2], "in")
            && let Term::Tuple(l) = &left
            && l.len() == 3
            && (is_atom(&l[0], "not") || is_atom(&l[0], "!"))
            && matches!(&l[2], Term::List { items, tail: None } if items.len() == 1)
        {
            self.warn_unary_in(&l[0], op);
            let inner = items(&l[2])[0].clone();
            let in_node = node(
                Term::atom("in"),
                self.meta_from_location(at),
                Term::list(vec![inner, right]),
            );
            return Ok(Term::tuple(vec![
                l[0].clone(),
                l[1].clone(),
                Term::list(vec![in_node]),
            ]));
        }
        if parts.len() == 4 {
            // `not in`: {in_op, NotLocation, 'not in', InLocation}.
            let mut not_meta = self.newlines_op(at);
            not_meta.extend(self.meta_from_location(at));
            let in_node = node(
                Term::atom("in"),
                self.meta_from_location(&parts[3]),
                Term::list(vec![left, right]),
            );
            return Ok(node(Term::atom("not"), not_meta, Term::list(vec![in_node])));
        }
        let mut meta = self.newlines_op(at);
        meta.extend(self.meta_from_location(at));
        Ok(node(parts[2].clone(), meta, Term::list(vec![left, right])))
    }

    /// `build_unary_op/2`.
    pub(super) fn build_unary_op(&self, op: &Term, expr: Term) -> Term {
        let at = location(op);
        if is_atom(third(op), "//") {
            let line = el(at, 0).clone();
            let column = super::terms::small(el(at, 1)).unwrap_or(0);
            let (mut outer, mut inner) = (vec![kv("line", line.clone())], vec![kv("line", line)]);
            if self.columns {
                outer.push(kv("column", Term::int(column + 1)));
                inner.push(kv("column", Term::int(column)));
            }
            let slash = node(Term::atom("/"), inner, nil());
            return node(Term::atom("/"), outer, Term::list(vec![slash, expr]));
        }
        node(
            third(op).clone(),
            self.meta_from_location(at),
            Term::list(vec![expr]),
        )
    }

    pub(super) fn build_nullary_op(&self, op: &Term) -> Term {
        node(
            third(op).clone(),
            self.meta_from_location(location(op)),
            Term::list(vec![]),
        )
    }

    pub(super) fn build_tuple(&self, left: &Term, args: Term, right: &Term) -> Term {
        let list = into_items(args);
        if list.len() == 2 {
            return Term::tuple(list);
        }
        let mut meta = self.newlines_pair(left, right);
        meta.extend(self.meta_from_token(left));
        node(Term::atom("{}"), meta, Term::list(list))
    }

    /// `build_bit/3` and `build_map/3`: `{Op, Newlines ++ Meta, Args}`.
    pub(super) fn build_container(&self, op: &str, left: &Term, args: Term, right: &Term) -> Term {
        let mut meta = self.newlines_pair(left, right);
        meta.extend(self.meta_from_token(left));
        node(Term::atom(op), meta, args)
    }

    /// `build_map_update/4` of `{Pipe, Struct, Map}`.
    pub(super) fn build_map_update(
        &self,
        left: &Term,
        update: Term,
        right: &Term,
        extra: Term,
    ) -> Result<Term, Failure> {
        let [pipe, base, map] = triple(update);
        let op = self.build_op(base, &pipe, append_non_empty(map, extra))?;
        Ok(self.build_container("%{}", left, Term::list(vec![op]), right))
    }

    /// `build_block/2`.
    pub(super) fn build_block(&self, exprs: Term, meta: Vec<Term>) -> Term {
        let mut list = into_items(exprs);
        if list.len() != 1 {
            return node(Term::atom("__block__"), meta, Term::list(list));
        }
        let only = list.pop().unwrap();
        match only {
            Term::Tuple(parts) if parts.len() == 3 => {
                let splice = is_atom(&parts[0], "unquote_splicing")
                    && matches!(&parts[2], Term::List { items, tail: None } if items.len() == 1);
                if splice {
                    return node(
                        Term::atom("__block__"),
                        meta,
                        Term::list(vec![Term::Tuple(parts)]),
                    );
                }
                if self.token_metadata && !meta.is_empty() {
                    let [op, inner, args] = triple(Term::Tuple(parts));
                    let mut with = vec![kv("parens", Term::list(meta))];
                    with.extend(into_items(inner));
                    return node(op, with, args);
                }
                Term::Tuple(parts)
            }
            other => other,
        }
    }

    pub(super) fn build_alias(&self, token: &Term) -> Term {
        let meta = self.meta_from_location(location(token));
        let meta = match self.token_metadata {
            true => prepend(kv("last", Term::list(meta.clone())), meta),
            false => meta,
        };
        node(
            Term::atom("__aliases__"),
            meta,
            Term::list(vec![third(token).clone()]),
        )
    }

    /// `build_dot_alias/3`.
    pub(super) fn build_dot_alias(
        &self,
        dot: &Term,
        left: Term,
        alias: &Term,
    ) -> Result<Term, Failure> {
        let last = kv("last", Term::list(self.meta_from_location(location(alias))));
        match left {
            Term::Tuple(parts) if parts.len() == 3 && is_atom(&parts[0], "__aliases__") => {
                let meta = match self.token_metadata {
                    true => keystore(into_items(parts[1].clone()), last),
                    false => into_items(parts[1].clone()),
                };
                let mut segments = into_items(parts[2].clone());
                segments.push(third(alias).clone());
                Ok(node(Term::atom("__aliases__"), meta, Term::list(segments)))
            }
            Term::Atom(_) => Err(messages::at(
                location(alias),
                messages::text(messages::BAD_ATOM),
                "'.'",
            )),
            expr => {
                let meta = self.meta_from_token(dot);
                let meta = match self.token_metadata {
                    true => prepend(last, meta),
                    false => meta,
                };
                Ok(node(
                    Term::atom("__aliases__"),
                    meta,
                    Term::list(vec![expr, third(alias).clone()]),
                ))
            }
        }
    }

    pub(super) fn build_dot_container(
        &self,
        dot: &Term,
        left: Term,
        args: Term,
        extra: Vec<Term>,
    ) -> Term {
        let meta = self.meta_from_token(dot);
        let target = node(
            Term::atom("."),
            meta.clone(),
            Term::list(vec![left, Term::atom("{}")]),
        );
        let mut all = extra;
        all.extend(meta);
        Term::tuple(vec![target, Term::list(all), args])
    }

    /// `build_dot/3`: `{'.', Meta, IdentifierMeta, [Left, Name]}`.
    pub(super) fn build_dot(&self, dot: &Term, left: Term, right: &Term) -> Term {
        let at = location(right);
        let mut identifier = self.meta_from_location(at);
        if let Some(quote) = super::terms::small(el(at, 2)) {
            let mut with = self.delimiter(&String::from_utf8_lossy(&[quote as u8]));
            with.extend(identifier);
            identifier = with;
        }
        Term::tuple(vec![
            Term::atom("."),
            Term::list(self.meta_from_token(dot)),
            Term::list(identifier),
            Term::list(vec![left, third(right).clone()]),
        ])
    }

    /// `build_identifier/1`.
    pub(super) fn build_identifier(&self, expr: Term) -> Term {
        let parts = elements(&expr);
        let dot = is_atom(&parts[0], ".");
        if dot && parts.len() == 3 {
            let meta = prepend(
                kv("no_parens", Term::atom("true")),
                into_items(parts[1].clone()),
            );
            return node(expr, meta, Term::list(vec![]));
        }
        let Term::Tuple(parts) = expr else {
            unreachable!()
        };
        if dot && parts.len() == 4 {
            let [_, dot_meta, identifier_meta, args]: [Term; 4] = parts.try_into().unwrap();
            let dot = node(Term::atom("."), into_items(dot_meta), args);
            let meta = prepend(
                kv("no_parens", Term::atom("true")),
                into_items(identifier_meta),
            );
            return node(dot, meta, Term::list(vec![]));
        }
        let [_, location, name] = triple(Term::Tuple(parts));
        Term::tuple(vec![
            name,
            Term::list(self.meta_from_location(&location)),
            nil(),
        ])
    }

    /// `build_call/2`.
    pub(super) fn build_call(&self, expr: Term, args: Term) -> Term {
        let parts = elements(&expr);
        let dot = is_atom(&parts[0], ".");
        if dot && parts.len() == 3 {
            let meta = parts[1].clone();
            return Term::tuple(vec![expr, meta, args]);
        }
        let Term::Tuple(parts) = expr else {
            unreachable!()
        };
        if dot && parts.len() == 4 {
            let [_, dot_meta, identifier_meta, dot_args]: [Term; 4] = parts.try_into().unwrap();
            let dot = node(Term::atom("."), into_items(dot_meta), dot_args);
            return Term::tuple(vec![dot, identifier_meta, args]);
        }
        let [category, location, name] = triple(Term::Tuple(parts));
        let meta = self.meta_from_location(&location);
        if is_atom(&category, "op_identifier") && items(&args).len() == 1 {
            let meta = prepend(kv("ambiguous_op", nil()), meta);
            return node(name, meta, args);
        }
        node(name, meta, args)
    }

    /// `build_parens/3` of `{ArgsMeta, Args}` and `{BlockMeta, Block}`.
    pub(super) fn build_parens(&self, expr: Term, args: Term, block: Term) -> Term {
        let [args_meta, args] = pair_of(args);
        let [block_meta, block] = pair_of(block);
        let built = self.build_call(expr, append_non_empty(args, block));
        let [op, built_meta, built_args] = triple(built);
        let mut meta = into_items(block_meta);
        meta.extend(into_items(args_meta));
        meta.extend(into_items(built_meta));
        node(op, meta, built_args)
    }

    /// `build_nested_parens/4`: `f(a)(b)`.
    pub(super) fn build_nested_parens(
        &self,
        dot: Term,
        args1: Term,
        args2: Term,
        block: Term,
    ) -> Term {
        let empty = Term::tuple(vec![Term::list(vec![]), Term::list(vec![])]);
        let identifier = self.build_parens(dot, args1, empty);
        let location_meta: Vec<Term> = items(el(&identifier, 1))
            .iter()
            .filter(|entry| is_atom(el(entry, 0), "line") || is_atom(el(entry, 0), "column"))
            .cloned()
            .collect();
        let [args2_meta, args2] = pair_of(args2);
        let [block_meta, block] = pair_of(block);
        let mut meta = into_items(block_meta);
        meta.extend(into_items(args2_meta));
        meta.extend(location_meta);
        Term::tuple(vec![
            identifier,
            Term::list(meta),
            append_non_empty(args2, block),
        ])
    }

    /// `build_no_parens_do_block/3`.
    pub(super) fn build_no_parens_do_block(&self, expr: Term, args: Term, block: Term) -> Term {
        let [block_meta, block] = pair_of(block);
        let built = self.build_call(expr, append(args, block));
        let [op, built_meta, built_args] = triple(built);
        let mut meta = into_items(block_meta);
        meta.extend(into_items(built_meta));
        node(op, meta, built_args)
    }

    pub(super) fn build_access_arg(&self, left: &Term, args: Term, right: &Term) -> Term {
        let mut meta = self.newlines_pair(left, right);
        meta.extend(self.meta_from_token(left));
        Term::tuple(vec![args, Term::list(meta)])
    }

    /// `build_access/2` of `{List, Meta}`.
    pub(super) fn build_access(&self, expr: Term, arg: Term) -> Term {
        let [list, meta] = pair_of(arg);
        let target = Term::tuple(vec![
            Term::atom("."),
            meta.clone(),
            Term::list(vec![Term::atom("Elixir.Access"), Term::atom("get")]),
        ]);
        Term::tuple(vec![target, meta, Term::list(vec![expr, list])])
    }
}

/// `meta_with_from_brackets/1` of `{List, Meta}`.
pub(super) fn with_from_brackets(arg: Term) -> Term {
    let [list, meta] = pair_of(arg);
    let meta = prepend(kv("from_brackets", Term::atom("true")), into_items(meta));
    Term::tuple(vec![list, Term::list(meta)])
}

/// `lists:keystore/4` on a metadata list.
fn keystore(mut meta: Vec<Term>, entry: Term) -> Vec<Term> {
    let key = el(&entry, 0).clone();
    match meta.iter().position(|e| el(e, 0) == &key) {
        Some(at) => meta[at] = entry,
        None => meta.push(entry),
    }
    meta
}

pub(super) fn append_non_empty(left: Term, right: Term) -> Term {
    match &right {
        Term::List { items, tail: None } if items.is_empty() => left,
        _ => append(left, right),
    }
}

pub(super) fn pair_of(term: Term) -> [Term; 2] {
    match term {
        Term::Tuple(parts) => parts
            .try_into()
            .unwrap_or_else(|p: Vec<Term>| panic!("not a pair: {p:?}")),
        other => panic!("not a pair: {other:?}"),
    }
}

pub(super) fn triple(term: Term) -> [Term; 3] {
    match term {
        Term::Tuple(parts) => parts
            .try_into()
            .unwrap_or_else(|p: Vec<Term>| panic!("not a triple: {p:?}")),
        other => panic!("not a triple: {other:?}"),
    }
}

fn two(list: Term) -> [Term; 2] {
    into_items(list)
        .try_into()
        .unwrap_or_else(|l: Vec<Term>| panic!("not two items: {l:?}"))
}
