// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_expand.erl (the quote clauses of expand/3) and
// lib/elixir/src/elixir_quote.erl (build/7).

//! `quote`, as `elixir_expand:expand/3` expands it: its options, then the
//! code that builds the quoted form (quote/quoting.rs), expanded in turn.
//! Outside a pattern or a guard the result goes through
//! `:elixir_quote.validate_quote/1`. An option whose value is known only
//! when the code runs, and `unquote_splicing` alone, which Elixir raises
//! for as it compiles, stop the expander.

mod hygiene;
mod quoting;

use exnative_syntax::term::Term;

use crate::branches::missing;
use crate::directives::expand_opts;
use crate::expand::{Out, expand};
use crate::meta::{self, atom, list};
use crate::quoted;
use crate::state::{Context, Env, ExState};
use crate::{Expanded, file_error, unsupported, worded};

pub(crate) use quoting::Quote;

/// `quote`'s options.
const VALID_OPTS: &[&str] = &[
    "context",
    "location",
    "line",
    "file",
    "unquote",
    "bind_quoted",
    "generated",
];

/// A quote's line option: kept, dropped, set to a constant line, or
/// bound to a runtime expression.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Line {
    Keep,
    Drop,
    At(i64),
    Expr(Term),
}

/// `quote` with `args`.
pub(crate) fn expand_quote(meta: &Term, args: &[Term], s: ExState, e: Env) -> Expanded<Out> {
    let invalid = || {
        file_error(
            meta,
            worded("invalid_args", "invalid arguments for \"quote\"".to_owned()),
        )
    };
    let (opts, exprs) = match args {
        [opts] => {
            let Some(items) = list(opts) else {
                return invalid();
            };
            let Some(at) = items.iter().position(|item| key(item) == Some("do")) else {
                return file_error(meta, worded("missing_option", missing("quote", &["do"])));
            };
            let mut rest = items.to_vec();
            let Term::Tuple(pair) = rest.remove(at) else {
                return invalid();
            };
            (Term::list(rest), pair[1].clone())
        }
        [opts, block] => {
            let Some(items) = list(block) else {
                return invalid();
            };
            let Some(exprs) = items.iter().find_map(|item| match item {
                Term::Tuple(pair) if key(item) == Some("do") => Some(pair[1].clone()),
                _ => None,
            }) else {
                return file_error(meta, worded("missing_option", missing("quote", &["do"])));
            };
            (opts.clone(), exprs)
        }
        _ => return invalid(),
    };
    let (opts, mut s, e) = expand_opts(meta, "quote", VALID_OPTS, &opts, s, e)?;
    let opts = list(&opts).unwrap_or_default().to_vec();
    let get = |name: &str| {
        opts.iter().find_map(|item| match item {
            Term::Tuple(pair) if key(item) == Some(name) => Some(&pair[1]),
            _ => None,
        })
    };
    let context = match get("context") {
        Some(Term::Atom(context)) if context != "nil" => context.clone(),
        Some(_) => return unsupported("a quote whose :context is known only as it runs"),
        None => e.module.clone().unwrap_or_else(|| "Elixir".to_owned()),
    };
    let mut dynamic_line: Option<(Term, Term)> = None;
    let (file, line) = if get("location").and_then(atom) == Some("keep") {
        (Some(e.file.to_string()), Line::Keep)
    } else {
        let file = match get("file") {
            None => None,
            Some(Term::Atom(nil)) if nil == "nil" => None,
            Some(Term::Binary(bytes)) => Some(String::from_utf8_lossy(bytes).into_owned()),
            Some(_) => return unsupported("a quote whose :file is known only as it runs"),
        };
        let line = match get("line") {
            None => Line::Drop,
            Some(Term::Atom(value)) if value == "true" => Line::Keep,
            Some(Term::Atom(value)) if value == "false" => Line::Drop,
            Some(Term::Integer(exnative_syntax::term::Integer::Small(line))) => Line::At(*line),
            Some(expr) if e.context == Context::None => {
                let version = s.version;
                s.version += 1;
                let var_key = (
                    "line".to_owned(),
                    crate::meta::VarContext::Atom("elixir_quote".into()),
                );
                s.read.insert(var_key.clone(), version);
                if let Some(write) = &mut s.write {
                    write.insert(var_key, version);
                }
                let raw_var = Term::call(
                    Term::atom("line"),
                    Term::list(vec![Term::tuple(vec![
                        Term::atom("generated"),
                        Term::atom("true"),
                    ])]),
                    Term::atom("elixir_quote"),
                );
                let bound_var = Term::call(
                    Term::atom("line"),
                    Term::list(vec![
                        Term::tuple(vec![Term::atom("version"), Term::int(version)]),
                        Term::tuple(vec![Term::atom("generated"), Term::atom("true")]),
                    ]),
                    Term::atom("elixir_quote"),
                );
                dynamic_line = Some((bound_var, expr.clone()));
                Line::Expr(raw_var)
            }
            Some(_) => return unsupported("a quote whose :line is known only as it runs"),
        };
        (file, line)
    };
    let (binding, default_unquote) = match get("bind_quoted") {
        Some(bound) => match list(bound) {
            Some(pairs)
                if pairs.iter().all(|pair| {
                    matches!(pair, Term::Tuple(items) if items.len() == 2 && atom(&items[0]).is_some())
                }) =>
            {
                (pairs.to_vec(), false)
            }
            _ => {
                let message = quoted::to_string(bound).map(|bound| {
                    format!(
                        "invalid :bind_quoted for quote, expected a keyword list of variable names, got: {bound}"
                    )
                });
                return file_error(meta, worded("invalid_bind_quoted_for_quote", message));
            }
        },
        None => (Vec::new(), true),
    };
    let flag = |name: &str, default: bool| match get(name) {
        None => Ok(default),
        Some(Term::Atom(value)) if value == "true" => Ok(true),
        Some(Term::Atom(value)) if value == "false" => Ok(false),
        Some(_) => unsupported(format!(
            "a quote whose :{name} is not a boolean, which raises"
        )),
    };
    let unquote = flag("unquote", default_unquote)?;
    let generated = flag("generated", false)?;
    if e.context != Context::None && unquote && quoting::has_unquotes(&exprs) {
        let message = "unquote is not allowed when quote is used inside a pattern or guard";
        return file_error(
            meta,
            worded("quote_in_pattern_with_unquote", message.to_owned()),
        );
    }
    let q = Quote {
        line,
        file,
        context: context.clone(),
        unquote,
        generated,
    };
    let quoted = q.quote(&exprs, &e)?;
    let (quoted, s, e) = expand(&quoted, s, e)?;
    let binding_meta = meta::delete(meta, "column");
    let mut block: Vec<Term> = binding
        .iter()
        .map(|pair| {
            let Term::Tuple(items) = pair else {
                unreachable!("checked as a pair above")
            };
            let var = brace(vec![
                items[0].clone(),
                binding_meta.clone(),
                Term::atom(&context),
            ]);
            brace(vec![
                Term::atom("="),
                Term::list(vec![]),
                Term::list(vec![var, items[1].clone()]),
            ])
        })
        .collect();
    let quoted = if block.is_empty() {
        quoted
    } else {
        block.push(quoted);
        brace(vec![
            Term::atom("__block__"),
            Term::list(vec![]),
            Term::list(block),
        ])
    };
    if e.context != Context::None {
        return Ok((quoted, s, e));
    }
    let dot = Term::call(
        Term::atom("."),
        meta.clone(),
        Term::list(vec![
            Term::atom("elixir_quote"),
            Term::atom("validate_quote"),
        ]),
    );
    let validated = Term::call(dot, meta.clone(), Term::list(vec![quoted]));
    let result = match dynamic_line {
        Some((bound_var, expr)) => {
            let bind = Term::call(
                Term::atom("="),
                Term::list(vec![Term::tuple(vec![
                    Term::atom("generated"),
                    Term::atom("true"),
                ])]),
                Term::list(vec![bound_var, expr]),
            );
            Term::call(
                Term::atom("__block__"),
                Term::list(vec![]),
                Term::list(vec![bind, validated]),
            )
        }
        None => validated,
    };
    Ok((result, s, e))
}

/// `{:{}, [], items}`: the code that builds a tuple of `items`.
pub(crate) fn brace(items: Vec<Term>) -> Term {
    Term::call(Term::atom("{}"), Term::list(vec![]), Term::list(items))
}

/// The key of a `{key, value}` pair whose key is an atom.
fn key(item: &Term) -> Option<&str> {
    match item {
        Term::Tuple(pair) if pair.len() == 2 => atom(&pair[0]),
        _ => None,
    }
}
