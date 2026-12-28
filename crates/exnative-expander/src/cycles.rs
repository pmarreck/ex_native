// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_clauses.erl (store_cycles/3, validate_cycles/4,
// recur_cycles/8 and format_error/1's recursive clause).

//! Variables a pattern defines in terms of one another. Each `=` inside a
//! pattern matches its sides against the same value, so a variable one side
//! defines depends on those its sibling sides define. A pattern whose
//! variables depend on themselves, as in `x = {x}`, can never match:
//! Elixir rejects it once the pattern is expanded.

use std::collections::{BTreeMap, BTreeSet};

use exnative_syntax::term::Term;

use crate::state::{Var, Vars};
use crate::{Expanded, file_error, unsupported, worded};

/// What a variable depends on: each variable a sibling side defines, or
/// `Error` where two sides made it depend on the same one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Edge {
    Sibling,
    Error,
}

/// Erlang iterates a map of more than 32 keys in its hashes' order, which
/// decides which cycle Elixir reports first.
const ORDERED_KEYS: usize = 32;

/// Elixir's `{Cycles, SkipList}`, kept in a match's `prematch`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cycles {
    graph: BTreeMap<Var, BTreeMap<Var, Edge>>,
    /// The variables some side sees as defined together, which point to
    /// one another by construction: the most recent first.
    skip: Vec<BTreeSet<Var>>,
}

impl Cycles {
    /// `store_cycles/3`: the variables each side of a parallel match
    /// defines (`writes`), each depending on what the others define.
    pub fn store(&mut self, writes: &[Vars]) {
        let mut before: BTreeSet<&Var> = BTreeSet::new();
        for (at, write) in writes.iter().enumerate() {
            let mut depends: BTreeSet<&Var> = before.clone();
            depends.extend(writes[at + 1..].iter().flat_map(|w| w.keys()));
            for var in write.keys() {
                let edges = self.graph.entry(var.clone()).or_default();
                for &other in &depends {
                    edges
                        .entry(other.clone())
                        .and_modify(|edge| *edge = Edge::Error)
                        .or_insert(Edge::Sibling);
                }
            }
            if depends.len() > 1 {
                self.skip.insert(0, depends.into_iter().cloned().collect());
            }
            before.extend(write.keys());
        }
    }

    /// `validate_cycles/4`: a variable that depends on itself rejects the
    /// file at `meta`, with `code`, the pattern as Elixir writes it.
    pub fn validate(&self, meta: &Term, code: impl FnOnce() -> Option<String>) -> Expanded<()> {
        if self.graph.len() > ORDERED_KEYS
            || self.graph.values().any(|edges| edges.len() > ORDERED_KEYS)
            || self.skip.iter().any(|skip| skip.len() > ORDERED_KEYS)
        {
            return unsupported(
                "a pattern of more than 32 variables, which Erlang's maps visit in their hashes' order",
            );
        }
        let mut seen = BTreeMap::new();
        for current in self.graph.keys() {
            seen = match self.recur(current, None, seen) {
                Ok(seen) => seen,
                Err(Found::Cycle(vars)) => return recursive(meta, vars, code),
                Err(Found::Missing) => {
                    return unsupported("a variable a pattern depends on that it does not define");
                }
            };
        }
        Ok(())
    }

    /// `recur_cycles/8` from `current`, reached from `source`, with the
    /// variables `seen` so far: `true` for those on the path.
    fn recur(
        &self,
        current: &Var,
        source: Option<&Var>,
        seen: BTreeMap<Var, bool>,
    ) -> Result<BTreeMap<Var, bool>, Found> {
        if seen.contains_key(current) {
            return Ok(seen);
        }
        let depends = self.graph.get(current).ok_or(Found::Missing)?;
        if depends.contains_key(current) {
            return Err(Found::Cycle(vec![current.clone()]));
        }
        // A variable defined together with this one, and that this one
        // depends on, is skipped once; one it does not, always.
        let (mut once, mut always) = (BTreeSet::new(), Vec::new());
        for skip in self.skip.iter().filter(|skip| skip.contains(current)) {
            for key in skip {
                if depends.contains_key(key) {
                    once.insert(key);
                } else {
                    always.push(key);
                }
            }
        }
        let mut next: BTreeMap<Var, bool> =
            always.into_iter().map(|key| (key.clone(), false)).collect();
        next.extend(seen.iter().map(|(key, &on_path)| (key.clone(), on_path)));
        next.insert(current.clone(), true);
        for (key, edge) in depends {
            if *edge == Edge::Error {
                return Err(Found::Cycle(vec![current.clone(), key.clone()]));
            }
            if Some(key) == source || once.contains(key) {
                continue;
            }
            if seen.get(key) == Some(&true) {
                let mut vars = vec![current.clone()];
                vars.extend(seen.keys().cloned());
                return Err(Found::Cycle(vars));
            }
            next = self.recur(key, Some(current), next)?;
        }
        Ok(next)
    }
}

/// How a traversal ends early.
enum Found {
    /// The variables of a cycle.
    Cycle(Vec<Var>),
    /// A variable the graph does not hold, which Elixir would crash on.
    Missing,
}

