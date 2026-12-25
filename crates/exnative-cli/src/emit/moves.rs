//! Moves instead of clones for values that have no use left.
//!
//! The generated code clones a variable at every use. For reference counted
//! values such as binaries and maps that keeps a second owner alive, so a
//! following update has to copy instead of changing the value in place. A loop
//! that adds to a value then takes quadratic time.
//!
//! One pass over a function, from its end to its start, finds what is needed
//! later on each path, and from that:
//!
//! * The last read of a variable on its path moves it. Only one branch of a
//!   `case`, `cond` or `receive` runs, so each has its own last read. A self
//!   tail call assigns every parameter before the next iteration.
//! * A function clause without guards moves a parameter into the binding that
//!   takes all of it. The clause has passed its checks by then.
//! * Any other clause clones its bindings out of its subject, and drops the
//!   subject before its body if the body only needs the bindings.
//! * A reduction assigns its accumulator with every update, so the accumulator
//!   is like a variable that the update sets.
//!
//! * An update that replaces a field takes the old value out of the variable that
//!   it reads it from, if nothing else needs that field (moves/fields.rs).
//!
//! A variable moves only in the region of code that binds it. Loops, and
//! expressions that may emit a Rust closure, are regions of their own. A
//! mistake here cannot change a value: Rust rejects a use after a move.

use crate::analysis::{CaseClause, ExprKind, MatchCheck, MatchFailure, Type, TypedExpr};
use crate::shapes::Shapes;
pub(super) use fields::{Field, Place};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};

mod columns;
mod fields;
mod pass;
mod subjects;

/// A field that a variable of this type gives up.
#[derive(Clone)]
pub(super) struct Vacated {
    pub(super) place: Place,
    pub(super) ty: Type,
    pub(super) field: Field,
}

/// What a clause does with its subjects, by their index.
#[derive(Default)]
pub(super) struct ClauseMoves {
    /// The parameters that move into a binding.
    into_bindings: BTreeMap<usize, String>,
    /// The subjects that end before the body.
    released: Vec<usize>,
    /// The fields that another binding has taken by then.
    vacated: Vec<Vacated>,
    /// The bindings that neither the guards nor the body read.
    unread: Vec<u32>,
}

/// What moves in a function. Expressions and clauses count by their address,
/// as the program does not change while its code is emitted.
#[derive(Default)]
struct Moves {
    reads: HashSet<usize>,
    clauses: HashMap<usize, ClauseMoves>,
    /// The reads of a field that then empty it.
    vacated: HashMap<usize, Vacated>,
    /// The variables that give up a field.
    changed: HashSet<u32>,
    /// The parameters that nothing reads.
    unread: HashSet<u32>,
    /// The updates that read their base after their other operands.
    late_bases: HashSet<usize>,
    /// The subject that a case borrows after the others, by its first clause.
    late_subjects: HashMap<usize, usize>,
    /// The fields read of a subject with several layouts.
    columns: columns::Columns,
}

thread_local! {
    static MOVES: RefCell<Moves> = RefCell::default();
    // The parameters that the bindings of the current clause move.
    static SUBJECTS: RefCell<BTreeMap<usize, String>> = const { RefCell::new(BTreeMap::new()) };
}

fn address<T>(node: &T) -> usize {
    std::ptr::from_ref(node) as usize
}

/// Holds what moves in a function until dropped.
pub(super) struct FunctionScope(Moves);

impl FunctionScope {
    pub(super) fn enter(shapes: &Shapes, body: &TypedExpr, parameters: &[(u32, Type)]) -> Self {
        let mut found = pass::follow(shapes, body, parameters);
        let clauses = found.clauses.iter();
        let unread = clauses.map(|(&clause, moves)| (clause, moves.unread.clone()));
        found.columns = columns::read(body, &unread.collect());
        Self(MOVES.with(|moves| moves.replace(found)))
    }
}

impl Drop for FunctionScope {
    fn drop(&mut self) {
        MOVES.with(|moves| moves.replace(std::mem::take(&mut self.0)));
    }
}

/// Whether this read of a variable or an accumulator takes the value.
pub(super) fn is_moved(read: &TypedExpr) -> bool {
    MOVES.with(|moves| moves.borrow().reads.contains(&address(read)))
}

pub(super) fn subject_move(subject: usize) -> Option<String> {
    SUBJECTS.with(|subjects| subjects.borrow().get(&subject).cloned())
}

/// The subjects that a clause ends before its body.
pub(super) fn released(clause: &CaseClause) -> Vec<usize> {
    MOVES.with(|moves| {
        let moves = moves.borrow();
        let clause = moves.clauses.get(&address(clause));
        clause.map_or_else(Vec::new, |clause| clause.released.clone())
    })
}

