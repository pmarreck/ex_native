// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Elixir code of Elixir's
// lib/elixir/lib/module.ex (__put_attribute__/5 and __get_attribute__/4)
// and lib/elixir/lib/macro.ex (escape/2), and the Erlang code of
// lib/elixir/src/elixir_module.erl (build/4, warn_unused_attributes/4 and
// validate_compile_opts/5) and lib/elixir/src/elixir_quote.erl (escape/3
// and linify_with_context_counter/3).

//! The attributes of the module being defined, kept as `Module` keeps them
//! in the module's data tables while its body runs: each attribute set
//! with the line of the set no read has used yet, `@compile`'s values
//! accumulated in the order set, and `@moduledoc` as `{line, doc}`.
//! A value set runs through ExNative's evaluator, which reads attributes
//! back through this module ([`Module`], its host). A read in a function
//! puts the value in the function's code, escaped as `Macro.escape/2`
//! escapes it.
//!
//! At the module's end, an attribute set and never used warns, and
//! `@compile`'s values become the payload's `compile_opts`.

pub(crate) mod attr_value;
pub(crate) mod eex;
mod eex_tokenize;
mod module;
pub(crate) mod record;
use module::Module;
use std::collections::BTreeMap;
use std::rc::Rc;

use exnative_eval::order::compare;
use exnative_eval::{Evaluated, Stop, Value, evaluate_in};
use exnative_syntax::term::{Integer, Term};

use crate::meta::{self, list};
use crate::state::Env;
use crate::warnings::{self, Reason};
use crate::{Expanded, unsupported};

/// The attributes the expander accumulates (`build/4` sets them up so):
/// compile options, behaviour declarations and external resources.
const ACCUMULATED: &[&str] = &[
    "compile",
    "behaviour",
    "external_resource",
    "on_definition",
    "before_compile",
    "after_verify",
];

/// The attributes whose value `Module` keeps as `{line, doc}`, of those
/// the expander sets: module, type and function documentation. None warns when unused.
const DOCS: &[&str] = &["moduledoc", "doc", "typedoc"];

#[derive(Debug, Default)]
pub struct Attributes {
    /// Each attribute set, by name: its value and the line of the set no
    /// read has used yet (`{key, value, unread_line, traces}`).
    set: BTreeMap<String, (Term, Option<i64>)>,
    /// The values of each accumulated attribute, in the order set.
    accumulated: BTreeMap<String, Vec<Term>>,
    /// The attributes that warn unless used, each added as it is first set
    /// (the data bag's `warn_attributes`).
    warned: Vec<String>,
    registered: std::collections::BTreeSet<String>,
    persisted: Vec<String>,
    pub(crate) impls: Vec<Term>,
}

impl Attributes {
    /// The next definition consumes @file, including in evaluated loops.
    pub(crate) fn take_file(&mut self) -> Option<Term> {
        self.set.remove("file").map(|(value, _)| value)
    }

    /// A source @impl describes just the following definition, even
    /// when several clauses or wrappers implement the callback.
    pub(crate) fn record_impl(
        &mut self,
        e: &Env,
        kind: &str,
        name: &str,
        arity: usize,
        defaults: usize,
    ) {
        let Some((value, _)) = self.set.remove("impl") else {
            return;
        };
        self.impls.push(Term::tuple(vec![
            Term::tuple(vec![Term::atom(name), Term::int(arity as i64)]),
            Term::atom("nil"),
            Term::int(defaults as i64),
            Term::atom(kind),
            Term::int(e.line),
            Term::binary(&e.file),
            value,
        ]));
    }

    /// Function documentation attaches to the next definition only.
    pub(crate) fn consume_doc(&mut self) {
        self.set.remove("doc");
    }

    /// An attribute supplied by the macro that created this module.
    /// The user need not read it to avoid an unused attribute warning.
    pub(crate) fn implicit(&mut self, name: &str, value: Term) {
        self.set.insert(name.to_owned(), (value, None));
    }

