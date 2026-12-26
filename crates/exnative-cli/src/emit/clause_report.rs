//! The report of a call that no clause matched: its arguments and the clauses
//! that were tried.
//!
//! Most of these errors are rescued and never printed. The error therefore
//! keeps the arguments, and only a report writes their text and repeats the
//! checks of the clauses.
use super::case::{emit_attempts, view_declarations, view_scope};
use super::diagnostic_text::value_text;
use super::{Representation, owned};
use crate::analysis::{CaseClause, FunctionClauseMfa, FunctionId, TypedExpr};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// The Rust expression of a `ClauseReport`, where the subjects of the case
/// are in scope.
pub(super) fn emit(
    subjects: &[TypedExpr],
    clauses: &[CaseClause],
    mfa: &FunctionClauseMfa,
    indices: &BTreeMap<&FunctionId, usize>,
    line: usize,
    representation: Representation<'_>,
) -> String {
    let mut arguments = String::new();
    // The checks read the arguments under the names that the case uses.
    let mut names = String::new();
    let mut values = Vec::with_capacity(subjects.len());
    for (index, subject) in subjects.iter().enumerate() {
        let ty = representation.rust_type(subject.ty);
        let name = format!("_case_subject{index}");
        let value = owned(&format!("*{name}"), subject.ty, representation);
        write!(arguments, "let _argument{index}: {ty} = {value}; ").unwrap();
        write!(names, "let {name}: &{ty} = &_argument{index}; ").unwrap();
        values.push(value_text(&name, subject.ty, representation));
    }
    let views = view_scope(subjects);
    let (attempts, total) = mfa.attempts.as_ref().map_or_else(
        || (String::new(), 0),
        |report| emit_attempts(report, &mfa.id.name, clauses, indices, line, representation),
    );
    names.push_str(&view_declarations(views, subjects));
    format!(
        "{{ {arguments}ClauseReport(Box::new(move || {{ {names}NativeClauseReport {{ arguments: Box::new([{}]), attempts: Box::new([{attempts}]), total: {total} }} }})) }}",
        values.join(", ")
    )
}

/// Releases the error that a rescue or a `catch` holds.
pub(super) const DROP: &str = "drop(_try_error); ";

/// Whether a handler of these classes, or of all, can get an error that keeps
/// the arguments of a call. The handler releases it before its body runs,
/// which may take long or change one of them. A program that reads a stack has
/// no such report, so its handlers can still use the error.
pub(super) fn is_kept(classes: Option<&[String]>, representation: Representation<'_>) -> bool {
    representation.actor_failures.is_none()
        && classes.is_none_or(|classes| classes.iter().any(|class| class == "FunctionClauseError"))
}
