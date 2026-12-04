//! Moves instead of clones for values that have no use left.
//!
//! The generated code clones a variable at every use. For reference counted
//! values such as maps that keeps a second owner alive, so a following update
//! has to copy instead of changing the value in place. Two cases are safe to
//! move without any lifetime analysis beyond counting uses:
//!
//! * A binding that a clause body reads exactly once, in straight-line code
//!   (not inside a loop, comprehension or handler), is moved at that read.
//! * A function parameter that a committed clause copies into exactly one
//!   binding, and that nothing else in the clause reads, is moved into the
//!   binding. A clause without guards that reached its bindings has passed its
//!   checks, and the parameter is reassigned by the tail call or dead after
//!   the clause.

use crate::analysis::{CaseClause, ExprKind, MatchFailure, TypedExpr};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

thread_local! {
    static BINDINGS: RefCell<BTreeSet<u32>> = const { RefCell::new(BTreeSet::new()) };
    // One map per enclosing case, innermost last: subject index to the name
    // of the parameter variable that is moved out instead of cloned.
    static SUBJECTS: RefCell<Vec<BTreeMap<usize, String>>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn is_moved(binding: u32) -> bool {
    BINDINGS.with(|set| set.borrow().contains(&binding))
}

pub(super) fn subject_move(subject: usize) -> Option<String> {
    SUBJECTS.with(|stack| stack.borrow().last()?.get(&subject).cloned())
}

/// Opens the subject table of a case until dropped.
pub(super) struct CaseScope;

impl CaseScope {
    pub(super) fn enter() -> Self {
        SUBJECTS.with(|stack| stack.borrow_mut().push(BTreeMap::new()));
        Self
    }
}

impl Drop for CaseScope {
    fn drop(&mut self) {
        SUBJECTS.with(|stack| {
            stack.borrow_mut().pop();
        });
    }
}

pub(super) fn set_subjects(moves: BTreeMap<usize, String>) {
    SUBJECTS.with(|stack| {
        if let Some(top) = stack.borrow_mut().last_mut() {
            *top = moves;
        }
    });
}

/// Marks the bindings of one clause that are moved, until dropped.
pub(super) struct ClauseScope(BTreeSet<u32>);

impl ClauseScope {
    pub(super) fn enter(moved: BTreeSet<u32>) -> Self {
        BINDINGS.with(|set| set.borrow_mut().extend(moved.iter().copied()));
        Self(moved)
    }
}

impl Drop for ClauseScope {
    fn drop(&mut self) {
        BINDINGS.with(|set| {
            for binding in &self.0 {
                set.borrow_mut().remove(binding);
            }
        });
    }
}

// Expressions that run exactly once, in order, when their parent does.
fn straight_line(expr: &TypedExpr) -> bool {
    simple_assignment(expr).is_some()
        || matches!(
            expr.kind,
            ExprKind::Call(..)
                | ExprKind::TailCall { .. }
                | ExprKind::Block(_)
                | ExprKind::Tuple(_)
                | ExprKind::MapPut { .. }
                | ExprKind::MapGet { .. }
                | ExprKind::MapGetRequired { .. }
                | ExprKind::IntegerBinary(..)
                | ExprKind::List { .. }
                | ExprKind::ListAppend(..)
                | ExprKind::ListLength { .. }
        )
}

/// An exhaustive variable assignment owns its subject. Nothing in its body
/// reads the temporary subject once that binding has been made.
pub(super) fn simple_assignment(expr: &TypedExpr) -> Option<(&TypedExpr, &CaseClause, u32)> {
    let ExprKind::Case {
        subjects,
        clauses,
        exhaustive: true,
        failure: MatchFailure::Assignment(_),
    } = &expr.kind
    else {
        return None;
    };
    let [subject] = subjects.as_slice() else {
        return None;
    };
    let [clause] = clauses.as_slice() else {
        return None;
    };
    let [(binding, value)] = clause.bindings.as_slice() else {
        return None;
    };
    if !clause.checks.is_empty()
        || !clause.guards.is_empty()
        || expr.ty != clause.body.ty
        || subject.ty != value.ty
        || !matches!(&value.kind, ExprKind::CaseValue { subject: 0, steps } if steps.is_empty())
        || reads_temporary(&clause.body)
    {
        return None;
    }
    Some((subject, clause, *binding))
}

fn reads_temporary(expr: &TypedExpr) -> bool {
    match &expr.kind {
        ExprKind::CaseValue { .. } => true,
        ExprKind::Case { subjects, .. } => subjects.iter().any(reads_temporary),
        _ => expr.children().any(reads_temporary),
    }
}

fn count_uses(expr: &TypedExpr, straight: bool, counts: &mut BTreeMap<u32, (usize, bool)>) {
    if let ExprKind::Variable(binding) = expr.kind {
        let entry = counts.entry(binding).or_insert((0, true));
        entry.0 += 1;
        entry.1 &= straight;
    }
    if let ExprKind::MapUpdateSame {
        arguments,
        update,
        missing,
        path_len,
    } = &expr.kind
        && *path_len > 0
    {
        for argument in arguments.iter() {
            count_uses(argument, straight, counts);
        }
        count_uses(update, false, counts);
        count_uses(missing, false, counts);
        return;
    }
    let inner = straight && straight_line(expr);
    for child in expr.children() {
        count_uses(child, inner, counts);
    }
}

/// The bindings of a clause that its body reads exactly once in straight-line
/// code. Clauses with guards, and bindings that other bindings read, are left
/// alone.
pub(super) fn single_use_bindings(clause: &CaseClause) -> BTreeSet<u32> {
    if !clause.guards.is_empty() {
        return BTreeSet::new();
    }
    let mut counts = BTreeMap::new();
    count_uses(&clause.body, true, &mut counts);
    for (_, value) in &clause.bindings {
        count_uses(value, false, &mut counts);
    }
    clause
        .bindings
        .iter()
        .filter_map(|(binding, _)| {
            let (uses, straight) = counts.get(binding).copied()?;
            (uses == 1 && straight).then_some(*binding)
        })
        .collect()
}

/// The parameters that a function clause may move into its binding.
pub(super) fn movable_subjects(
    clause: &CaseClause,
    subjects: &[TypedExpr],
    failure: &MatchFailure,
) -> BTreeMap<usize, String> {
    let mut moves = BTreeMap::new();
    if !matches!(failure, MatchFailure::Function(..)) || !clause.guards.is_empty() {
        return moves;
    }
    for (index, subject) in subjects.iter().enumerate() {
        let ExprKind::Variable(parameter) = subject.kind else {
            continue;
        };
        let mut readers = 0;
        let mut plain = 0;
        for (_, value) in &clause.bindings {
            value.walk(&mut |expr| {
                if let ExprKind::CaseValue { subject, steps } = &expr.kind
                    && *subject == index
                {
                    readers += 1;
                    plain += usize::from(steps.is_empty());
                }
            });
        }
        // The checks read the subject too, but they have all run by now.
        if readers == 1 && plain == 1 {
            moves.insert(index, format!("v{parameter}"));
        }
    }
    moves
}