    /// `__put_attribute__/5`: `@name value` set at `line`. A set again
    /// replaces the value, unread from its new line on.
    pub(crate) fn accumulated_values(&self, name: &str) -> &[Term] {
        self.accumulated.get(name).map_or(&[], Vec::as_slice)
    }

    pub fn put(&mut self, name: &str, value: Term, line: i64) {
        if ACCUMULATED.contains(&name) || self.accumulated.contains_key(name) {
            self.accumulated
                .entry(name.to_owned())
                .or_default()
                .push(value);
            return;
        }
        if name != "file" && !DOCS.contains(&name) && !self.set.contains_key(name) {
            self.warned.push(name.to_owned());
        }
        self.set.insert(name.to_owned(), (value, Some(line)));
    }

    /// `__get_attribute__/4`, as `@name` reads it: an accumulated
    /// attribute's values, the latest first; a set one's value, which the
    /// read uses; `nil` for `@moduledoc` before it is set; and `None` for
    /// an attribute never set, which reads as `nil`.
    pub fn read(&mut self, name: &str) -> Option<Term> {
        if ACCUMULATED.contains(&name) || self.accumulated.contains_key(name) {
            let values = self.accumulated.get(name).cloned().unwrap_or_default();
            return Some(Term::list(values.into_iter().rev().collect()));
        }
        match self.set.get_mut(name) {
            Some((value, unread)) => {
                *unread = None;
                Some(value.clone())
            }
            None if DOCS.contains(&name) => Some(Term::atom("nil")),
            None => None,
        }
    }

    /// `warn_unused_attributes/4`: each attribute set and not used since.
    /// Elixir selects them from its data table in the order of its hash of
    /// their names, so the order of two or more is left uncompared.
    pub fn warn_unused(&self, e: &Env) {
        let unused: Vec<(&String, i64)> = self
            .warned
            .iter()
            .filter_map(|name| match self.set.get(name) {
                Some((_, Some(line))) => Some((name, *line)),
                _ => None,
            })
            .collect();
        if unused.len() > 1 && e.loader.is_none() {
            warnings::unsupported(
                e,
                "a module's unused attributes, which Elixir orders by its hash of their names",
            );
        }
        for (name, line) in unused {
            let position = Term::keywords(vec![("line", Term::int(line))]);
            let message = format!("module attribute @{name} was set but never used");
            warnings::file_warn(&position, e, Reason::UnusedAttribute, message);
        }
    }

    pub(crate) fn take_before_compile(&mut self) -> Vec<Term> {
        self.accumulated
            .remove("before_compile")
            .unwrap_or_default()
    }

    /// `validate_compile_opts/5`: `@compile`'s values in the order set, a
    /// list's flattened in, each `{:inline, functions}` keeping, in reverse,
    /// the functions `defined` but not `unreachable`.
    pub fn compile_opts(
        &self,
        defined: impl Fn(&str, usize) -> bool,
        unreachable: &[(String, usize)],
    ) -> Expanded<Term> {
        let mut opts = Vec::new();
        for value in self.accumulated.get("compile").into_iter().flatten() {
            compile_opt(value, &defined, unreachable, &mut opts)?;
        }
        Ok(Term::list(opts))
    }
}

