//! Calls whose error a rescue is certain to handle.
//!
//! Such an error never reaches a report, so it need not hold the arguments
//! for one. The proof follows calls from the functions that the program
//! starts with. It keeps one fact: whether every way there leads through the
//! body of a rescue that takes a `FunctionClauseError` and does not read its
//! stack. A new process starts without one, and so does each kind of
//! expression that `passes_errors_on` does not name.
use crate::analysis::{ExprKind, FunctionId, MatchFailure, Program, RescueHandler, TypedExpr};
use std::collections::{BTreeMap, HashSet};

/// What the program does with the errors of unmatched calls. Expressions
/// count by address: the typed instances of a function share their source
/// position, and may differ here.
#[derive(Default)]
pub(super) struct Handlers {
    /// The cases of unmatched calls whose error is certain to be rescued.
    certain: HashSet<*const TypedExpr>,
    /// The expressions that read a stack in some part of them.
    stack_readers: HashSet<*const TypedExpr>,
    /// Expressions that may forward the caught error, including its report.
    forwarders: HashSet<*const TypedExpr>,
}

impl Handlers {
    /// Visits each expression once for the stack readers, at most twice to
    /// follow the calls, since a function changes from covered to not covered
    /// only once, and once for the cases. With the maps of functions that is
    /// O(expressions + calls x log functions).
    pub(super) fn collect(program: &Program) -> Self {
        let mut handlers = Self::default();
        for function in program.functions.values() {
            read_stacks(&function.body, &mut handlers);
        }
        // These also call functions, outside of any body.
        if !program.application_lifecycle.is_empty() || !program.application_env.is_empty() {
            return handlers;
        }
        let roots = std::iter::once(&program.entry)
            .chain(&program.on_load)
            .chain(&program.prelude)
            .chain(&program.message_functions);
        let covered = settle(roots, |id: &FunctionId, inside, calls| {
            if let Some(function) = program.functions.get(id) {
                handlers.walk(&function.body, inside, &mut |expression, inside| {
                    if let ExprKind::Call(target, _) | ExprKind::TailCall { target, .. } =
                        &expression.kind
                    {
                        calls.push((target, inside));
                    }
                });
            }
        });
        let mut certain = HashSet::new();
        for (id, inside) in covered {
            if let Some(function) = program.functions.get(id) {
                handlers.walk(&function.body, inside, &mut |expression, inside| {
                    if inside
                        && matches!(
                            expression.kind,
                            ExprKind::Case {
                                failure: MatchFailure::Function(..),
                                ..
                            }
                        )
                    {
                        certain.insert(std::ptr::from_ref(expression));
                    }
                });
            }
        }
        handlers.certain = certain;
        handlers
    }

    /// Whether the error of this unmatched call can reach a report.
    pub(super) fn may_report(&self, case: &TypedExpr) -> bool {
        !self.certain.contains(&std::ptr::from_ref(case))
    }

    pub(super) fn reads_stack(&self, body: &TypedExpr) -> bool {
        self.stack_readers.contains(&std::ptr::from_ref(body))
    }

    pub(super) fn raises_again(&self) -> bool {
        !self.forwarders.is_empty()
    }

    pub(super) fn forwards(&self, body: &TypedExpr) -> bool {
        self.forwarders.contains(&std::ptr::from_ref(body))
    }

    /// Visits the expression and its parts, with whether each is inside of a
    /// certain rescue.
    fn walk<'a>(
        &self,
        expression: &'a TypedExpr,
        inside: bool,
        visit: &mut impl FnMut(&'a TypedExpr, bool),
    ) {
        visit(expression, inside);
        if let ExprKind::TryHandle { body, rescues, .. } = &expression.kind {
            let rescued = inside || self.takes_the_error(rescues);
            for child in expression.children() {
                let in_body = std::ptr::eq(child, body.as_ref());
                self.walk(child, if in_body { rescued } else { inside }, visit);
            }
            return;
        }
        let inside = inside && passes_errors_on(&expression.kind);
        for child in expression.children() {
            self.walk(child, inside, visit);
        }
    }

