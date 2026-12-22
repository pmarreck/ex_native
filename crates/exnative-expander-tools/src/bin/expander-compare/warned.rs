//! The warnings of each program the expander expands whole, against those
//! pinned Elixir's expansion emitted as it compiled the program (the
//! oracle's `programs/NAME.etf.warnings`, tests/expander/oracle.exs).
//!
//! A warning belongs to the expander when the module that words it is one
//! of Elixir's expansion or `Module.Types`, whose infer/7 the expander
//! follows as a module's expansion ends (`EXPANSION`); the type checker's
//! own warnings do not go through `file_warn/4`, which the oracle records.
//! A warning from any other module fails the comparison until it is
//! placed. Of the expander's, those whose reason
//! it emits (crates/exnative-expander/src/warnings.rs) must be exactly its
//! own, in Elixir's order, at Elixir's positions and spans, with Elixir's
//! message and in the same function; a program with others has warnings
//! the expander does not emit yet. The programs whose every warning the
//! expander emits as Elixir does, and that have one, are those --warned
//! lists, and each reason the expander warns for must be among theirs.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use exnative_expander::warnings::{Reason, Warning, Warnings};
use exnative_syntax::diff::elixir_like;
use exnative_syntax::etf;
use exnative_syntax::term::Term;

/// The modules of Elixir's expansion that warn through
/// `elixir_errors:file_warn/4`, and `Module.Types`, whose infer/7 warns of
/// unused private functions through it (undefined.rs).
const EXPANSION: &[&str] = &[
    "Elixir.Module.Types",
    "elixir_bitstring",
    "elixir_clauses",
    "elixir_def",
    "elixir_dispatch",
    "elixir_env",
    "elixir_expand",
    "elixir_fn",
    "elixir_import",
    "elixir_lexical",
    "elixir_map",
    "elixir_module",
];

#[derive(Default)]
pub struct Tally {
    /// Programs compared: every module expanded and matching.
    pub compared: usize,
    /// Programs with a warning whose every warning the expander emits as
    /// Elixir does.
    pub warned: Vec<String>,
    /// Programs whose warnings the expander does not reproduce yet, by why.
    pub unsupported: BTreeMap<String, Vec<String>>,
    pub failures: Vec<String>,
    /// The reasons of the programs in `warned`.
    covered: BTreeSet<Reason>,
}

/// Compares the warnings of `program`, recorded in `dir/kind` (`programs`
/// or `rejects`): one all of whose modules matched, or one the expander
/// rejects as Elixir does.
pub fn compare(dir: &Path, kind: &str, program: &str, ours: &Warnings, tally: &mut Tally) {
    tally.compared += 1;
    if kind == "programs" {
        match compare_checker(dir, program, ours) {
            Ok(()) => tally
                .covered
                .extend(ours.checker.iter().filter_map(|w| w.reason)),
            Err(message) => tally.failures.push(format!("{program}: {message}")),
        }
    }
    let path = dir
        .join(kind)
        .join(format!("{}.etf.warnings", program.replace('/', "_")));
    let recorded = match read(&path) {
        Ok(recorded) => recorded,
        Err(message) => return tally.failures.push(format!("{program}: {message}")),
    };
    let mut expected = Vec::new();
    let mut missing = None;
    for (emitter, name, term) in recorded {
        if !EXPANSION.contains(&emitter.as_str()) {
            let why = format!(
                "Elixir warns from {emitter} ({name}), which is not one of Elixir's expansion"
            );
            return tally.failures.push(format!("{program}: {why}"));
        }
        match Reason::ALL
            .iter()
            .find(|r| r.emitter() == emitter && r.name() == name)
        {
            Some(&reason) => expected.push((reason, term)),
            None => missing = missing.or(Some(format!("a warning of {emitter} for {name}"))),
        }
    }
    if let Some(why) = &ours.unsupported {
        return tally
            .unsupported
            .entry(why.clone())
            .or_default()
            .push(program.to_owned());
    }
    let actual: Vec<Term> = ours.list.iter().map(term).collect();
    let count = expected.len().max(actual.len());
    for at in 0..count {
        let (expected, actual) = (expected.get(at).map(|(_, t)| t), actual.get(at));
        if expected != actual {
            let show = |t: Option<&Term>| t.map_or("none".to_owned(), elixir_like);
            return tally.failures.push(format!(
                "{program}: warning {}: Elixir {}, ours {}",
                at + 1,
                show(expected),
                show(actual)
            ));
        }
    }
    match missing {
        Some(why) => tally
            .unsupported
            .entry(why)
            .or_default()
            .push(program.to_owned()),
        None if !expected.is_empty() => {
            tally
                .covered
                .extend(expected.iter().map(|(reason, _)| *reason));
            tally.warned.push(program.to_owned());
        }
        None => {}
    }
}

