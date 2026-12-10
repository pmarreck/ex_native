// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_parser.yrl (decision 0013).

//! The warnings of Elixir's grammar actions: each function is the Erlang
//! helper of the same name, recording a warning where it would, at its
//! line and column (or only its line), with its text.

use super::Context;
use super::terms::{el, elements, items, keyfind, location, small};
use crate::term::Term;
use crate::warnings::Warning;

/// The line and column of a token's location, `{Line, Column, _}`.
fn line_and_column(location: &Term) -> (usize, usize) {
    let number = |index| small(el(location, index)).map_or(0, |n| n as usize);
    (number(0), number(1))
}

/// The text of an operator atom, as `~ts` and `atom_to_list/1` print it.
fn atom_text(term: &Term) -> &str {
    match term {
        Term::Atom(name) => name,
        _ => "",
    }
}

impl Context {
    /// `warn/2`: Elixir's grammar collects its warnings in order.
    fn warn(&self, line: usize, column: Option<usize>, message: String) {
        self.warnings
            .borrow_mut()
            .push(Warning::new(line, column, message));
    }

    fn warn_at(&self, token: &Term, message: String) {
        let (line, column) = line_and_column(location(token));
        self.warn(line, Some(column), message);
    }

    /// `warn_trailing_comma/1`: `kw_call -> kw_base ','`.
    pub(super) fn warn_trailing_comma(&self, comma: &Term) {
        self.warn_at(
            comma,
            "trailing commas are not allowed inside function/macro call arguments".into(),
        );
    }

    /// `warn_pipe/2`: an arrow operator before a call without parentheses
    /// that has metadata and arguments.
    pub(super) fn warn_pipe(&self, op: &Term, expr: &Term) {
        let call = matches!(expr, Term::Tuple(parts) if parts.len() == 3
            && !items(&parts[1]).is_empty()
            && !items(&parts[2]).is_empty());
        if !call {
            return;
        }
        let text = atom_text(el(op, 2));
        self.warn_at(
            op,
            format!(
                "parentheses are required when piping into a function call. For example:\n\n    foo 1 {text} bar 2 {text} baz 3\n\nis ambiguous and should be written as\n\n    foo(1) {text} bar(2) {text} baz(3)\n\nAmbiguous pipe found at:"
            ),
        );
    }

    /// `warn_no_parens_after_do_op/1`: `{Token, _}`, the operator and the
    /// expression without parentheses after a `do` block; only its line.
    pub(super) fn warn_no_parens_after_do_op(&self, pair: &Term) {
        let token = el(pair, 0);
        let (line, _) = line_and_column(location(token));
        self.warn(
            line,
            None,
            format!(
                "missing parentheses on expression following operator \"{}\", you must add parentheses to avoid ambiguities",
                atom_text(el(token, 2))
            ),
        );
    }

    /// `warn_nested_no_parens_keyword/2`: a keyword whose value is a call
    /// without parentheses, at the call's line; skipped for a key that is
    /// not an atom (an interpolated one).
    pub(super) fn warn_nested_no_parens_keyword(&self, key: &Term, value: &Term) {
        let Term::Atom(key) = key else { return };
        let line = elements(value)
            .get(1)
            .and_then(|meta| keyfind(meta, "line"))
            .and_then(small)
            .map_or(0, |n| n as usize);
        self.warn(
            line,
            None,
            format!(
                "missing parentheses for expression following \"{key}:\" keyword. Parentheses are required to solve ambiguity inside keywords.\n\nThis error happens when you have function calls without parentheses inside keywords. For example:\n\n    function(arg, one: nested_call a, b, c)\n    function(arg, one: if expr, do: :this, else: :that)\n\nIn the examples above, we don't know if the arguments \"b\" and \"c\" apply to the function \"function\" or \"nested_call\". Or if the keywords \"do\" and \"else\" apply to the function \"function\" or \"if\". You can solve this by explicitly adding parentheses:\n\n    function(arg, one: if(expr, do: :this, else: :that))\n    function(arg, one: nested_call(a, b, c))\n\nAmbiguity found at:"
            ),
        );
    }

    /// `warn_empty_paren/1`: `{OpenParen, CloseParen}`, at the open paren.
    pub(super) fn warn_empty_paren(&self, empty: &Term) {
        self.warn_at(
            el(empty, 0),
            "invalid expression (). If you want to invoke or define a function, make sure there are no spaces between the function name and its arguments. If you wanted to pass an empty block or code, pass a value instead, such as a nil or an atom".into(),
        );
    }

    /// `warn_empty_stab_clause/1`: `->` with nothing after it.
    pub(super) fn warn_empty_stab_clause(&self, stab: &Term) {
        self.warn_at(
            stab,
            "an expression is always required on the right side of ->. Please provide a value after ->".into(),
        );
    }

    /// The warning of `build_op/3` for `not a in b` and `!a in b`, at the
    /// `in` operator.
    pub(super) fn warn_unary_in(&self, unary: &Term, in_op: &Term) {
        let form = match atom_text(unary) {
            "!" => "!expr1 in expr2",
            _ => "not expr1 in expr2",
        };
        self.warn_at(
            in_op,
            format!("\"{form}\" is deprecated, use \"expr1 not in expr2\" instead"),
        );
    }
}
