//! The report of a call that no clause matched: its arguments and the clauses
//! that were tried.
//!
//! Most of these errors are rescued and never printed. The error therefore
//! keeps the arguments, and only a report writes their text and repeats the
//! checks of the clauses. With processes, an error can go to another thread. If
//! an argument cannot, such as a regex, the text is written at once.
use super::case::{emit_attempts, view_declarations, view_scope};
use super::diagnostic_text::value_text;
use super::tail::narrow_result;
use super::{Representation, owned};
use crate::analysis::{
    CaseClause, ExprKind, FunctionClauseMfa, FunctionId, MatchFailure, Program, Type, TypedExpr,
};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Whether a guard asks for the process. A report is written after the
/// process has ended, so it has to keep the answer.
fn reads_process(clauses: &[CaseClause]) -> bool {
    let mut reads = false;
    for guard in clauses.iter().flat_map(|clause| &clause.guards) {
        guard.walk(&mut |expression| reads |= matches!(expression.kind, ExprKind::ActorSelf));
    }
    reads
}

/// Whether an error that keeps its arguments has such a guard.
pub(super) fn keeps_process(program: &Program) -> bool {
    let mut keeps = false;
    for function in program.functions.values() {
        function.body.walk(&mut |expression| {
            if let ExprKind::Case {
                clauses,
                failure: MatchFailure::Function(_, Some(_), _),
                ..
            } = &expression.kind
            {
                keeps |= reads_process(clauses);
            }
        });
    }
    keeps
}

/// The declaration of `ArgumentsReport` and its call, for the runtime.
pub(super) fn runtime(representation: Representation<'_>) -> (&'static str, &'static str) {
    if representation.keeps_process {
        return (
            "struct ArgumentsReport(Box<dyn Fn(&MatchExceptionTerm) -> NativeClauseReport + Send + Sync>);\n\n\
             impl std::fmt::Debug for ArgumentsReport {\n    \
             fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {\n        \
             formatter.write_str(\"ArgumentsReport\")\n    }\n}\n",
            "(report.0)(arguments)",
        );
    }
    (
        "type ArgumentsReport = fn(&MatchExceptionTerm) -> NativeClauseReport;",
        "report(arguments)",
    )
}

/// Another copy of the report that is already written.
const COPIED_REPORT: &str = "NativeClauseReport { \
    arguments: _report.arguments.clone(), \
    attempts: _report.attempts.iter().map(|attempt| NativeClauseAttempt { \
        text: attempt.text.clone(), unexamined: attempt.unexamined }).collect(), \
    total: _report.total }";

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
    for (index, subject) in subjects.iter().enumerate() {
        let ty = representation.rust_type(subject.ty);
        let value = owned(
            &format!("*_case_subject{index}"),
            subject.ty,
            representation,
        );
        write!(arguments, "let _argument{index}: {ty} = {value}; ").unwrap();
    }
    let report = body(subjects, clauses, mfa, indices, line, representation);
    let (keep, process) = kept_process(clauses);
    let sendable = |subject: &TypedExpr| representation.shapes.is_sendable(subject.ty);
    if representation.actor_context && !subjects.iter().all(sendable) {
        return format!(
            "{{ let _report = {{ {arguments}{keep}{process}{report} }}; ClauseReport(Box::new(move || {COPIED_REPORT})) }}"
        );
    }
    format!("{{ {arguments}{keep}ClauseReport(Box::new(move || {{ {process}{report} }})) }}")
}

/// The Rust expression of an `ArgumentsReport`, for an error that keeps the
/// arguments in a list of type `list`.
pub(super) fn from_arguments(
    subjects: &[TypedExpr],
    clauses: &[CaseClause],
    mfa: &FunctionClauseMfa,
    list: Type,
    indices: &BTreeMap<&FunctionId, usize>,
    line: usize,
    representation: Representation<'_>,
) -> String {
    let shapes = representation.shapes;
    let mut arguments = String::new();
    if let Some(element) = shapes.list_element(list).flatten() {
        let member = representation
            .exception_member(&list)
            .expect("actor function arguments retained");
        // A program with one kind of term has no other pattern to exclude.
        let other = if representation.match_exception_terms.len() > 1 {
            " else { unreachable!(\"the arguments of this call\") }"
        } else {
            ""
        };
        write!(
            arguments,
            "let MatchExceptionTerm::V{member}(_items) = _arguments{other}; let mut _items = _items.iter(); "
        )
        .unwrap();
        for (index, subject) in subjects.iter().enumerate() {
            let ty = representation.rust_type(subject.ty);
            let item = "*_items.next().expect(\"one item for each argument\")";
            let item = owned(item, element, representation);
            let value = if shapes.repr(element) == shapes.repr(subject.ty) {
                item
            } else if let Some(pattern) = shapes.pattern_for("member", element, subject.ty) {
                format!(
                    "match {item} {{ {pattern} => member, _ => unreachable!(\"the type of this argument\") }}"
                )
            } else {
                let narrowed = narrow_result(element, subject.ty, shapes);
                format!("{{ let _result = {item}; {narrowed} }}")
            };
            write!(arguments, "let _argument{index}: {ty} = {value}; ").unwrap();
        }
    }
    let report = body(subjects, clauses, mfa, indices, line, representation);
    if representation.keeps_process {
        let (keep, process) = kept_process(clauses);
        return format!(
            "{{ {keep}ArgumentsReport(Box::new(move |_arguments: &MatchExceptionTerm| {{ {process}{arguments}{report} }})) }}"
        );
    }
    format!("|_arguments| {{ {arguments}{report} }}")
}

/// Keeps the process outside of the closure, and names it inside as the
/// guards do.
fn kept_process(clauses: &[CaseClause]) -> (&'static str, &'static str) {
    if reads_process(clauses) {
        (
            "let _process = _actor.pid(); ",
            "struct Process(actor_runtime::ActorId); impl Process { fn pid(&self) -> actor_runtime::ActorId { self.0 } } let _actor = Process(_process); ",
        )
    } else {
        ("", "")
    }
}

/// Builds the `NativeClauseReport` from the owned arguments.
fn body(
    subjects: &[TypedExpr],
    clauses: &[CaseClause],
    mfa: &FunctionClauseMfa,
    indices: &BTreeMap<&FunctionId, usize>,
    line: usize,
    representation: Representation<'_>,
) -> String {
    // The checks read the arguments under the names that the case uses.
    let mut names = String::new();
    let mut values = Vec::with_capacity(subjects.len());
    for (index, subject) in subjects.iter().enumerate() {
        let ty = representation.rust_type(subject.ty);
        let name = format!("_case_subject{index}");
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
        "{names}NativeClauseReport {{ arguments: Box::new([{}]), attempts: Box::new([{attempts}]), total: {total} }}",
        values.join(", ")
    )
}

/// The code that lets go of the arguments, before the body of a handler runs.
/// The body may take long, or change one of them. If it reads the stack, it
/// still needs the rest of the error. A handler that can forward the
/// original failure also needs its report, including the arguments.
pub(super) fn release(body: &TypedExpr, representation: Representation<'_>) -> &'static str {
    if representation.handlers.forwards(body) {
        ""
    } else if representation.handlers.reads_stack(body) {
        "let _try_error = _try_error.without_report(); "
    } else {
        "drop(_try_error); "
    }
}

/// Whether a rescue of these classes, or of all, can get an error that keeps
/// the arguments of a call.
pub(super) fn is_kept(classes: Option<&[String]>) -> bool {
    classes.is_none_or(|classes| classes.iter().any(|class| class == "FunctionClauseError"))
}