/// Each reason the expander warns for must be among those of a program it
/// warns for as Elixir does.
pub fn check_coverage(tally: &mut Tally) {
    for reason in Reason::ALL {
        if !tally.covered.contains(reason) {
            tally.failures.push(format!(
                "the expander warns for {} of {}, which no program it warns for as Elixir does covers",
                reason.name(),
                reason.emitter()
            ));
        }
    }
}

/// A warning as the oracle records it: `{emitter, reason, file, position,
/// span, message, site}`.
fn term(warning: &Warning) -> Term {
    let position = match warning.column {
        Some(column) => Term::tuple(vec![Term::int(warning.line), Term::int(column)]),
        None => Term::int(warning.line),
    };
    let span = match warning.span {
        Some((line, column)) => Term::tuple(vec![Term::int(line), Term::int(column)]),
        None => Term::atom("nil"),
    };
    let site = match &warning.site {
        Some((module, function, arity)) => Term::tuple(vec![
            Term::atom(module),
            Term::atom(function),
            Term::int(*arity as i64),
        ]),
        None => Term::atom("nil"),
    };
    Term::tuple(vec![
        Term::atom(warning.reason.emitter()),
        Term::atom(warning.reason.name()),
        Term::Binary(warning.file.clone().into_bytes()),
        position,
        span,
        Term::Binary(warning.message.clone().into_bytes()),
        site,
    ])
}

/// A separate check of diagnostics delivered after expansion. Sorting
/// removes scheduler order while keeping duplicates and exact locations.
fn compare_checker(dir: &Path, program: &str, ours: &Warnings) -> Result<(), String> {
    let path = dir
        .join("programs")
        .join(format!("{}.etf.checker", program.replace('/', "_")));
    let bytes =
        std::fs::read(&path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let expected =
        etf::decode(&bytes).map_err(|error| format!("invalid checker diagnostics: {error:?}"))?;
    let mut sorted = ours.checker.iter().collect::<Vec<_>>();
    sorted.sort_by_key(|warning| (warning.line, warning.column, &warning.message));
    let actual = Term::list(
        sorted
            .iter()
            .map(|warning| {
                Term::tuple(vec![
                    Term::int(warning.line),
                    warning.column.map_or_else(|| Term::atom("nil"), Term::int),
                    Term::atom("nil"),
                    Term::binary(&warning.message),
                ])
            })
            .collect(),
    );
    if actual != expected {
        return Err(format!(
            "checker warnings: Elixir {}, ours {}",
            elixir_like(&expected),
            elixir_like(&actual)
        ));
    }
    Ok(())
}

/// The recorded warnings: each its emitter, its reason's name and itself.
fn read(path: &Path) -> Result<Vec<(String, String, Term)>, String> {
    let bytes =
        std::fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let term = etf::decode(&bytes)
        .map_err(|error| format!("cannot decode {}: {error:?}", path.display()))?;
    let Term::List { items, tail: None } = term else {
        return Err(format!("{} does not hold a list", path.display()));
    };
    items
        .into_iter()
        .map(|item| match &item {
            Term::Tuple(fields) if fields.len() == 7 => match (&fields[0], &fields[1]) {
                (Term::Atom(emitter), Term::Atom(name)) => {
                    Ok((emitter.clone(), name.clone(), item.clone()))
                }
                _ => Err(format!(
                    "{} holds a warning without its emitter and reason",
                    path.display()
                )),
            },
            _ => Err(format!(
                "{} holds an entry that is not a warning",
                path.display()
            )),
        })
        .collect()
}
