// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_module.erl, lib/elixir/src/elixir_def.erl,
// lib/elixir/src/elixir_import.erl and lib/elixir/src/elixir_erl.erl.

//! The module checks and debug info produced after storing its definitions.

use std::collections::BTreeMap;

use exnative_syntax::term::Term;

use crate::functions::Definition;
use crate::meta::{atom, list};
use crate::reachable::unreachable;
use crate::state::Env;
use crate::{Expanded, defstruct, module_error, quoted, undefined, unsupported, worded};

/// The `{:elixir_v1, info, specs}` payload `elixir_module:compile/7` builds
/// and `elixir_erl` writes, including the persisted protocol attributes.
pub(super) fn payload(
    meta: &Term,
    module: &str,
    e: &Env,
    definitions: BTreeMap<(String, usize), Definition>,
    implementation: Option<&super::Implementation>,
    exception: Option<&super::exception::Exception>,
    mut specs: super::specs::Specs,
) -> Expanded<Term> {
    let file = e.file.as_ref();
    // `elixir_def:fetch_definitions/2` sorts the definitions and collects
    // them in reverse. The map orders names by their bytes, as Erlang
    // orders atoms.
    // A head no clause followed Elixir logs as it fetches the definitions,
    // in their order, and leaves out.
    for ((name, arity), definition) in &definitions {
        if definition.clauses.is_empty() {
            let kind = &definition.kind;
            let message =
                format!("implementation not provided for predefined {kind} {name}/{arity}");
            module_error(&definition.meta, e, worded("function_head", message))?;
        }
    }
    // `elixir_import:ensure_no_local_conflict/3`, over the fetched
    // definitions in the reverse order they collect in: an imported
    // function or macro a function called conflicts with a local
    // definition of its name and arity.
    let imported = e.imported.borrow().clone();
    for ((name, arity), definition) in definitions.iter().rev() {
        if !definition.clauses.is_empty()
            && let Some(receiver) = imported.get(&(name.clone(), *arity))
        {
            let message = quoted::to_string(&Term::atom(receiver)).map(|receiver| {
                format!("imported {receiver}.{name}/{arity} conflicts with local function")
            });
            module_error(&definition.meta, e, worded("import_conflict", message))?;
        }
    }
    // `compile_error_if_tainted/2`: a module that logged an error fails
    // here, before the type checker runs; `compile_module` rejects it for
    // its errors, so no payload is built.
    if !e.errors.borrow().is_empty() {
        return Ok(Term::atom("nil"));
    }
    // `Module.Types.infer/7` logs each local call no definition answers,
    // and warns of each private definition no public one reaches.
    let checked = definitions.iter().map(|((name, arity), definition)| {
        (
            name.as_str(),
            *arity,
            definition.kind.as_str(),
            &definition.meta,
            definition.clauses.as_slice(),
        )
    });
    let hook = e
        .attributes
        .borrow()
        .on_load()
        .map(|name| (name.to_owned(), 0));
    if let Some(key) = &hook {
        let location = Term::keywords(vec![("line", Term::int(crate::meta::line(meta)))]);
        match definitions.get(key) {
            Some(def) if matches!(def.kind.as_str(), "def" | "defp") => {}
            Some(_) => {
                let message = format!(
                    "macro {}/0 given to @on_load (only functions are supported)",
                    key.0
                );
                module_error(&location, e, worded("bad_macro", message))?;
                return Ok(Term::atom("nil"));
            }
            None => {
                let message = format!("undefined function {}/0 given to @on_load", key.0);
                module_error(&location, e, worded("undefined_function", message))?;
                return Ok(Term::atom("nil"));
            }
        }
        e.used_private.borrow_mut().insert(key.clone());
    }
    undefined::check(module, checked, &e.used_private.borrow(), e)?;
    let unreachable = unreachable(definitions.iter().map(|(key, definition)| {
        let (name, arity) = key;
        // A private loader is also a root, including its private callees.
        // Keep its actual visibility in the definitions and exports.
        (
            name.as_str(),
            *arity,
            if hook.as_ref() == Some(key) {
                "def"
            } else {
                definition.kind.as_str()
            },
            definition.clauses.as_slice(),
        )
    }));
    let defined = |name: &str, arity: usize| {
        definitions
            .get(&(name.to_owned(), arity))
            .is_some_and(|definition| !definition.clauses.is_empty())
    };
    let compile_opts = e.attributes.borrow().compile_opts(defined, &unreachable)?;
    crate::warnings::apply_options(e, module, &compile_opts);
    crate::warnings::check_clauses(e, &definitions, &unreachable, &compile_opts);
    if let Some(implementation) = implementation {
        specs.add_implementation(meta, implementation)?;
    }
    let defines_behaviour = specs.defines_behaviour();
    if defines_behaviour && definitions.contains_key(&("behaviour_info".into(), 1)) {
        return unsupported("explicit behaviour_info/1 alongside callback declarations");
    }
    let specs = specs.finish(&definitions, &unreachable)?;
    // All borrowers are done. Move the expanded bodies into the final
    // payload instead of recursively copying every clause and dropping
    // the original trees. Mid-expansion macro snapshots still need copies.
    #[cfg(test)]
    SNAPSHOT_DEFINITIONS.set(SNAPSHOT_DEFINITIONS.get() + definitions.len());
    let entries = definitions
        .into_iter()
        .rev()
        .filter(|(_, definition)| !definition.clauses.is_empty())
        .map(|((name, arity), definition)| {
            entry(
                name,
                arity,
                definition.kind,
                definition.meta,
                definition.clauses,
            )
        })
        .collect();
    // `warn_unused_attributes/4`, once the module is compiled.
    e.attributes.borrow().warn_unused(e);
    let unreachable = unreachable
        .into_iter()
        .map(|(name, arity)| Term::tuple(vec![Term::atom(&name), Term::int(arity as i64)]))
        .collect();
    let empty = || Term::list(vec![]);
    let mut persisted = e.attributes.borrow().persisted();
    let mut impls = exception.map_or_else(Vec::new, |ex| ex.impls(file));
    impls.extend_from_slice(&e.attributes.borrow().impls);
    let info = Term::Map(vec![
        (Term::atom("after_verify"), empty()),
        (Term::atom("anno"), module_annotation(meta)),
        (
            Term::atom("attributes"),
            match (implementation, exception) {
                (None, None) => Term::list(persisted),
                (Some(implementation), None) => implementation.attributes(persisted),
                (None, Some(_)) => {
                    persisted.insert(
                        0,
                        Term::tuple(vec![
                            Term::atom("behaviour"),
                            Term::atom("Elixir.Exception"),
                        ]),
                    );
                    Term::list(persisted)
                }
                (Some(_), Some(_)) => {
                    return unsupported("an exception defined in a protocol implementation");
                }
            },
        ),
        (Term::atom("compile_opts"), compile_opts),
        (
            Term::atom("defines_behaviour"),
            Term::atom(if defines_behaviour { "true" } else { "false" }),
        ),
        (Term::atom("definitions"), Term::list(entries)),
        (Term::atom("deprecated"), empty()),
        (Term::atom("file"), Term::binary(file)),
        (Term::atom("impls"), Term::list(impls)),
        (Term::atom("module"), Term::atom(module)),
        (Term::atom("relative_file"), Term::binary(&e.relative_file)),
        (Term::atom("struct"), defstruct::info(e)),
        (Term::atom("unreachable"), Term::list(unreachable)),
    ]);
    Ok(Term::tuple(vec![Term::atom("elixir_v1"), info, specs]))
}

