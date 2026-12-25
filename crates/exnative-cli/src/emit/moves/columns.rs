//! The fields that a clause reads of a subject with several layouts.
//!
//! A pattern reads such a subject through a tuple that every layout can fill
//! (`MatchStep::TupleFields`). Only the fields read from that tuple need a
//! copy, and the others stay `()`.

use super::{address, needs_no_code};
use crate::analysis::{CaseClause, ExprKind, MatchCheck, MatchStep, TypedExpr};
use std::collections::{BTreeSet, HashMap};

/// The fields read of each tuple, by the address of the check that makes it.
/// A check that is not in here can have reads that this does not know.
pub(super) type Columns = HashMap<usize, BTreeSet<usize>>;

/// Visits every expression of a function once: O(expressions).
pub(super) fn read(body: &TypedExpr, unread: &HashMap<usize, Vec<u32>>) -> Columns {
    let mut pass = Pass {
        unread,
        columns: Columns::new(),
        incomplete: BTreeSet::new(),
        checks: HashMap::new(),
    };
    pass.walk(body);
    let Pass {
        mut columns,
        incomplete,
        ..
    } = pass;
    columns.retain(|check, _| !incomplete.contains(check));
    columns
}

struct Pass<'a> {
    /// The unread bindings of each clause, by its address.
    unread: &'a HashMap<usize, Vec<u32>>,
    columns: Columns,
    /// The checks whose tuple something reads as a whole.
    incomplete: BTreeSet<usize>,
    /// The check that made the tuple with each number. A nested clause can use
    /// a number again.
    checks: HashMap<usize, usize>,
}

impl Pass<'_> {
    fn walk(&mut self, expr: &TypedExpr) {
        match &expr.kind {
            ExprKind::CaseValue { steps, .. } => self.steps(steps),
            ExprKind::Case {
                subjects, clauses, ..
            } => {
                for subject in subjects {
                    self.walk(subject);
                }
                for clause in clauses {
                    self.clause(clause);
                }
            }
            _ => {
                for child in expr.children() {
                    self.walk(child);
                }
            }
        }
    }

    fn clause(&mut self, clause: &CaseClause) {
        let mut hidden = Vec::new();
        for check in &clause.checks {
            for value in check.expressions() {
                self.walk(value);
            }
            if let MatchCheck::TupleFields { id, .. } | MatchCheck::ConsFields { id, .. } = check {
                self.columns.insert(address(check), BTreeSet::new());
                hidden.push((*id, self.checks.insert(*id, address(check))));
            }
        }
        let unread = self.unread.get(&address(clause));
        for binding in &clause.bindings {
            if !unread.is_some_and(|unread| needs_no_code(unread, binding)) {
                self.walk(&binding.1);
            }
        }
        for guard in &clause.guards {
            self.walk(guard);
        }
        self.walk(&clause.body);
        for (id, outer) in hidden.into_iter().rev() {
            match outer {
                Some(check) => self.checks.insert(id, check),
                None => self.checks.remove(&id),
            };
        }
    }

    fn steps(&mut self, steps: &[MatchStep]) {
        for (index, step) in steps.iter().enumerate() {
            let MatchStep::TupleFields(id) = step else {
                continue;
            };
            let Some(check) = self.checks.get(id) else {
                continue;
            };
            if let Some(MatchStep::Field(field)) = steps.get(index + 1) {
                self.columns.entry(*check).or_default().insert(*field);
            } else {
                self.incomplete.insert(*check);
            }
        }
    }
}
