// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_map.erl (load_struct/4) and
// lib/elixir/src/elixir_quote.erl (escape/3).

//! Default fields for struct construction outside patterns. The generated
//! table includes core Elixir structs and ExUnit.AssertionError, with fields
//! from the pinned __struct__/0 and __info__(:struct) functions.

use exnative_syntax::term::Term;

pub use crate::defstruct::payload_fields;
use crate::state::Env;
use crate::structs_table::STRUCTS;
use crate::{Expanded, attributes, defstruct, raise, unsupported};

/// A field of a struct: its name, whether it is required, its default.
pub type Field = (&'static str, bool, Value);

/// A struct: its module and its fields in order.
pub type Struct = (&'static str, &'static [Field]);

/// A struct field's default, as a term.
#[derive(Debug)]
pub enum Value {
    Atom(&'static str),
    Int(i64),
    Bin(&'static str),
    List(&'static [Value]),
    Tuple(&'static [Value]),
    Map(&'static [(Value, Value)]),
    /// An external function, `&Module.name/arity`.
    Fun(&'static str, &'static str, i64),
}

impl Value {
    pub(crate) fn to_eval_value(&self) -> Option<exnative_eval::Value> {
        Some(match self {
            Self::Atom(name) => exnative_eval::Value::atom(name),
            Self::Int(n) => exnative_eval::Value::Int(*n),
            Self::Bin(text) => exnative_eval::Value::Binary(text.as_bytes().to_vec()),
            Self::List(items) => exnative_eval::Value::list(
                items
                    .iter()
                    .map(Self::to_eval_value)
                    .collect::<Option<Vec<_>>>()?,
            ),
            Self::Tuple(items) => exnative_eval::Value::tuple(
                items
                    .iter()
                    .map(Self::to_eval_value)
                    .collect::<Option<Vec<_>>>()?,
            ),
            Self::Map(pairs) => exnative_eval::Value::map(
                pairs
                    .iter()
                    .map(|(k, v)| Some((k.to_eval_value()?, v.to_eval_value()?)))
                    .collect::<Option<Vec<_>>>()?,
            ),
            Self::Fun(..) => return None,
        })
    }

    /// `elixir_quote:escape/3`: the value as code that builds it.
    pub fn escape(&self) -> Term {
        let empty = || Term::list(vec![]);
        match self {
            Self::Atom(name) => Term::atom(name),
            Self::Int(value) => Term::int(*value),
            Self::Bin(text) => Term::binary(text),
            Self::List(items) => Term::list(items.iter().map(Self::escape).collect()),
            Self::Tuple(items) if items.len() == 2 => {
                Term::Tuple(items.iter().map(Self::escape).collect())
            }
            Self::Tuple(items) => Term::call(
                Term::atom("{}"),
                empty(),
                Term::list(items.iter().map(Self::escape).collect()),
            ),
            Self::Map(pairs) => Term::call(
                Term::atom("%{}"),
                empty(),
                Term::list(
                    pairs
                        .iter()
                        .map(|(key, value)| Term::Tuple(vec![key.escape(), value.escape()]))
                        .collect(),
                ),
            ),
            Self::Fun(module, name, arity) => {
                let dot = Term::call(
                    Term::atom("."),
                    empty(),
                    Term::list(vec![Term::atom(module), Term::atom(name)]),
                );
                let call = Term::call(
                    dot,
                    Term::keywords(vec![("no_parens", Term::atom("true"))]),
                    empty(),
                );
                let slash = Term::call(
                    Term::atom("/"),
                    empty(),
                    Term::list(vec![call, Term::int(*arity)]),
                );
                Term::call(Term::atom("&"), empty(), Term::list(vec![slash]))
            }
        }
    }
}

/// Fields of a known library struct. Logger is a separate application
/// from the core modules in STRUCTS.
pub fn fields(module: &str) -> Option<&'static [Field]> {
    if module == "Elixir.Logger.Formatter" {
        return Some(&[
            ("template", false, Value::Atom("nil")),
            ("truncate", false, Value::Atom("nil")),
            ("metadata", false, Value::Atom("nil")),
            ("colors", false, Value::Atom("nil")),
            ("utc_log?", false, Value::Atom("nil")),
        ]);
    }
    STRUCTS
        .binary_search_by(|(name, _)| name.as_bytes().cmp(module.as_bytes()))
        .ok()
        .map(|index| STRUCTS[index].1)
}

/// `elixir_map:load_struct/4` for a struct built outside a pattern: the
/// default of each field not given, sorted by field and escaped, as Elixir
/// puts them before the given ones. A key the struct lacks and a required
/// key not given are errors, as `__struct__/1` raises for them.
pub fn defaults(module: &str, given: &[&str], e: &Env) -> Expanded<Vec<Term>> {
    // A struct the file defines (ExNative's `defstruct.rs`), else one of
    // Elixir's application.
    let fields: Vec<(String, bool, Term)> = match defstruct::fields(module, e) {
        Some(defined) => defined
            .into_iter()
            .map(|(field, required, default)| {
                Ok((field, required, attributes::quote_in(&default, e)?))
            })
            .collect::<Expanded<_>>()?,
        None => match fields(module) {
            Some(fields) => fields
                .iter()
                .map(|(field, required, value)| ((*field).to_owned(), *required, value.escape()))
                .collect(),
            None => {
                return unsupported(format!(
                    "a struct built outside a pattern whose fields are unknown: {module}"
                ));
            }
        },
    };
    if given
        .iter()
        .any(|key| !fields.iter().any(|(field, _, _)| field == key))
    {
        // `__struct__/1` raises a KeyError for a key the struct lacks.
        return raise("Elixir.KeyError");
    }
    if fields
        .iter()
        .any(|(field, required, _)| *required && !given.contains(&field.as_str()))
    {
        // And an ArgumentError for a required key left out.
        return raise("Elixir.ArgumentError");
    }
    let mut rest: Vec<(String, bool, Term)> = fields
        .into_iter()
        .filter(|(field, _, _)| !given.contains(&field.as_str()))
        .collect();
    rest.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    Ok(rest
        .into_iter()
        .map(|(field, _, value)| Term::Tuple(vec![Term::atom(&field), value]))
        .collect())
}

pub(crate) fn eval_default_struct(module: &str) -> Option<exnative_eval::Value> {
    let idx = STRUCTS
        .binary_search_by(|&(name, _)| name.as_bytes().cmp(module.as_bytes()))
        .ok()?;
    let mut entries = vec![(
        exnative_eval::Value::atom("__struct__"),
        exnative_eval::Value::atom(module),
    )];
    for &(field, _, ref default) in STRUCTS[idx].1 {
        entries.push((exnative_eval::Value::atom(field), default.to_eval_value()?));
    }
    Some(exnative_eval::Value::map(entries))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_sorted_by_module() {
        assert!(
            STRUCTS
                .windows(2)
                .all(|pair| pair[0].0.as_bytes() < pair[1].0.as_bytes())
        );
        assert!(fields("Elixir.Range").is_some());
        assert!(fields("Elixir.NoSuchStruct").is_none());
    }

    #[test]
    fn defaults_leave_out_the_given_keys_and_require_the_enforced_ones() {
        let e = Env::new("test.ex");
        let date = defaults("Elixir.Date", &["year", "month", "day"], &e).expect("a whole date");
        assert_eq!(
            date,
            vec![Term::Tuple(vec![
                Term::atom("calendar"),
                Term::atom("Elixir.Calendar.ISO")
            ])]
        );
        assert!(defaults("Elixir.Date", &["year"], &e).is_err());
        assert!(defaults("Elixir.Date", &["year", "month", "day", "era"], &e).is_err());
    }
}
