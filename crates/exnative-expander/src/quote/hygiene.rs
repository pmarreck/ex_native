// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_dispatch.erl (find_import/4 and find_imports/3,
// with elixir_quote.erl's trace_import_quoted/4) and
// lib/elixir/src/elixir_aliases.erl (expand/4).

//! What a quote's hygiene looks up in the environment it expands in: the
//! module the aliases name for an alias, and the imports of a call's name,
//! each lookup traced as Elixir traces it, which uses the alias or the
//! import.

use exnative_syntax::term::Term;

use crate::dispatch::concat;
use crate::lexical::{self, Mode};
use crate::meta::{self, atom};
use crate::state::Env;
use crate::{Expanded, unsupported};

/// `elixir_aliases:expand/4`, for the `alias` annotation of a quoted
/// alias: the module the environment's aliases expand it to, or `false`.
pub(super) fn alias_annotation(alias_meta: &Term, parts: &[Term], e: &Env) -> Expanded<Term> {
    if meta::get(alias_meta, "counter").is_some() {
        return unsupported("an alias of a macro's context in quote");
    }
    match meta::get(alias_meta, "alias") {
        // The aliases a macro defined, which no supported code defines.
        Some(Term::Atom(name)) if name == "false" => Ok(Term::atom("false")),
        Some(Term::Atom(name)) => Ok(Term::atom(name)),
        Some(_) => unsupported("an alias whose alias metadata is not an atom"),
        None => {
            let Some(first) = parts.first().and_then(atom) else {
                return Ok(Term::atom("false"));
            };
            let lookup = format!("Elixir.{first}");
            match e.aliases.iter().find(|(new, _)| *new == lookup) {
                Some((_, module)) => {
                    // `{alias_expansion, ...}`: the alias is used.
                    e.tracker.borrow_mut().alias_dispatch(&lookup);
                    let mut all = vec![Term::atom(module)];
                    all.extend(parts[1..].iter().cloned());
                    Ok(Term::atom(&concat(&all)?))
                }
                None => Ok(Term::atom("false")),
            }
        }
    }
}

/// `elixir_dispatch:find_imports/3`: the arity and module of each import of
/// `name`, by arity. Two modules that import one arity stop the expander.
pub(super) fn find_imports(name: &str, e: &Env) -> Expanded<Vec<(usize, String)>> {
    let mut found: Vec<(usize, String)> = Vec::new();
    for (module, set) in e.functions.iter().chain(e.macros.iter()) {
        for (import, arity) in set.iter() {
            if import != name {
                continue;
            }
            if found.iter().any(|(a, other)| a == arity && other != module) {
                return unsupported("a quoted call whose import two modules give");
            }
            if !found.iter().any(|(a, _)| a == arity) {
                found.push((*arity, module.clone()));
            }
        }
    }
    found.sort();
    Ok(found)
}

/// `trace_import_quoted/4`: each module's imports of `name`, used.
pub(super) fn trace_imports(imports: &[(usize, String)], name: &str, e: &Env) {
    let mut modules: Vec<&String> = imports.iter().map(|(_, module)| module).collect();
    modules.dedup();
    for module in modules {
        let arities: Vec<usize> = imports
            .iter()
            .filter(|(_, other)| other == module)
            .map(|(arity, _)| *arity)
            .collect();
        e.tracker.borrow_mut().import_quoted(module, name, &arities);
    }
}

/// `elixir_dispatch:find_import/4`: the module that imports `name/arity`,
/// traced as a dispatch through its import.
pub(super) fn find_import(
    call_meta: &Term,
    name: &str,
    arity: usize,
    e: &Env,
) -> Expanded<Option<String>> {
    if meta::get(call_meta, "imports").is_some() {
        return unsupported("a quoted capture of a call quoted with its imports");
    }
    let find = |imports: &crate::state::Imports| -> Vec<String> {
        imports
            .iter()
            .filter(|(_, set)| set.iter().any(|(n, a)| n == name && *a == arity))
            .map(|(module, _)| module.clone())
            .collect()
    };
    match (find(&e.functions).as_slice(), find(&e.macros).as_slice()) {
        ([], []) => Ok(None),
        ([receiver], []) => {
            e.tracker
                .borrow_mut()
                .import_dispatch(receiver, name, arity, lexical::mode(e));
            Ok(Some(receiver.clone()))
        }
        ([], [receiver]) => {
            e.tracker
                .borrow_mut()
                .import_dispatch(receiver, name, arity, Mode::Compile);
            Ok(Some(receiver.clone()))
        }
        _ => unsupported("a quoted capture whose import two modules give"),
    }
}
