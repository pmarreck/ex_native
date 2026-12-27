//! Which functions never return, as far as the BEAM compiler can tell.
//!
//! Our analysis knows more: it compiles a function for the types that it gets,
//! and may leave only a clause that raises. So this proof uses the source.
//! Every path has to end in a call that raises, or in a function of the same
//! module for which that holds whatever its arguments are.
//!
//! The BEAM compiler uses the types of the arguments for one thing. It knows
//! which of them each path to a return needs, and ignores a path whose
//! patterns cannot match those of the call. A clause that only comes after
//! another one that matches still counts.
use crate::analysis::FunctionId;
use crate::wire::{Clause, Expr, Function, Implementation, Node, Pattern, PatternNode};
use std::collections::{BTreeMap, BTreeSet};

type Definitions<'a> = BTreeMap<FunctionId, &'a Function>;

/// Whether no path of `id` returns, for arguments that rule out the clauses
/// with the bodies in `impossible` and the matches of the values in it.
///
/// O(source of the functions that `id` reaches in its module), times the
/// number of those that turn out to return.
pub(super) fn never_returns(
    id: &FunctionId,
    impossible: &BTreeSet<String>,
    definitions: &Definitions<'_>,
) -> bool {
    // A recursive call returns only if another path does, so each function
    // counts as one that never returns until a path shows otherwise.
    let mut known = BTreeMap::new();
    loop {
        let (raises, mut calls) = function_raises(id, Some(impossible), &known, definitions);
        if !raises {
            return false;
        }
        let mut changed = false;
        let open: Vec<_> = known.iter().filter(|(_, raises)| **raises).collect();
        let open: Vec<_> = open.into_iter().map(|(id, _)| id.clone()).collect();
        for id in open {
            let (raises, more) = function_raises(&id, None, &known, definitions);
            calls.extend(more);
            changed |= !raises;
            known.insert(id, raises);
        }
        for call in calls {
            known.entry(call).or_insert_with(|| {
                changed = true;
                true
            });
        }
        if !changed {
            return true;
        }
    }
}

/// Whether the function raises on every path, and the functions that decide
/// about it.
fn function_raises(
    id: &FunctionId,
    impossible: Option<&BTreeSet<String>>,
    known: &BTreeMap<FunctionId, bool>,
    definitions: &Definitions<'_>,
) -> (bool, Vec<FunctionId>) {
    let mut paths = Paths {
        module: &id.module,
        known,
        calls: Vec::new(),
        impossible,
        arguments: BTreeSet::new(),
    };
    let implementation = definitions
        .get(id)
        .and_then(|function| function.implementation.as_ref());
    let raises = match implementation {
        Some(Implementation::Direct { params, body }) => {
            paths.arguments.extend(params);
            paths.raises(body)
        }
        Some(Implementation::Clauses { clauses, .. }) => paths.clauses_raise(clauses, true),
        None => false,
    };
    (raises, paths.calls)
}

struct Paths<'a> {
    module: &'a str,
    known: &'a BTreeMap<FunctionId, bool>,
    calls: Vec<FunctionId>,
    /// `None` for arguments of any type.
    impossible: Option<&'a BTreeSet<String>>,
    /// The variables that have an argument or a part of one.
    arguments: BTreeSet<u32>,
}