/// The payload's entries of the definitions that have clauses,
/// `{{name, arity}, kind, meta, clauses}`, in the reverse order
/// `elixir_def:fetch_definitions/2` collects them in.
pub(crate) fn entries(definitions: &BTreeMap<(String, usize), Definition>) -> Vec<Term> {
    #[cfg(test)]
    SNAPSHOT_DEFINITIONS.set(SNAPSHOT_DEFINITIONS.get() + definitions.len());
    definitions
        .iter()
        .rev()
        .filter(|(_, definition)| !definition.clauses.is_empty())
        .map(|((name, arity), definition)| {
            entry(
                name.clone(),
                *arity,
                definition.kind.clone(),
                definition.meta.clone(),
                definition.clauses.clone(),
            )
        })
        .collect()
}

fn entry(name: String, arity: usize, kind: String, meta: Term, clauses: Vec<Term>) -> Term {
    Term::tuple(vec![
        Term::tuple(vec![Term::Atom(name), Term::int(arity as i64)]),
        Term::Atom(kind),
        meta,
        Term::list(clauses),
    ])
}

// A generated module carries a tagged annotation. Its types and specs
// keep just their source positions, even when quoted by the same macro.
fn module_annotation(meta: &Term) -> Term {
    let position = annotation(meta);
    if list(meta).unwrap_or_default().iter().any(|item| {
        matches!(item, Term::Tuple(pair) if matches!(pair.as_slice(),
            [key, value] if atom(key) == Some("generated") && atom(value) == Some("true")))
    }) {
        Term::keywords(vec![
            ("generated", Term::atom("true")),
            ("location", position),
        ])
    } else {
        position
    }
}

/// Use the last line and column in the metadata.
pub(super) fn annotation(meta: &Term) -> Term {
    let (mut line, mut column) = (Term::int(0), None);
    for item in list(meta).unwrap_or_default() {
        match item {
            Term::Tuple(pair) if pair.len() == 2 => match (atom(&pair[0]), &pair[1]) {
                (Some("line"), value @ Term::Integer(_)) => line = value.clone(),
                (Some("column"), value @ Term::Integer(_)) => column = Some(value.clone()),
                _ => {}
            },
            _ => {}
        }
    }
    match column {
        Some(column) => Term::tuple(vec![line, column]),
        None => line,
    }
}

#[cfg(test)]
thread_local! {
    static SNAPSHOT_DEFINITIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[test]
fn ordinary_definitions_need_only_the_final_payload() {
    use crate::definitions::{Expansion, expand_file};
    use exnative_syntax::parse::{Options, string_to_quoted};
    use std::fmt::Write as _;

    for count in [1, 16, 64] {
        let mut source = String::from("defmodule Linear do\n");
        for i in 0..count {
            writeln!(source, "  def f{i}(x), do: x + {i}").unwrap();
        }
        source.push_str("end");
        let forms = string_to_quoted(&source, "linear.ex", Options::default()).unwrap();
        SNAPSHOT_DEFINITIONS.set(0);
        let Expansion::Modules { modules, .. } = expand_file(&forms, "linear.ex").unwrap() else {
            panic!("valid definitions rejected")
        };
        assert_eq!(modules.len(), 1);
        assert!(modules[0].payload.is_ok());
        assert_eq!(modules[0].exports.as_ref().unwrap().len(), count);
        assert_eq!(SNAPSHOT_DEFINITIONS.get(), count);
    }
}