fn compile_opt(
    opt: &Term,
    defined: &impl Fn(&str, usize) -> bool,
    unreachable: &[(String, usize)],
    into: &mut Vec<Term>,
) -> Expanded<()> {
    match opt {
        Term::Tuple(parts) if matches!(parts.as_slice(), [Term::Atom(key), _] if key == "parse_transform") => {
            unsupported("@compile {:parse_transform, ...}, which warns")
        }
        Term::Tuple(parts) if matches!(parts.as_slice(), [Term::Atom(key), _] if key == "inline") =>
        {
            let Some(functions) = list(&parts[1]) else {
                return unsupported(
                    "@compile {:inline, ...} of a value that is not a list, which raises",
                );
            };
            let mut kept = Vec::new();
            for function in functions {
                let (name, arity) = match function {
                    Term::Tuple(pair) => match pair.as_slice() {
                        [Term::Atom(name), Term::Integer(Integer::Small(arity))] => {
                            (name, usize::try_from(*arity).ok())
                        }
                        _ => {
                            return unsupported(
                                "@compile {:inline, ...} naming no function, which is an error",
                            );
                        }
                    },
                    _ => {
                        return unsupported(
                            "@compile {:inline, ...} naming no function, which is an error",
                        );
                    }
                };
                match arity {
                    Some(arity) if defined(name, arity) => {
                        if !unreachable.iter().any(|(n, a)| n == name && *a == arity) {
                            kept.push(function.clone());
                        }
                    }
                    _ => {
                        return unsupported(
                            "@compile {:inline, ...} naming a function the module does not define, which is an error",
                        );
                    }
                }
            }
            if !kept.is_empty() {
                kept.reverse();
                into.push(Term::tuple(vec![Term::atom("inline"), Term::list(kept)]));
            }
            Ok(())
        }
        Term::List { items, tail: None } => {
            for item in items {
                compile_opt(item, defined, unreachable, into)?;
            }
            Ok(())
        }
        other => {
            into.push(other.clone());
            Ok(())
        }
    }
}

/// `@name value` as the module's body runs it: `value`, expanded, runs
/// through the evaluator, and the attribute takes its result.
pub(crate) fn set(module: &str, e: &Env, name: &str, value: &Term, line: i64) -> Expanded<()> {
    let result = match run(module, e, value) {
        Ok(result) => result,
        Err(Stop::Unsupported(why)) => {
            return unsupported(format!(
                "an attribute's value the evaluator does not run: {why}"
            ));
        }
        Err(Stop::Raised { .. }) => {
            return unsupported("an attribute whose value raises, which fails the module");
        }
    };
    let Some(term) = attr_value::value_to_term(&result) else {
        return unsupported("an attribute whose value holds a function");
    };
    e.attributes.borrow_mut().apply_set(name, term, line)
}

impl Attributes {
    pub(crate) fn apply_set(&mut self, name: &str, term: Term, line: i64) -> Expanded<()> {
        let name = if name == "behavior" {
            "behaviour"
        } else {
            name
        };
        if matches!(name, "dialyzer" | "deprecated" | "vsn") {
            self.implicit(name, term);
            return Ok(());
        }
        if name == "derive" {
            validate_derive(&term)?;
            self.accumulated
                .entry("derive".to_owned())
                .or_default()
                .push(term);
            return Ok(());
        }
        if name == "external_resource" && !matches!(term, Term::Binary(_)) {
            return unsupported("a non-binary @external_resource");
        }
        if matches!(name, "behaviour" | "impl") && meta::atom(&term).is_none() {
            return unsupported(format!("a non-atom @{name}"));
        }
        let term = if DOCS.contains(&name) {
            // `preprocess_attribute/2`: a doc is a string, `false` or `nil`;
            // a keyword list is metadata, kept apart without replacing the doc.
            match &term {
                Term::Binary(_) => {}
                Term::Atom(atom) if atom == "false" || atom == "nil" => {}
                Term::List { items, tail: None }
                    if items.iter().all(|item| {
                        matches!(item, Term::Tuple(pair) if pair.len() == 2 && meta::atom(&pair[0]).is_some())
                    }) =>
                {
                    return Ok(());
                }
                _ => {
                    return unsupported(format!(
                        "@{name} set to anything but a string, false, nil or keyword metadata"
                    ));
                }
            }
            Term::tuple(vec![Term::int(line), term])
        } else {
            term
        };
        self.put(name, term, line);
        Ok(())
    }
}

fn validate_derive(term: &Term) -> Expanded<()> {
    match term {
        Term::List { items, tail: None } => {
            for item in items {
                validate_derive(item)?;
            }
            Ok(())
        }
        Term::Atom(protocol) if protocol == "Elixir.Inspect" => Ok(()),
        Term::Tuple(parts)
            if parts.len() == 2 && matches!(&parts[0], Term::Atom(p) if p == "Elixir.Inspect") =>
        {
            Ok(())
        }
        Term::Atom(protocol) => unsupported(format!("@derive for protocol {protocol}")),
        Term::Tuple(parts)
            if parts.len() == 2
                && let Term::Atom(protocol) = &parts[0] =>
        {
            unsupported(format!("@derive for protocol {protocol}"))
        }
        _ => unsupported("an invalid @derive declaration"),
    }
}