/// `format_error({recursive, Vars, TypeExpr})`, rejecting the file.
fn recursive(
    meta: &Term,
    mut vars: Vec<Var>,
    code: impl FnOnce() -> Option<String>,
) -> Expanded<()> {
    vars.sort();
    // `meta::var_context` writes the context of a variable no macro
    // defined as `:nil`.
    if vars.iter().any(
        |(_, context)| !matches!(context, crate::meta::VarContext::Atom(name) if name == "nil"),
    ) {
        return unsupported("a cycle of variables a macro defined");
    }
    let names: Vec<String> = vars.iter().map(|(name, _)| format!("\"{name}\"")).collect();
    let cycle = match names.as_slice() {
        [var] => format!("the variable {var} depends on itself through the pattern"),
        [first, second] => format!("the variable {first} depends on {second} through the pattern"),
        _ => format!("the following variables form a cycle: {}", names.join(", ")),
    };
    let message =
        code().map(|code| format!("cyclic variable definition in patterns:\n\n{code}\n\n{cycle}"));
    file_error(meta, worded("recursive", message))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn var(name: &str) -> Var {
        (name.to_owned(), crate::meta::VarContext::Atom("nil".into()))
    }

    fn write(names: &[&str]) -> Vars {
        names.iter().map(|name| (var(name), 0)).collect()
    }

    fn cycle(writes: &[&[&str]]) -> Option<Vec<String>> {
        let mut cycles = Cycles::default();
        let writes: Vec<Vars> = writes.iter().map(|names| write(names)).collect();
        cycles.store(&writes);
        let mut seen = BTreeMap::new();
        for current in cycles.graph.keys() {
            seen = match cycles.recur(current, None, seen) {
                Ok(seen) => seen,
                Err(Found::Cycle(mut vars)) => {
                    vars.sort();
                    return Some(vars.into_iter().map(|(name, _)| name).collect());
                }
                Err(Found::Missing) => panic!("missing variable"),
            };
        }
        None
    }

    #[test]
    fn a_variable_on_both_sides_depends_on_itself() {
        // x = {x}
        assert_eq!(cycle(&[&["x"], &["x"]]), Some(vec!["x".to_owned()]));
    }

    #[test]
    fn variables_defined_together_are_skipped() {
        // {{a} = b} = c: the outer match sees a and b defined together.
        let mut cycles = Cycles::default();
        cycles.store(&[write(&["b"]), write(&["a"])]);
        cycles.store(&[write(&["c"]), write(&["a", "b"])]);
        assert!(cycles.validate(&Term::list(vec![]), || None).is_ok());
    }

    #[test]
    fn a_longer_cycle_names_every_variable() {
        // [a = b, b = c, c = a], as Elixir stores its three matches.
        let mut cycles = Cycles::default();
        cycles.store(&[write(&["b"]), write(&["a"])]);
        cycles.store(&[write(&["c"]), write(&["b"])]);
        cycles.store(&[write(&["a"]), write(&["c"])]);
        let mut seen = BTreeMap::new();
        let mut found = None;
        for current in cycles.graph.keys() {
            match cycles.recur(current, None, seen.clone()) {
                Ok(next) => seen = next,
                Err(Found::Cycle(vars)) => {
                    found = Some(vars);
                    break;
                }
                Err(Found::Missing) => panic!("missing variable"),
            }
        }
        let mut vars = found.expect("a cycle");
        vars.sort();
        assert_eq!(vars, vec![var("a"), var("b"), var("c")]);
    }

    /// Patterns expanded from source, as the comparison expands its
    /// programs.
    mod expanded {
        use exnative_syntax::parse::{Options, string_to_quoted};

        use crate::expand_file;

        fn expand(source: &str) -> crate::Expansion {
            let options = Options {
                columns: true,
                token_metadata: true,
            };
            let quoted = string_to_quoted(source, "cycles.ex", options).expect("parses");
            expand_file(&quoted, "cycles.ex").expect("expands")
        }

        #[test]
        fn a_definition_whose_variable_depends_on_itself_is_rejected() {
            let crate::Expansion::Rejected(rejection) =
                expand("defmodule M do\n  def run(x = {x}), do: x\nend\n")
            else {
                panic!("accepted");
            };
            let error = &rejection.errors[0];
            assert_eq!((error.line, error.column), (2, Some(7)));
            assert_eq!(
                error.message.as_deref(),
                Some(
                    "cyclic variable definition in patterns:\n\nrun(x = {x})\n\nthe variable \"x\" depends on itself through the pattern"
                )
            );
        }

        #[test]
        fn variables_a_side_defines_together_are_accepted() {
            let source = "defmodule M do\n  def run({{a} = b} = c), do: {a, b, c}\n  def map(%{x: x} = m), do: {x, m}\nend\n";
            assert!(matches!(expand(source), crate::Expansion::Modules { .. }));
        }

        #[test]
        fn a_match_in_a_body_names_its_pattern() {
            let source = "defmodule M do\n  def run(value) do\n    (x = y = {x, y}) = value\n    x\n  end\nend\n";
            let crate::Expansion::Rejected(rejection) = expand(source) else {
                panic!("accepted");
            };
            let error = &rejection.errors[0];
            assert_eq!((error.line, error.column), (3, Some(22)));
            assert_eq!(
                error.message.as_deref(),
                Some(
                    "cyclic variable definition in patterns:\n\nx = y = {x, y}\n\nthe variable \"x\" depends on itself through the pattern"
                )
            );
        }
    }
}