    /// Whether the first rescue that fits an unmatched call ends its error.
    fn takes_the_error(&self, rescues: &[RescueHandler]) -> bool {
        rescues
            .iter()
            .find(|rescue| {
                !rescue.raw_only
                    && rescue.classes.as_ref().is_none_or(|classes| {
                        classes.iter().any(|class| class == "FunctionClauseError")
                    })
            })
            .is_some_and(|rescue| !self.reads_stack(&rescue.body))
    }
}

/// Finds for each function that the roots lead to whether every way there is
/// covered. `calls` adds the calls of a function that is covered or not. One
/// way that is not covered decides, in whatever order the ways are found,
/// and also for what the function calls.
fn settle<Id: Copy + Ord>(
    roots: impl Iterator<Item = Id>,
    mut calls: impl FnMut(Id, bool, &mut Vec<(Id, bool)>),
) -> BTreeMap<Id, bool> {
    let mut covered = BTreeMap::new();
    let mut ways: Vec<_> = roots.map(|id| (id, false)).collect();
    while let Some((id, inside)) = ways.pop() {
        if covered.get(&id).is_some_and(|&known| inside || !known) {
            continue;
        }
        covered.insert(id, inside);
        calls(id, inside, &mut ways);
    }
    covered
}

/// Records the expressions that read a stack, or the error for it, in some
/// part of them.
fn read_stacks(expression: &TypedExpr, handlers: &mut Handlers) -> (bool, bool) {
    let mut reads = expression.kind.reads_caught_error();
    let mut forwards = expression.kind.raises_caught_error();
    for child in expression.children() {
        let (child_reads, child_forwards) = read_stacks(child, handlers);
        reads |= child_reads;
        forwards |= child_forwards;
    }
    if reads {
        handlers
            .stack_readers
            .insert(std::ptr::from_ref(expression));
    }
    if forwards {
        handlers.forwarders.insert(std::ptr::from_ref(expression));
    }
    (reads, forwards)
}

/// Whether an error in a part of the expression leaves the expression as it
/// is, in the same process.
fn passes_errors_on(kind: &ExprKind) -> bool {
    matches!(
        kind,
        ExprKind::Block(_)
            | ExprKind::Case { .. }
            | ExprKind::Cond(_)
            | ExprKind::Call(..)
            | ExprKind::TailCall { .. }
            | ExprKind::Discard(_)
            | ExprKind::Tuple(_)
            | ExprKind::List { .. }
            | ExprKind::IntegerBinary(..)
            | ExprKind::Compare(..)
            | ExprKind::ShortBoolean(..)
    )
}

#[cfg(test)]
mod tests {
    use super::settle;

    /// The functions reached from `main` by these calls: caller, called, and
    /// whether the call is inside of a certain rescue.
    fn covered(calls: &[(&'static str, &'static str, bool)]) -> Vec<(&'static str, bool)> {
        let found = settle(std::iter::once("main"), |id, inside, ways| {
            let of = calls.iter().filter(|(caller, ..)| *caller == id);
            ways.extend(of.map(|&(_, called, rescued)| (called, inside || rescued)));
        });
        found.into_iter().collect()
    }

    #[test]
    fn a_later_way_without_a_rescue_takes_back_the_proof() {
        // The last call is followed first, so each order finds the shared
        // functions in another state.
        let mut calls = vec![
            ("main", "plain", false),
            ("main", "shared", true),
            ("plain", "shared", false),
            ("shared", "deep", false),
            ("deep", "deepest", false),
        ];
        for _ in 0..calls.len() {
            let found = covered(&calls);
            assert!(found.iter().all(|(_, inside)| !inside), "{found:?}");
            calls.rotate_left(1);
        }
        calls.reverse();
        assert!(covered(&calls).iter().all(|(_, inside)| !inside));
    }

    #[test]
    fn a_function_behind_rescues_only_is_covered() {
        let found = covered(&[
            ("main", "first", true),
            ("main", "second", true),
            ("first", "shared", false),
            ("second", "shared", false),
            ("shared", "shared", false),
        ]);
        let inside: Vec<_> = found.iter().filter(|(_, inside)| *inside).collect();
        assert_eq!(inside.len(), 3, "{found:?}");
    }
}