/// Compile-time module services shared by the evaluator and macros,
/// using the definitions available at the point where they execute.
pub(crate) fn host(module: &str, e: &Env) -> Rc<dyn exnative_eval::Host> {
    let host = Module {
        diagnostics: e.warnings.clone(),
        loader: e.loader.clone(),
        host: e.host.clone(),
        name: module.to_owned(),
        file: e.file.clone(),
        attributes: Rc::clone(&e.attributes),
        defined: Rc::clone(&e.defined),
        body_eval: Rc::clone(&e.body_eval),
        loaded: Rc::clone(&e.loaded),
        queries: e.queries.clone(),
        settings: e.settings.clone(),
        library: e.library.clone(),
    };
    Rc::new(host)
}

pub(crate) fn run(module: &str, e: &Env, value: &Term) -> Evaluated<Value> {
    let program = e
        .library
        .program()
        .with_lazy_modules(Rc::clone(&e.compiled))
        .with_deterministic_map_order(!matches!(
            e.library.host,
            crate::library::HostModules::Elixir(_)
        ))
        .with_host(host(module, e));
    evaluate_in(
        &program,
        module,
        value,
        &mut e.body_eval.bindings.borrow_mut(),
    )
}

/// `Macro.escape(value, generated: true)`: the code that builds `value`,
/// its outermost node marked generated. Range uses the ordinary map
/// representation. Other structs may provide their own escape function.
#[cfg(test)]
pub(crate) fn escape(value: &Term) -> Expanded<Term> {
    generated(quote(value)?)
}

/// A project struct with no custom escape function has the ordinary
/// map representation. Unknown tags can still have a custom escape.
pub(crate) fn escape_in(value: &Term, e: &Env) -> Expanded<Term> {
    generated(quote_in(value, e)?)
}

/// Like `quote`, also escaping nested project structs that define no
/// custom `__escape__/1`.
pub(crate) fn quote_in(value: &Term, e: &Env) -> Expanded<Term> {
    quote_term(value, Some(e))
}

fn generated(quoted: Term) -> Expanded<Term> {
    Ok(match quoted {
        Term::Tuple(mut parts) if parts.len() == 3 && list(&parts[1]).is_some() => {
            parts[1] = meta::prepend(&parts[1], "generated", Term::atom("true"));
            Term::Tuple(parts)
        }
        ast => ast,
    })
}

/// `do_escape/2`.
pub fn quote(value: &Term) -> Expanded<Term> {
    quote_term(value, None)
}

