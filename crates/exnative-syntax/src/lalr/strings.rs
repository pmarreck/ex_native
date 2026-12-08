// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_parser.yrl (decision 0013).

//! Strings, charlists, sigils and quoted atoms, adapted from Elixir's
//! grammar: a literal without interpolation is its value; one with
//! interpolation is a `<<>>` (or a call building a charlist or an atom)
//! whose interpolated parts are parsed on their own, as
//! `string_tokens_parse/1` parses them, with the same options.

use super::messages;
use super::meta::prepend;
use super::terms::{el, items, kv, location, nil, node};
use super::{Context, Failure};
use crate::term::Term;

impl Context {
    /// `string_parts/1` and `charlist_parts/1`: text stays, an
    /// interpolation `{Begin, End, Tokens}` becomes its converted form.
    fn parts(&self, parts: &Term, charlist: bool) -> Result<Term, Failure> {
        let mut out = Vec::new();
        for part in items(parts) {
            if let Term::Binary(_) = part {
                out.push(part.clone());
                continue;
            }
            let (begin, end, tokens) = (el(part, 0), el(part, 1), el(part, 2));
            let form = self.parse(items(tokens).to_vec())?;
            let meta = self.meta_from_location(begin);
            let with_extra = match self.token_metadata {
                true => prepend(
                    kv("closing", Term::list(self.meta_from_location(end))),
                    meta.clone(),
                ),
                false => meta.clone(),
            };
            let target = node(
                Term::atom("."),
                meta.clone(),
                Term::list(vec![Term::atom("Elixir.Kernel"), Term::atom("to_string")]),
            );
            let call = node(
                target,
                prepend(kv("from_interpolation", Term::atom("true")), with_extra),
                Term::list(vec![form]),
            );
            out.push(match charlist {
                true => call,
                false => node(
                    Term::atom("::"),
                    meta.clone(),
                    Term::list(vec![call, node(Term::atom("binary"), meta, nil())]),
                ),
            });
        }
        Ok(Term::list(out))
    }

    /// The single binary of literal parts, if they are one.
    fn literal(parts: &Term) -> Option<&Vec<u8>> {
        match items(parts) {
            [Term::Binary(bytes)] => Some(bytes),
            _ => None,
        }
    }

    /// `build_bin_string/2` of `{bin_string, Location, Parts}`.
    pub(super) fn build_bin_string(&self, token: &Term, extra: Vec<Term>) -> Result<Term, Failure> {
        let parts = el(token, 2);
        if let Some(bytes) = Self::literal(parts) {
            return Ok(Term::Binary(bytes.clone()));
        }
        let mut meta = match self.token_metadata {
            true => extra,
            false => vec![],
        };
        meta.extend(self.meta_from_location(location(token)));
        Ok(node(Term::atom("<<>>"), meta, self.parts(parts, false)?))
    }

    /// `build_list_string/2` of `{list_string, Location, Parts}`.
    pub(super) fn build_list_string(
        &self,
        token: &Term,
        extra: Vec<Term>,
    ) -> Result<Term, Failure> {
        let parts = el(token, 2);
        if let Some(bytes) = Self::literal(parts) {
            let Ok(text) = String::from_utf8(bytes.clone()) else {
                return Err(messages::at(
                    location(token),
                    messages::invalid_encoding(bytes),
                    "'",
                ));
            };
            return Ok(Term::list(
                text.chars().map(|c| Term::int(c as i64)).collect(),
            ));
        }
        let meta = self.meta_from_location(location(token));
        let mut with_extra = match self.token_metadata {
            true => extra,
            false => vec![],
        };
        with_extra.extend(meta.clone());
        let target = node(
            Term::atom("."),
            meta,
            Term::list(vec![Term::atom("Elixir.List"), Term::atom("to_charlist")]),
        );
        Ok(node(
            target,
            with_extra,
            Term::list(vec![self.parts(parts, true)?]),
        ))
    }

    /// `build_bin_heredoc/1` and `build_list_heredoc/1`: the string of
    /// `{Kind, Location, Indentation, Parts}`.
    pub(super) fn build_heredoc(&self, token: &Term, charlist: bool) -> Result<Term, Failure> {
        let delimiter = if charlist { "'''" } else { "\"\"\"" };
        let extra = match self.token_metadata {
            true => vec![
                kv("delimiter", Term::binary(delimiter)),
                kv("indentation", el(token, 2).clone()),
            ],
            false => vec![],
        };
        let string = Term::tuple(vec![
            el(token, 0).clone(),
            el(token, 1).clone(),
            el(token, 3).clone(),
        ]);
        match charlist {
            true => self.build_list_string(&string, extra),
            false => self.build_bin_string(&string, extra),
        }
    }

    /// `build_sigil/1` of `{sigil, Location, Name, Parts, Modifiers,
    /// Indentation, Delimiter}`.
    pub(super) fn build_sigil(&self, token: &Term) -> Result<Term, Failure> {
        let meta = self.meta_from_location(location(token));
        let with_delimiter = prepend(kv("delimiter", el(token, 6).clone()), meta.clone());
        let with_indentation = match el(token, 5) {
            Term::Atom(a) if a == "nil" => meta,
            indentation => prepend(kv("indentation", indentation.clone()), meta),
        };
        let string = node(
            Term::atom("<<>>"),
            with_indentation,
            self.parts(el(token, 3), false)?,
        );
        Ok(node(
            el(token, 2).clone(),
            with_delimiter,
            Term::list(vec![string, el(token, 4).clone()]),
        ))
    }

    /// `build_quoted_atom/3`: an atom, or a call building one from the
    /// interpolated parts.
    pub(super) fn build_quoted_atom(
        &self,
        token: &Term,
        safe: bool,
        extra: Vec<Term>,
    ) -> Result<Term, Failure> {
        let parts = el(token, 2);
        if let Some(bytes) = Self::literal(parts) {
            return match String::from_utf8(bytes.clone()) {
                Ok(name) => Ok(Term::atom(&name)),
                Err(_) => Err(Failure::Unsupported("an atom that is not UTF-8".into())),
            };
        }
        let meta = self.meta_from_location(location(token));
        let mut with_extra = match self.token_metadata {
            true => extra,
            false => vec![],
        };
        with_extra.extend(meta.clone());
        let op = if safe {
            "binary_to_existing_atom"
        } else {
            "binary_to_atom"
        };
        let target = node(
            Term::atom("."),
            meta.clone(),
            Term::list(vec![Term::atom("erlang"), Term::atom(op)]),
        );
        let string = node(Term::atom("<<>>"), meta, self.parts(parts, false)?);
        Ok(node(
            target,
            with_extra,
            Term::list(vec![string, Term::atom("utf8")]),
        ))
    }
}

/// `number_value/1`: the value an `int`, `flt` or `char` token's location
/// records (for `char`, its original text).
pub(super) fn number_value(token: &Term) -> Term {
    el(location(token), 2).clone()
}