impl Paths<'_> {
    /// Whether the types of the arguments rule this out.
    fn is_impossible(&self, id: &str) -> bool {
        self.impossible.is_some_and(|found| found.contains(id))
    }

    /// `arguments` tells whether the clauses match only arguments and
    /// what is made from them.
    fn clauses_raise(&mut self, clauses: &[Clause], arguments: bool) -> bool {
        !clauses.is_empty()
            && clauses.iter().all(|clause| {
                if arguments {
                    for pattern in &clause.patterns {
                        bound(pattern, &mut self.arguments);
                    }
                }
                arguments && self.is_impossible(&clause.body.id) || self.raises(&clause.body)
            })
    }

    fn any_raises<'e>(&mut self, mut parts: impl Iterator<Item = &'e Expr>) -> bool {
        parts.any(|part| self.raises(part))
    }

    /// Whether `expr` raises on every path.
    fn raises(&mut self, expr: &Expr) -> bool {
        match &expr.node {
            // With error information it is a call of erlang:error/3, which
            // the BEAM compiler does not know as one that never returns.
            Node::Raise { error_info, .. } => !error_info,
            Node::Block { items } | Node::Tuple { items } => self.any_raises(items.iter()),
            Node::List { items, tail } => self.any_raises(items.iter().chain(tail.as_deref())),
            Node::Assignment { pattern, value } => {
                if self.raises(value) {
                    return true;
                }
                let arguments = self.is_argument(value);
                if arguments {
                    bound(pattern, &mut self.arguments);
                }
                arguments && self.is_impossible(&value.id)
            }
            Node::Field { receiver, .. } => self.raises(receiver),
            Node::Map { entries } => {
                self.any_raises(entries.iter().flat_map(|(key, value)| [key, value]))
            }
            Node::Case { subject, clauses } => {
                let arguments = self.is_argument(subject);
                self.raises(subject) || self.clauses_raise(clauses, arguments)
            }
            Node::Cond { entries } => {
                !entries.is_empty() && entries.iter().all(|(_, body)| self.raises(body))
            }
            Node::Invoke { callee, args } => self.raises(callee) || self.any_raises(args.iter()),
            Node::Call { module, name, args } => {
                self.any_raises(args.iter()) || self.call_raises(module.as_deref(), name, args)
            }
            // Some of these raise always as well. Without the proof a caller
            // keeps its frame.
            Node::With { .. }
            | Node::Receive { .. }
            | Node::Try { .. }
            | Node::For { .. }
            | Node::DynamicCall { .. }
            | Node::MapUpdate { .. }
            | Node::MapUpdateBatch { .. }
            | Node::Struct { .. }
            | Node::BitBuild { .. }
            | Node::EnumerableDelegate { .. }
            | Node::AtomWords { .. }
            | Node::Stacktrace
            | Node::Atom { .. }
            | Node::Integer { .. }
            | Node::Float { .. }
            | Node::Binary { .. }
            | Node::RegexProgram { .. }
            | Node::Bitstring { .. }
            | Node::Variable { .. }
            | Node::FunctionRef { .. }
            | Node::Closure { .. }
            | Node::Unsupported { .. } => false,
        }
    }

    fn call_raises(&mut self, module: Option<&str>, name: &str, args: &[Expr]) -> bool {
        let id = FunctionId::new(module.unwrap_or(self.module), name, args.len());
        // As erl_bifs:is_exit_bif/3 has them, and raise/3, which becomes an
        // instruction.
        if id.module == "erlang" {
            return matches!(
                (name, args.len()),
                ("error", 1 | 2) | ("exit" | "throw", 1) | ("raise", 3)
            );
        }
        if id.module != self.module {
            return false;
        }
        let raises = self.known.get(&id).copied().unwrap_or(true);
        self.calls.push(id);
        raises
    }

    /// Whether a value is an argument, or made of these and literals.
    fn is_argument(&self, value: &Expr) -> bool {
        match &value.node {
            Node::Variable { version } => self.arguments.contains(version),
            Node::Tuple { items } => items.iter().all(|item| self.is_argument(item)),
            Node::Atom { .. } | Node::Integer { .. } | Node::Float { .. } | Node::Binary { .. } => {
                true
            }
            _ => false,
        }
    }
}

/// Adds the variables of a pattern.
fn bound(pattern: &Pattern, versions: &mut BTreeSet<u32>) {
    match &pattern.node {
        PatternNode::Variable { version } => versions.extend(version),
        PatternNode::Alias { left, right } => {
            bound(left, versions);
            bound(right, versions);
        }
        PatternNode::AtomOnly { pattern } => bound(pattern, versions),
        PatternNode::Tuple { items } => items.iter().for_each(|item| bound(item, versions)),
        PatternNode::List { items, tail } => {
            let parts = items.iter().chain(tail.as_deref());
            parts.for_each(|part| bound(part, versions));
        }
        PatternNode::Fields { entries } => {
            entries.iter().for_each(|(_, value)| bound(value, versions));
        }
        // The size and type of these come from the match.
        PatternNode::Segments { .. }
        | PatternNode::Wildcard
        | PatternNode::Pin { .. }
        | PatternNode::Literal { .. }
        | PatternNode::Unsupported { .. } => {}
    }
}