fn quote_term(value: &Term, env: Option<&Env>) -> Expanded<Term> {
    if let Some(captured) = attr_value::escape_ext_fun(value) {
        return Ok(captured);
    }
    let node = |name: &str, args: Vec<Term>| {
        Term::call(Term::atom(name), Term::list(vec![]), Term::list(args))
    };
    Ok(match value {
        Term::Tuple(items) if items.len() == 2 => Term::tuple(vec![
            quote_term(&items[0], env)?,
            quote_term(&items[1], env)?,
        ]),
        Term::Tuple(items) => node(
            "{}",
            items
                .iter()
                .map(|item| quote_term(item, env))
                .collect::<Expanded<_>>()?,
        ),
        Term::BitBinary { bytes, bits } => {
            let size = i64::from(*bits);
            let total = (bytes.len() - 1) * 8 + usize::from(*bits);
            let bit = |at: usize| (bytes[at / 8] >> (7 - at % 8)) & 1;
            let leading =
                (0..usize::from(*bits)).fold(0i64, |acc, at| (acc << 1) | i64::from(bit(at)));
            let rest: Vec<u8> = (0..bytes.len() - 1)
                .map(|byte| {
                    (0..8).fold(0u8, |acc, at| {
                        (acc << 1) | bit(usize::from(*bits) + byte * 8 + at)
                    })
                })
                .collect();
            debug_assert_eq!(usize::from(*bits) + rest.len() * 8, total);
            let segment = |value: Term, spec: Term| node("::", vec![value, spec]);
            node(
                "<<>>",
                vec![
                    segment(Term::int(leading), node("size", vec![Term::int(size)])),
                    segment(
                        Term::Binary(rest),
                        Term::Tuple(vec![
                            Term::atom("binary"),
                            Term::list(vec![]),
                            Term::atom("nil"),
                        ]),
                    ),
                ],
            )
        }
        Term::Map(entries) => {
            if let Some(Term::Atom(module)) = entries
                .iter()
                .find_map(|(key, value)| (meta::atom(key) == Some("__struct__")).then_some(value))
                && module != "Elixir.Range"
            {
                let ordinary = matches!(
                    module.as_str(),
                    "Elixir.MapSet"
                        | "Elixir.URI"
                        | "Elixir.Version"
                        | "Elixir.Date"
                        | "Elixir.Time"
                        | "Elixir.NaiveDateTime"
                        | "Elixir.DateTime"
                        | "Elixir.Duration"
                ) || env.is_some_and(|e| {
                    matches!(e.loaded.get(module), Some(Some(exports)) if !exports
                        .iter()
                        .any(|(name, arity)| name == "__escape__" && *arity == 1))
                        || (e.module.as_deref() == Some(module.as_str())
                            && !e
                                .defined
                                .borrow()
                                .contains_key(&("__escape__".to_owned(), 1)))
                });
                if !ordinary {
                    return unsupported(
                        "an attribute whose value is a struct, which may escape itself",
                    );
                }
            }
            let mut pairs = entries
                .iter()
                .map(|(key, value)| {
                    let pair = Value::tuple(vec![held(key)?, held(value)?]);
                    Ok((pair, key, value))
                })
                .collect::<Expanded<Vec<_>>>()?;
            pairs.sort_by(|(a, ..), (b, ..)| compare(a, b));
            let pairs = pairs
                .into_iter()
                .map(|(_, key, value)| {
                    Ok(Term::tuple(vec![
                        quote_term(key, env)?,
                        quote_term(value, env)?,
                    ]))
                })
                .collect::<Expanded<Vec<_>>>()?;
            node("%{}", pairs)
        }
        Term::List { items, tail } => {
            let mut quoted = items
                .iter()
                .map(|item| quote_term(item, env))
                .collect::<Expanded<Vec<_>>>()?;
            if let Some(tail) = tail {
                let last = quoted.pop().unwrap_or_else(|| Term::list(vec![]));
                quoted.push(node("|", vec![last, quote_term(tail, env)?]));
            }
            Term::list(quoted)
        }
        other => other.clone(),
    })
}

/// A term the escape compares, as the evaluator holds it.
fn held(term: &Term) -> Expanded<Value> {
    Value::from_term(term)
        .ok_or_else(|| crate::Stop::Unsupported("a term the evaluator cannot hold".into()))
}

/// `linify_with_context_counter/3` for an escaped value, which holds no
/// variable, alias or directive of the macro's context: every node with
/// metadata takes `line` unless it has one.
pub(crate) fn linify(ast: &Term, line: i64) -> Term {
    if line == 0 {
        return ast.clone();
    }
    match ast {
        Term::Tuple(parts) if parts.len() == 3 && list(&parts[1]).is_some() => {
            let meta = match meta::get(&parts[1], "line") {
                Some(_) => parts[1].clone(),
                None => meta::prepend(&parts[1], "line", Term::int(line)),
            };
            Term::Tuple(vec![linify(&parts[0], line), meta, linify(&parts[2], line)])
        }
        Term::Tuple(parts) if parts.len() == 2 => {
            Term::Tuple(vec![linify(&parts[0], line), linify(&parts[1], line)])
        }
        Term::List { items, tail } => Term::List {
            items: items.iter().map(|item| linify(item, line)).collect(),
            tail: tail.as_ref().map(|tail| Box::new(linify(tail, line))),
        },
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests;