/// The fields that the bindings of a clause give up before its body.
pub(super) fn vacated_by_clause(clause: &CaseClause) -> Vec<Vacated> {
    MOVES.with(|moves| {
        let moves = moves.borrow();
        let clause = moves.clauses.get(&address(clause));
        clause.map_or_else(Vec::new, |clause| clause.vacated.clone())
    })
}

/// The field that a variable gives up after this read of it. The caller emits
/// that, so a second call has nothing.
pub(super) fn take_vacated(read: &TypedExpr) -> Option<Vacated> {
    MOVES.with(|moves| moves.borrow_mut().vacated.remove(&address(read)))
}

/// Whether a variable gives up a field.
pub(super) fn is_changed(binding: u32) -> bool {
    MOVES.with(|moves| moves.borrow().changed.contains(&binding))
}

/// Whether nothing in the function reads a parameter.
pub(super) fn is_unread_parameter(parameter: u32) -> bool {
    MOVES.with(|moves| moves.borrow().unread.contains(&parameter))
}

/// Whether a binding of a clause needs no code: nothing reads it, and its
/// value is only a part of what the clause matched.
pub(super) fn is_unread(clause: &CaseClause, binding: &(u32, TypedExpr)) -> bool {
    MOVES.with(|moves| {
        let moves = moves.borrow();
        let clause = moves.clauses.get(&address(clause));
        clause.is_some_and(|clause| needs_no_code(&clause.unread, binding))
    })
}

fn needs_no_code(unread: &[u32], (binding, value): &(u32, TypedExpr)) -> bool {
    matches!(value.kind, ExprKind::CaseValue { .. }) && unread.contains(binding)
}

/// Whether a clause can read this field of the tuple that a check makes from a
/// subject with several layouts.
pub(super) fn reads_column(check: &MatchCheck, field: usize) -> bool {
    MOVES.with(|moves| {
        let moves = moves.borrow();
        let read = moves.columns.get(&address(check));
        read.is_none_or(|read| read.contains(&field))
    })
}

/// The bindings that a clause needs. An arm of a receive passes these on.
pub(super) fn read_bindings(clause: &CaseClause) -> impl Iterator<Item = &(u32, TypedExpr)> {
    let bindings = clause.bindings.iter();
    bindings.filter(|binding| !is_unread(clause, binding))
}

/// What a declaration of a variable needs for that.
pub(super) fn mutability(binding: u32) -> &'static str {
    if is_changed(binding) { "mut " } else { "" }
}

/// Whether an update reads its base after its other operands. A variable has the
/// same value there.
pub(super) fn has_late_base(update: &TypedExpr) -> bool {
    MOVES.with(|moves| moves.borrow().late_bases.contains(&address(update)))
}

/// The subject that a case borrows after it has the others.
pub(super) fn late_subject(clauses: &[CaseClause]) -> Option<usize> {
    let first = address(clauses.first()?);
    MOVES.with(|moves| moves.borrow().late_subjects.get(&first).copied())
}

/// Lets the bindings of a clause move its parameters until dropped.
pub(super) struct BindingScope(BTreeMap<usize, String>);

impl BindingScope {
    pub(super) fn enter(clause: Option<&CaseClause>) -> Self {
        let subjects = clause.and_then(|clause| {
            MOVES.with(|moves| {
                let moves = moves.borrow();
                let clause = moves.clauses.get(&address(clause))?;
                Some(clause.into_bindings.clone())
            })
        });
        Self(SUBJECTS.with(|current| current.replace(subjects.unwrap_or_default())))
    }
}

impl Drop for BindingScope {
    fn drop(&mut self) {
        SUBJECTS.with(|subjects| subjects.replace(std::mem::take(&mut self.0)));
    }
}

/// Whether a case borrows its subject from something else, so that it does not
/// own it.
pub(super) fn is_borrowed_in_place(subject: &TypedExpr) -> bool {
    matches!(
        subject.kind,
        ExprKind::Variable(_)
            | ExprKind::CaseValue { .. }
            | ExprKind::ActorMessage
            | ExprKind::ForItem { .. }
    )
}

/// An exhaustive variable assignment owns its subject. Nothing in its body
/// reads the temporary subject once that binding has been made.
pub(super) fn simple_assignment<'a>(
    shapes: &Shapes,
    expr: &'a TypedExpr,
) -> Option<(&'a TypedExpr, &'a CaseClause, u32)> {
    let ExprKind::Case {
        subjects,
        clauses,
        exhaustive: true,
        failure: MatchFailure::Assignment(_),
        ..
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
        || !shapes.same_repr(expr.ty, clause.body.ty)
        || !shapes.same_repr(subject.ty, value.ty)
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

#[cfg(test)]
mod tests;
