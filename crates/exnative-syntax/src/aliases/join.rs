//! Joins the alias fact table with the remote calls and structs of the
//! expanded program, by where each was written. Until our expander exists,
//! the expanded program is the current frontend's exchange, whose nodes carry
//! their source position. A fact and a node at the same site name the same
//! module, except where the compiler rewrote the call: Elixir rewrites some
//! calls into Erlang ones (`elixir_rewrite.erl`, read as written in
//! `aliases/rewrites.rs`), ExNative's frontend lowers some into its own, and
//! a macro's expansion can put a call of another module
//! at the site of the call it expanded within, without an end position of
//! its own (`first..last//step` expands to `Range.new/3`). Any other
//! disagreement is a conflict.

use super::rewrites::{Rewrite, Rewrites};
use super::table::{Site, Table};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Call,
    Struct,
}

/// A remote call or a struct of the expanded program.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub kind: Kind,
    /// The module as the exchange writes it: `Elixir.` is left out of call
    /// modules and kept in struct modules.
    pub module: String,
    pub name: String,
    pub arity: usize,
    pub file: usize,
    pub line: usize,
    pub column: usize,
    /// The node has an end position. The exchange gives one to each call
    /// written in a program's own files, and none to a call a macro's
    /// expansion generated there, nor to any node of a library file.
    pub written: bool,
}

impl Node {
    /// The module as an atom: an alias-like name without `Elixir.` gains it.
    pub fn module_atom(&self) -> String {
        let alias_like = self.module.starts_with(|c: char| c.is_ascii_uppercase());
        if alias_like && !self.module.starts_with("Elixir.") {
            format!("Elixir.{}", self.module)
        } else {
            self.module.clone()
        }
    }

    fn site(&self) -> Site {
        (self.file, self.line, self.column)
    }
}

/// How a node met the facts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// A fact at its site names its module.
    Confirmed,
    /// Elixir inlined the call the fact names into this Erlang call.
    Rewritten,
    /// Generated at the site of another node, which a fact confirms.
    Generated,
    /// No fact at its site: an Erlang module, an imported call, an access or
    /// other code that wrote no alias there.
    WithoutFact,
    Conflict,
}

#[derive(Debug, Default)]
pub struct Report {
    pub confirmed: usize,
    pub rewritten: usize,
    pub generated: usize,
    pub without_fact: usize,
    /// Facts of calls and structs that met no node: calls the compiler
    /// inlined or folded away.
    pub facts_without_node: usize,
    pub conflicts: Vec<(Node, Vec<String>)>,
    /// The rewrites that explained a node.
    pub rewrites_used: HashSet<Rewrite>,
}

/// The one module the facts at a site name, unless they disagree.
fn single<'a>(modules: &[&'a str]) -> Option<&'a str> {
    match modules {
        [module] => Some(module),
        _ => None,
    }
}

/// Joins `nodes` with the call and struct facts of `table` by site.
pub fn join(table: &Table, nodes: &[Node], rewrites: &Rewrites) -> Report {
    let (calls, structs) = table.sites();
    let facts_at = |node: &Node| match node.kind {
        Kind::Call => calls.get(&node.site()),
        Kind::Struct => structs.get(&node.site()),
    };
    // What each node meets on its own; a disagreement waits until every
    // confirmed site is known.
    let first: Vec<Option<Outcome>> = nodes
        .iter()
        .map(
            |node| match facts_at(node).map(|modules| (modules, single(modules))) {
                None => Some(Outcome::WithoutFact),
                Some((_, Some(module))) if module == node.module_atom() => Some(Outcome::Confirmed),
                Some((_, Some(module)))
                    if rewrites
                        .find(module, &node.module, &node.name, node.arity)
                        .is_some() =>
                {
                    Some(Outcome::Rewritten)
                }
                Some(_) => None,
            },
        )
        .collect();
    let confirmed: HashSet<(Kind, Site)> = nodes
        .iter()
        .zip(&first)
        .filter(|(_, outcome)| **outcome == Some(Outcome::Confirmed))
        .map(|(node, _)| (node.kind, node.site()))
        .collect();
    let mut report = Report::default();
    let mut met: HashSet<(Kind, Site)> = HashSet::new();
    for (node, outcome) in nodes.iter().zip(first) {
        let outcome = outcome.unwrap_or_else(|| {
            if !node.written && confirmed.contains(&(node.kind, node.site())) {
                Outcome::Generated
            } else {
                Outcome::Conflict
            }
        });
        if outcome != Outcome::WithoutFact {
            met.insert((node.kind, node.site()));
        }
        match outcome {
            Outcome::Confirmed => report.confirmed += 1,
            Outcome::Rewritten => {
                report.rewritten += 1;
                let module = facts_at(node).and_then(|modules| single(modules));
                if let Some(rewrite) = module
                    .and_then(|module| rewrites.find(module, &node.module, &node.name, node.arity))
                {
                    report.rewrites_used.insert(rewrite.clone());
                }
            }
            Outcome::Generated => report.generated += 1,
            Outcome::WithoutFact => report.without_fact += 1,
            Outcome::Conflict => {
                let modules = facts_at(node)
                    .map(|modules| modules.iter().map(|m| (*m).to_owned()).collect())
                    .unwrap_or_default();
                report.conflicts.push((node.clone(), modules));
            }
        }
    }
    let sites = calls
        .keys()
        .map(|site| (Kind::Call, *site))
        .chain(structs.keys().map(|site| (Kind::Struct, *site)));
    report.facts_without_node = sites.filter(|site| !met.contains(site)).count();
    report
}
