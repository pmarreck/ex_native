use super::case_label::Label;
pub(super) use super::diagnostic_text::{term_text, value_text};
use super::view::{Form, Scope};
use super::{
    Mapping, Representation, actor_frames, bit_position, bit_width, borrow_expression,
    comparison_expression, expression, improper_remainder, little_endian, located_error,
    map_lookup, match_value, needs_clone, scalar_order, source_frame, sourced_error,
};
use crate::analysis::{
    BitDecoder, BitWidth, BooleanOp, CaseClause, ClauseChecks, ClausePatternChecks, ExprKind,
    FunctionClauseAttempts, FunctionId, MapFieldAccess, MatchCheck, MatchFailure, MatchStep,
    StructFieldAccess, TailMechanism, Type, TypedExpr,
};
use crate::compare::Comparison;
use crate::shapes::Repr;
use crate::shapes::Shape;
use crate::wire::{BitEncoding, GuardHead, GuardOperator};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

pub(super) fn emit<'a>(
    expr: &'a TypedExpr,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    if let Some((subject, clause, binding)) =
        super::moves::simple_assignment(representation.shapes, expr)
    {
        let name = representation.rust_type(subject.ty);
        let mutability = super::moves::mutability(binding);
        write!(rust, "{{ let {mutability}v{binding}: {name} = ").unwrap();
        expression(subject, indices, rust, line, mappings, representation);
        rust.push_str("; ");
        expression(&clause.body, indices, rust, line, mappings, representation);
        rust.push_str(" }");
        return;
    }
    emit_case(expr, indices, rust, line, mappings, representation, false);
}

pub(super) fn select<'a>(
    expr: &'a TypedExpr,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    emit_case(expr, indices, rust, line, mappings, representation, true);
}

fn emit_case<'a>(
    expr: &'a TypedExpr,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
    select: bool,
) {
    let ExprKind::Case {
        subjects,
        clauses,
        exhaustive,
        failure,
        ..
    } = &expr.kind
    else {
        unreachable!("case emitter requires an ordered case");
    };
    rust.push_str("{ ");
    // A subject that a clause drops before its body needs a name.
    let released: BTreeSet<usize> = if select {
        BTreeSet::new()
    } else {
        clauses.iter().flat_map(super::moves::released).collect()
    };
    let late = super::moves::late_subject(clauses);
    let order = (0..subjects.len())
        .filter(|index| Some(*index) != late)
        .chain(late);
    for index in order {
        let subject = &subjects[index];
        if released.contains(&index) && !super::moves::is_borrowed_in_place(subject) {
            let name = representation.rust_type(subject.ty);
            write!(rust, "let _case_owner{index}: {name} = ").unwrap();
            expression(subject, indices, rust, line, mappings, representation);
            write!(
                rust,
                "; let _case_subject{index}: &{name} = &_case_owner{index}; "
            )
            .unwrap();
            continue;
        }
        write!(rust, "let _case_subject{index}").unwrap();
        if !matches!(
            subject.kind,
            ExprKind::ForItem {
                bit_frame: true,
                ..
            }
        ) {
            write!(rust, ": &{}", representation.rust_type(subject.ty)).unwrap();
        }
        rust.push_str(" = ");
        borrow_expression(subject, indices, rust, line, mappings, representation);
        rust.push_str("; ");
    }
    let views = view_scope(subjects);
    let view_at = rust.len();
    let mut label = Label::open(rust);
    rust.push_str("{ ");
    for (index, clause) in clauses.iter().enumerate() {
        let append = if select {
            None
        } else {
            tail_append(subjects, clause)
        };
        let cursor = if select || append.is_some() {
            None
        } else {
            tail_cursor(subjects, clause)
        };
        let has_checks = !clause.checks.is_empty();
        let guarded = !clause.guards.is_empty();
        let needs_scope = !has_checks && guarded;
        if needs_scope {
            rust.push_str("{ ");
        }
        if has_checks {
            rust.push_str("if ");
            emit_checks(
                &clause.checks,
                indices,
                rust,
                line,
                mappings,
                representation,
                |_, _, _| {},
            );
            rust.push_str(" { ");
        }
        let movable = !select && append.is_none() && cursor.is_none();
        let binding_moves = super::moves::BindingScope::enter(movable.then_some(clause));
        emit_bindings(
            clause.bindings.iter().filter(|binding @ (version, _)| {
                !super::moves::is_unread(clause, binding)
                    && cursor
                        .as_ref()
                        .is_none_or(|cursor| *version != cursor.binding)
                    && append.is_none_or(|(binding, _, _)| *version != binding)
            }),
            indices,
            rust,
            line,
            mappings,
            representation,
        );
        drop(binding_moves);
        if guarded {
            rust.push_str("if ");
            for (index, guard) in clause.guards.iter().enumerate() {
                if index > 0 {
                    rust.push_str(" || ");
                }
                emit_guard(guard, indices, rust, line, mappings, representation);
            }
            rust.push_str("{ ");
        }
        // Until here, a `catch` may have to raise the same error again.
        if matches!(failure, MatchFailure::TryCatch) {
            rust.push_str(super::clause_report::release(&clause.body, representation));
        }
        if movable {
            for index in super::moves::released(clause) {
                // Nothing owns an atom or a small number.
                if !needs_clone(subjects[index].ty, representation) {
                    continue;
                }
                match subjects[index].kind {
                    ExprKind::Variable(binding) => write!(rust, "drop(v{binding}); "),
                    _ => write!(rust, "drop(_case_owner{index}); "),
                }
                .unwrap();
            }
            for vacated in super::moves::vacated_by_clause(clause) {
                rust.push_str(&super::vacate::field(&vacated, representation));
            }
        }
        if select {
            label.leave(rust);
            write!(rust, "Some(ReceiveArm::Case{index}(").unwrap();
            for (version, _) in super::moves::read_bindings(clause) {
                write!(rust, "v{version}, ").unwrap();
            }
            rust.push_str(")); ");
        } else if let Some((_, parameter, argument)) = append {
            let ExprKind::TailCall {
                args,
                mechanism: TailMechanism::Loop(params),
                ..
            } = &clause.body.kind
            else {
                unreachable!()
            };
            rust.push_str("{ ");
            for (index, arg) in args.iter().enumerate() {
                write!(rust, "let _next{index} = ").unwrap();
                if index == argument {
                    super::bit_build::build_prefix(
                        arg,
                        indices,
                        rust,
                        line,
                        mappings,
                        representation,
                        Some(parameter),
                    );
                } else {
                    expression(arg, indices, rust, line, mappings, representation);
                }
                rust.push_str("; ");
            }
            for (index, parameter) in params.iter().enumerate() {
                write!(rust, "v{parameter} = _next{index}; ").unwrap();
            }
            rust.push_str("continue 'exn_self; } ");
        } else if let Some(cursor) = cursor {
            emit_cursor_transfer(
                &clause.body,
                cursor,
                indices,
                rust,
                line,
                mappings,
                representation,
            );
        } else if clause.body.diverges()
            || representation
                .cons
                .is_some_and(|plan| plan.leaves_case(&clause.body))
        {
            expression(&clause.body, indices, rust, line, mappings, representation);
            rust.push_str("; ");
        } else {
            write!(
                rust,
                "let _body: {} = ",
                representation.rust_type(clause.body.ty)
            )
            .unwrap();
            let start = rust.len();
            expression(&clause.body, indices, rust, line, mappings, representation);
            ungroup(rust, start);
            let result = representation
                .shapes
                .convert("_body", clause.body.ty, expr.ty);
            rust.push_str("; ");
            label.leave(rust);
            write!(rust, "{result}; ").unwrap();
        }
        if guarded {
            rust.push_str("} ");
        }
        if has_checks || needs_scope {
            rust.push_str("} ");
        }
    }
    // A clause without a condition always leaves, so nothing can follow it.
    let covered = clauses
        .iter()
        .any(|clause| clause.checks.is_empty() && clause.guards.is_empty());
    let exhaustive = *exhaustive || covered;
    if exhaustive && !covered && !clauses.is_empty() {
        rust.push_str("unreachable!(\"all native variants handled\"); ");
    } else if select {
        if !exhaustive {
            rust.push_str("None ");
        }
    } else if !exhaustive && matches!(failure, MatchFailure::Comprehension) {
        write!(rust, "continue {}; ", super::loop_label::current()).unwrap();
    } else if !exhaustive && matches!(failure, MatchFailure::BinaryFrame) {
        label.leave(rust);
        rust.push_str(if representation.bigint {
            "Integer::Small(-1); "
        } else {
            "-1i64; "
        });
    } else if !exhaustive && matches!(failure, MatchFailure::Unreachable) {
        rust.push_str("unreachable!(\"all native variants handled\"); ");
    } else if !exhaustive && matches!(failure, MatchFailure::TryCatch) {
        rust.push_str("return Err(_try_error); ");
    } else if !exhaustive && let MatchFailure::Arithmetic(arithmetic) = failure {
        let error = super::arithmetic_blame::raise(expr, subjects, arithmetic, representation);
        write!(rust, "return Err({error}); ").unwrap();
    } else if !exhaustive {
        let origin = representation
            .actor_frames
            .get(&actor_frames::site(expr))
            .copied();
        let report_source = origin.is_some() && representation.actor_failures.is_none();
        let error = if let MatchFailure::Function(id, arguments, mfa) = failure {
            let function = mfa.as_ref().map(|mfa| {
                format!(
                    "&FunctionClauseInfo {{ module: {:?}, name: {:?}, arity: {}, formatted: {:?} }}",
                    mfa.id.module, mfa.id.name, mfa.id.arity, mfa.formatted
                )
            });
            if let Some(ty) = arguments
                && representation.actor_failures.is_some_and(|failures| {
                    failures.function_clause.as_ref().is_some_and(|layout| {
                        layout
                            .arguments
                            .contains_key(&representation.shapes.repr(*ty))
                    })
                })
            {
                let member = representation
                    .exception_member(ty)
                    .expect("actor function arguments retained");
                let mut items = Vec::with_capacity(subjects.len());
                if let Some(element) = representation.shapes.list_element(*ty).flatten() {
                    items.extend(subjects.iter().enumerate().map(|(index, subject)| {
                        representation.shapes.convert(
                            &super::owned(
                                &format!("*_case_subject{index}"),
                                subject.ty,
                                representation,
                            ),
                            subject.ty,
                            element,
                        )
                    }));
                }
                let report = super::clause_report::from_arguments(
                    subjects,
                    clauses,
                    mfa.as_deref()
                        .expect("typed named clause failure has source metadata"),
                    *ty,
                    indices,
                    line,
                    representation,
                );
                format!(
                    "TypedFunctionClause {{ function: {}, arguments: Box::new(MatchExceptionTerm::V{member}(List::from_array([{}]))), report: {report} }}",
                    function
                        .as_ref()
                        .expect("typed named clause failure has source metadata"),
                    items.join(", ")
                )
            } else if let (Some(function), Some(mfa)) = (function, mfa) {
                let printed = representation.handlers.may_report(expr);
                let report = origin.filter(|_| printed).map(|_| {
                    super::clause_report::emit(
                        subjects,
                        clauses,
                        mfa,
                        indices,
                        line,
                        representation,
                    )
                });
                match report {
                    Some(report) => format!("SourceFunctionClause({function}, Some({report}))"),
                    None => format!("SourceFunctionClause({function}, None)"),
                }
            } else {
                format!("FunctionClause({:?})", id.to_string())
            }
        } else {
            let exception = failure
                .exception()
                .expect("non-exception alternatives handled");
            if let Ok(member) = representation.exception_member(&subjects[0].ty) {
                let class = exception.class();
                let description = exception.description();
                let term = super::owned("*_case_subject0", subjects[0].ty, representation);
                format!(
                    "TypedMatchException {{ class: {class:?}, description: {description:?}, term: Box::new(MatchExceptionTerm::V{member}({term})) }}"
                )
            } else {
                let variant = match failure {
                    MatchFailure::Case | MatchFailure::SourceCase => "CaseClause",
                    MatchFailure::Assignment(_) => "Match",
                    MatchFailure::WithElse(_) => "WithClause",
                    MatchFailure::TryElse => "TryClause",
                    _ => unreachable!(),
                };
                let value = term_text("_case_subject0", subjects[0].ty, representation);
                format!("{variant}({value})")
            }
        };
        let runtime = format!("RuntimeError::{error}");
        let runtime = if let MatchFailure::WithElse(Some(frames)) = failure {
            let error = if report_source {
                located_error(runtime, &frames.helper, &expr.span, representation)
            } else {
                sourced_error(runtime, Some(&frames.helper), &expr.span, representation)
            };
            if let Some(caller) = &frames.caller {
                format!(
                    "{error}.with_source_frame({})",
                    source_frame(caller, &expr.span, representation)
                )
            } else {
                error
            }
        } else {
            // The enclosing block can end on a later line than the match.
            // Both stack representations need the assignment site.
            let span = match failure {
                MatchFailure::Assignment(Some(span)) => span,
                _ => &expr.span,
            };
            if report_source && let Some(origin) = origin {
                located_error(runtime, origin, span, representation)
            } else {
                sourced_error(runtime, origin, span, representation)
            }
        };
        write!(rust, "return Err({runtime}); ").unwrap();
    }
    rust.push_str("} }");
    label.close(rust);
    // No message can match, so the block has nothing else.
    if select && rust[view_at..] == *"{ None } }" {
        rust.truncate(view_at);
        rust.push_str("None }");
    }
    // Bind the views that the clauses read, ahead of the first clause.
    rust.insert_str(view_at, &view_declarations(views, subjects));
}

/// Starts to track which subjects the code reads through a view.
pub(super) fn view_scope(subjects: &[TypedExpr]) -> Scope {
    Scope::enter(subjects.iter().map(|subject| match subject.ty {
        _ if is_bit_frame(subject) => Form::View,
        ty if ty.is_binary() => Form::Binary,
        _ => Form::Other,
    }))
}

/// Binds the views that were read.
pub(super) fn view_declarations(views: Scope, subjects: &[TypedExpr]) -> String {
    views
        .finish()
        .into_iter()
        .enumerate()
        .filter(|(_, used)| *used)
        .map(|(index, _)| {
            if is_bit_frame(&subjects[index]) {
                format!("let _case_view{index} = *_case_subject{index}; ")
            } else {
                format!("let _case_view{index} = _case_subject{index}.bit_view(); ")
            }
        })
        .collect()
}

/// Whether a subject is a piece of the bits that a comprehension reads. It is
/// a view already.
fn is_bit_frame(subject: &TypedExpr) -> bool {
    matches!(
        subject.kind,
        ExprKind::ForItem {
            bit_frame: true,
            ..
        }
    )
}

/// Takes the braces off a case that was written as an argument, if it has no
/// subject to declare, or off a handled try. The block or match inside is a
/// value by itself, but not behind an `&`, so only the caller can know that
/// this is fine.
pub(super) fn without_braces(case: &TypedExpr, rust: &mut String, start: usize) {
    let starts: &[&str] = match &case.kind {
        ExprKind::Case { subjects, .. } if subjects.is_empty() => &["'", "{"],
        ExprKind::TryHandle { .. } => &["match "],
        _ => return,
    };
    let inner = rust[start..]
        .strip_prefix("{ ")
        .and_then(|rest| rest.strip_suffix(" }"));
    if inner.is_some_and(|inner| {
        inner.ends_with('}') && starts.iter().any(|start| inner.starts_with(start))
    }) {
        rust.truncate(rust.len() - " }".len());
        rust.replace_range(start..start + "{ ".len(), "");
    }
}

/// Whether a clause changes the parameter that it matches in place.
pub(super) fn changes_parameter(subjects: &[TypedExpr], clause: &CaseClause) -> bool {
    tail_append(subjects, clause).is_some() || tail_cursor(subjects, clause).is_some()
}

struct TailCursor {
    binding: u32,
    parameter: u32,
    argument: usize,
    start: crate::analysis::BitPosition,
}

fn tail_append(subjects: &[TypedExpr], clause: &CaseClause) -> Option<(u32, u32, usize)> {
    use crate::analysis::BitPartKind;
    let ExprKind::TailCall {
        args,
        mechanism: TailMechanism::Loop(params),
        ..
    } = &clause.body.kind
    else {
        return None;
    };
    // Taking the prefix in the final argument preserves all earlier reads.
    let argument = args.len().checked_sub(1)?;
    let ExprKind::BitBuild(parts) = &args[argument].kind else {
        return None;
    };
    let prefix = parts.first()?;
    if !prefix.value.ty.is_binary()
        || !matches!(
            prefix.kind,
            BitPartKind::Slice(BitWidth::Remaining(1 | 2 | 4 | 8))
        )
    {
        return None;
    }
    let ExprKind::Variable(binding) = prefix.value.kind else {
        return None;
    };
    let (_, value) = clause
        .bindings
        .iter()
        .find(|(version, _)| *version == binding)?;
    let ExprKind::CaseValue { subject, steps } = &value.kind else {
        return None;
    };
    let parameter = params[argument];
    if !steps.is_empty()
        || !matches!(subjects[*subject].kind, ExprKind::Variable(version) if version == parameter)
    {
        return None;
    }
    let mut uses = 0;
    let mut count = |expr: &TypedExpr| {
        if matches!(expr.kind, ExprKind::Variable(version) if version == binding) {
            uses += 1;
        }
    };
    clause.body.walk(&mut count);
    for guard in &clause.guards {
        guard.walk(&mut count);
    }
    for check in &clause.checks {
        for value in check.expressions() {
            value.walk(&mut count);
        }
    }
    for (version, value) in &clause.bindings {
        if *version != binding {
            value.walk(&mut count);
        }
    }
    (uses == 1).then_some((binding, parameter, argument))
}

// Only remove a tail value when its sole use transfers it back to the same
// loop parameter. Guards, aliases, closures and escaping tails keep ordinary
// immutable binary values. Pattern checks still run in their original order.
fn tail_cursor(subjects: &[TypedExpr], clause: &CaseClause) -> Option<TailCursor> {
    let ExprKind::TailCall {
        args,
        mechanism: TailMechanism::Loop(params),
        ..
    } = &clause.body.kind
    else {
        return None;
    };
    for (argument, (arg, parameter)) in args.iter().zip(params).enumerate() {
        let ExprKind::Variable(binding) = arg.kind else {
            continue;
        };
        let Some((_, value)) = clause
            .bindings
            .iter()
            .find(|(version, _)| *version == binding)
        else {
            continue;
        };
        let ExprKind::CaseValue { subject, steps } = &value.kind else {
            continue;
        };
        let [
            MatchStep::Slice {
                start,
                end,
                ty: Type::Binary,
            },
        ] = steps.as_slice()
        else {
            continue;
        };
        if !subjects[*subject].ty.is_binary()
            || !matches!(subjects[*subject].kind, ExprKind::Variable(version) if version == *parameter)
        {
            continue;
        }
        // Require a remaining-tail check, rather than an arbitrary sized slice.
        if !clause.checks.iter().any(|check| matches!(check,
            MatchCheck::BitExtent { value, width: BitWidth::Remaining(8), start: tail_start, id }
                if bit_position(*tail_start) == bit_position(*start)
                    && bit_position(crate::analysis::BitPosition::SegmentEnd(*id)) == bit_position(*end)
                    && matches!(&value.kind, ExprKind::CaseValue { subject: source, steps } if source == subject && steps.is_empty())
        )) { continue; }
        let mut uses = 0;
        for check in &clause.checks {
            for value in check.expressions() {
                value.walk(&mut |expr| {
                    if matches!(expr.kind, ExprKind::Variable(version) if version == binding) {
                        uses += 1;
                    }
                });
            }
        }
        clause.body.walk(&mut |expr| {
            if matches!(expr.kind, ExprKind::Variable(version) if version == binding) {
                uses += 1;
            }
        });
        for guard in &clause.guards {
            guard.walk(&mut |expr| {
                if matches!(expr.kind, ExprKind::Variable(version) if version == binding) {
                    uses += 1;
                }
            });
        }
        for (version, value) in &clause.bindings {
            if *version != binding {
                value.walk(&mut |expr| {
                    if matches!(expr.kind, ExprKind::Variable(version) if version == binding) {
                        uses += 1;
                    }
                });
            }
        }
        if uses == 1 {
            return Some(TailCursor {
                binding,
                parameter: *parameter,
                argument,
                start: *start,
            });
        }
    }
    None
}

fn emit_cursor_transfer<'a>(
    body: &'a TypedExpr,
    cursor: TailCursor,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let ExprKind::TailCall {
        args,
        mechanism: TailMechanism::Loop(params),
        ..
    } = &body.kind
    else {
        unreachable!()
    };
    rust.push_str("{ ");
    // Complete all argument evaluation before changing the cursor, including
    // operations that can raise. Earlier aliases still see the original input.
    for (index, arg) in args.iter().enumerate() {
        if index == cursor.argument {
            continue;
        }
        write!(rust, "let _next{index} = ").unwrap();
        expression(arg, indices, rust, line, mappings, representation);
        rust.push_str("; ");
    }
    write!(
        rust,
        "v{}.advance_match({}); ",
        cursor.parameter,
        bit_position(cursor.start)
    )
    .unwrap();
    for (index, parameter) in params.iter().enumerate() {
        if index != cursor.argument {
            write!(rust, "v{parameter} = _next{index}; ").unwrap();
        }
    }
    rust.push_str("continue 'exn_self; } ");
}

pub(super) fn emit_attempts(
    report: &FunctionClauseAttempts,
    name: &str,
    clauses: &[CaseClause],
    indices: &BTreeMap<&FunctionId, usize>,
    line: usize,
    representation: Representation<'_>,
) -> (String, usize) {
    let mut rust = String::new();
    let mut mappings = Vec::new();
    let definition = if report.public { "def" } else { "defp" };
    for attempt in &report.clauses {
        let head = &attempt.head;
        let arity = head.patterns.len();
        let lowered_guards = match &attempt.checks {
            ClauseChecks::Lowered { index, .. } => Some(&clauses[*index].guards),
            ClauseChecks::Rejected { .. } => None,
        }
        .filter(|guards| guards.len() == head.guards.len());
        let mut guard_parts = String::new();
        let mut guard_checks = Vec::new();
        for (index, guard_head) in head.guards.iter().enumerate() {
            guard_parts.push_str("(\" when \", None), ");
            emit_guard_parts(
                guard_head,
                lowered_guards.map(|guards| &guards[index]),
                &mut guard_parts,
                &mut guard_checks,
            );
        }
        rust.push_str("{ ");
        if !guard_checks.is_empty() {
            write!(rust, "let mut _guards = [None; {}]; ", guard_checks.len()).unwrap();
        }
        match &attempt.checks {
            ClauseChecks::Rejected { pattern } => {
                write!(rust, "let mut _patterns = [None; {arity}]; ").unwrap();
                if let Some(index) = pattern {
                    write!(rust, "_patterns[{index}] = Some(false); ").unwrap();
                }
            }
            ClauseChecks::Lowered {
                index,
                pattern_ends,
                pattern_checks: ClausePatternChecks::Independent,
            } => {
                let clause = &clauses[*index];
                emit_pattern_statuses(
                    &clause.checks,
                    pattern_ends,
                    indices,
                    &mut rust,
                    line,
                    &mut mappings,
                    representation,
                );
                emit_independent_guards(
                    guard_checks,
                    clause,
                    indices,
                    &mut rust,
                    line,
                    &mut mappings,
                    representation,
                );
            }
            ClauseChecks::Lowered {
                index,
                pattern_checks: ClausePatternChecks::SingletonListRepeat,
                ..
            } => {
                let clause = &clauses[*index];
                emit_singleton_list_repeat(
                    clause,
                    indices,
                    &mut rust,
                    line,
                    &mut mappings,
                    representation,
                );
                emit_attempt_guards(
                    guard_checks
                        .into_iter()
                        .enumerate()
                        .filter_map(|(index, guard)| guard.map(|guard| (index, guard))),
                    std::iter::empty(),
                    indices,
                    &mut rust,
                    line,
                    &mut mappings,
                    representation,
                );
            }
            ClauseChecks::Lowered {
                index,
                pattern_ends,
                pattern_checks,
            } => {
                let clause = &clauses[*index];
                let checks = &clause.checks;
                let scalar_patterns = *pattern_checks == ClausePatternChecks::Scalar;
                if scalar_patterns {
                    emit_pattern_statuses(
                        checks,
                        pattern_ends,
                        indices,
                        &mut rust,
                        line,
                        &mut mappings,
                        representation,
                    );
                    rust.push_str("if ");
                    let start = pattern_ends.last().copied().unwrap_or(0);
                    emit_checks(
                        &checks[start..],
                        indices,
                        &mut rust,
                        line,
                        &mut mappings,
                        representation,
                        |_, _, _| {},
                    );
                } else {
                    // Guard narrowing can add checks after the patterns and change their bindings.
                    // Keep those guards behind all checks.
                    let guard_prefixes: Vec<_> = guard_checks
                        .iter()
                        .map(|guard| {
                            if pattern_ends.last().copied() == Some(checks.len()) {
                                guard.and_then(|guard| guard_argument_prefix(guard, clause))
                            } else {
                                None
                            }
                        })
                        .collect();
                    let mut emit_proven_guards =
                        |matched, rust: &mut String, mappings: &mut Vec<_>| {
                            let available = guard_checks
                                .iter_mut()
                                .zip(&guard_prefixes)
                                .enumerate()
                                .filter_map(|(index, (guard, prefix))| {
                                    if prefix.is_some_and(|prefix| prefix <= matched) {
                                        guard.take().map(|guard| (index, guard))
                                    } else {
                                        None
                                    }
                                });
                            let bindings = clause.bindings.iter().filter(|(_, value)| {
                                binding_argument(value).is_some_and(|argument| argument < matched)
                            });
                            emit_attempt_guards(
                                available,
                                bindings,
                                indices,
                                rust,
                                line,
                                mappings,
                                representation,
                            );
                        };
                    let initial = pattern_ends.partition_point(|end| *end == 0);
                    write!(rust, "let mut _matched = {initial}usize; ").unwrap();
                    emit_proven_guards(initial, &mut rust, &mut mappings);
                    rust.push_str("if ");
                    emit_checks(
                        checks,
                        indices,
                        &mut rust,
                        line,
                        &mut mappings,
                        representation,
                        |passed, rust, mappings| {
                            if pattern_ends.contains(&passed) {
                                let matched = pattern_ends.partition_point(|end| *end <= passed);
                                write!(rust, " && {{ _matched = {matched}; ").unwrap();
                                emit_proven_guards(matched, rust, mappings);
                                rust.push_str("true }");
                            }
                        },
                    );
                }
                rust.push_str(" { ");
                emit_attempt_guards(
                    guard_checks
                        .into_iter()
                        .enumerate()
                        .filter_map(|(index, guard)| guard.map(|guard| (index, guard))),
                    clause.bindings.iter(),
                    indices,
                    &mut rust,
                    line,
                    &mut mappings,
                    representation,
                );
                rust.push_str("} ");
                if !scalar_patterns {
                    write!(rust, "let _patterns = std::array::from_fn::<_, {arity}, _>(|index| (index <= _matched).then_some(index < _matched)); ").unwrap();
                }
            }
        }
        write!(rust, "format_function_attempt({definition:?}, {name:?}, &{:?}, &_patterns, &[{guard_parts}]) }}, ", head.patterns).unwrap();
    }
    (rust, report.total)
}

fn binding_argument(value: &TypedExpr) -> Option<usize> {
    match value.kind {
        ExprKind::CaseValue { subject, .. } => Some(subject),
        _ => None,
    }
}

fn guard_arguments(guard: &TypedExpr, clause: &CaseClause) -> Option<BTreeMap<u32, usize>> {
    let mut arguments = Some(BTreeMap::new());
    guard.walk(&mut |expression| match expression.kind {
        ExprKind::Variable(version) => {
            let binding = clause.bindings.iter().find(|(bound, _)| *bound == version);
            let argument = binding.and_then(|(_, value)| binding_argument(value));
            if let (Some(arguments), Some(argument)) = (&mut arguments, argument) {
                arguments.insert(version, argument);
            } else {
                arguments = None;
            }
        }
        ExprKind::CaseValue { .. } => arguments = None,
        _ => {}
    });
    arguments
}

fn guard_argument_prefix(guard: &TypedExpr, clause: &CaseClause) -> Option<usize> {
    let arguments = guard_arguments(guard, clause)?;
    Some(
        arguments
            .values()
            .map(|argument| argument + 1)
            .max()
            .unwrap_or(0),
    )
}

fn emit_pattern_statuses<'a>(
    checks: &'a [MatchCheck],
    pattern_ends: &[usize],
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    rust.push_str("let _patterns = [");
    let mut start = 0;
    for &end in pattern_ends {
        rust.push_str("Some(if ");
        emit_checks(
            &checks[start..end],
            indices,
            rust,
            line,
            mappings,
            representation,
            |_, _, _| {},
        );
        rust.push_str(" { true } else { false }), ");
        start = end;
    }
    rust.push_str("]; ");
}

fn emit_independent_guards<'a>(
    guards: Vec<Option<&'a TypedExpr>>,
    clause: &'a CaseClause,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let mut bindings = BTreeMap::new();
    let guards: Vec<_> = guards
        .into_iter()
        .enumerate()
        .filter_map(|(index, guard)| {
            let guard = guard?;
            bindings.extend(guard_arguments(guard, clause)?);
            Some((index, guard))
        })
        .collect();
    // Read a missing binding only if guard evaluation actually reaches it.
    for (version, value) in &clause.bindings {
        let Some(argument) = bindings.get(version) else {
            continue;
        };
        write!(
            rust,
            "let v{version} = if _patterns[{argument}] == Some(true) {{ Some("
        )
        .unwrap();
        expression(value, indices, rust, line, mappings, representation);
        rust.push_str(") } else { None }; ");
    }
    emit_attempt_guards(
        guards.into_iter(),
        std::iter::empty(),
        indices,
        rust,
        line,
        mappings,
        Representation {
            optional_guard_bindings: Some(&bindings),
            ..representation
        },
    );
}

fn emit_singleton_list_repeat<'a>(
    clause: &'a CaseClause,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let [list, repeated] = clause.checks.as_slice() else {
        unreachable!("singleton list and repeated variable checks");
    };
    let [(version, head)] = clause.bindings.as_slice() else {
        unreachable!("singleton list head binding");
    };
    write!(rust, "let (_patterns, v{version}) = if ").unwrap();
    emit_match_check(list, indices, rust, line, mappings, representation);
    rust.push_str(" { let _repeated = ");
    emit_match_check(repeated, indices, rust, line, mappings, representation);
    rust.push_str("; ([Some(true), Some(_repeated)], ");
    expression(head, indices, rust, line, mappings, representation);
    rust.push_str(") } else { ([Some(false), Some(true)], ");
    rust.push_str(&match_value(1, &[], representation));
    if needs_clone(head.ty, representation) {
        rust.push_str(".clone()");
    }
    rust.push_str(") }; ");
}

/// The bindings that the guards read, directly or through another binding:
/// O(size of the guards and bindings). A binding reads only earlier ones.
fn read_bindings<'a>(
    guards: impl Iterator<Item = &'a TypedExpr>,
    bindings: impl IntoIterator<Item = &'a (u32, TypedExpr)>,
) -> Vec<&'a (u32, TypedExpr)> {
    let mut read = BTreeSet::new();
    let add = |expression: &TypedExpr, read: &mut BTreeSet<u32>| {
        expression.walk(&mut |expression| {
            if let ExprKind::Variable(version) = expression.kind {
                read.insert(version);
            }
        });
    };
    for guard in guards {
        add(guard, &mut read);
    }
    let mut kept: Vec<_> = bindings.into_iter().collect();
    kept.reverse();
    kept.retain(|(version, value)| {
        let keep = read.contains(version);
        if keep {
            add(value, &mut read);
        }
        keep
    });
    kept.reverse();
    kept
}

fn emit_attempt_guards<'a>(
    guards: impl Iterator<Item = (usize, &'a TypedExpr)>,
    bindings: impl IntoIterator<Item = &'a (u32, TypedExpr)>,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let guards: Vec<_> = guards.collect();
    if guards.is_empty() {
        return;
    }
    rust.push_str("{ ");
    let bindings = read_bindings(guards.iter().map(|(_, guard)| *guard), bindings);
    emit_bindings(bindings, indices, rust, line, mappings, representation);
    // Blame examines each leaf independently after normal clause selection has failed.
    for (index, guard) in guards {
        write!(rust, "_guards[{index}] = Some(").unwrap();
        emit_guard(guard, indices, rust, line, mappings, representation);
        rust.push_str("); ");
    }
    rust.push_str("} ");
}

fn emit_guard_parts<'a>(
    head: &GuardHead,
    guard: Option<&'a TypedExpr>,
    parts: &mut String,
    checks: &mut Vec<Option<&'a TypedExpr>>,
) {
    match head {
        GuardHead::Check { text } => {
            let index = checks.len();
            write!(parts, "({text:?}, Some(_guards[{index}])), ").unwrap();
            checks.push(guard);
        }
        GuardHead::Boolean {
            operator,
            parenthesized,
            left,
            right,
        } => {
            let operation = match operator {
                GuardOperator::And => BooleanOp::And,
                GuardOperator::Or => BooleanOp::Or,
            };
            let (left_guard, right_guard) = match guard.map(|guard| &guard.kind) {
                Some(ExprKind::ShortBoolean(found, left, right)) if *found == operation => {
                    (Some(left.as_ref()), Some(right.as_ref()))
                }
                _ => (None, None),
            };
            if *parenthesized {
                parts.push_str("(\"(\", None), ");
            }
            emit_guard_parts(left, left_guard, parts, checks);
            let separator = format!(" {} ", operation.name());
            write!(parts, "({separator:?}, None), ").unwrap();
            emit_guard_parts(right, right_guard, parts, checks);
            if *parenthesized {
                parts.push_str("(\")\", None), ");
            }
        }
    }
}

/// The arm for the variants of a union that a pattern cannot match, if there
/// are any.
fn uncovered(ty: Type, covered: usize, representation: Representation<'_>) -> &'static str {
    match representation.shapes.layout(ty) {
        (Repr::Shape(_), Some(Shape::Union(members))) if covered < members.len() => "_ => None, ",
        _ => "",
    }
}

/// Removes the parentheses around a plain read such as `(*_variant0)`, which
/// needs them only before a field or a method. Answers whether it had any.
pub(super) fn ungroup(rust: &mut String, start: usize) -> bool {
    let is_plain = |ch: char| ch.is_ascii_alphanumeric() || "_*.[]&".contains(ch);
    let inner = rust[start..]
        .strip_prefix('(')
        .and_then(|rest| rest.strip_suffix(')'));
    // An empty pair is a value of its own.
    let grouped = inner.is_some_and(|inner| !inner.is_empty() && inner.chars().all(is_plain));
    if grouped {
        rust.pop();
        rust.remove(start);
    }
    grouped
}

/// Removes the parentheses around a whole value that ends with the statement.
/// Without a quote or a comma in it, each other one belongs to a pair.
fn ungroup_statement(rust: &mut String, start: usize) {
    let is_plain = |ch: char| ch.is_ascii_alphanumeric() || "_*.[]&<> ()".contains(ch);
    let value = &rust[start..];
    let mut depth = 0;
    let whole = value.len() > 2
        && value.starts_with('(')
        && value.chars().all(is_plain)
        && value.char_indices().all(|(index, ch)| {
            match ch {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => {}
            }
            depth > 0 || index + 1 == value.len()
        });
    if whole {
        rust.pop();
        rust.remove(start);
    }
}

/// Writes a value where nothing can bind closer than its parts do.
pub(super) fn operand<'a>(
    value: &'a TypedExpr,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let start = rust.len();
    expression(value, indices, rust, line, mappings, representation);
    ungroup(rust, start);
}

fn emit_bindings<'a>(
    bindings: impl IntoIterator<Item = &'a (u32, TypedExpr)>,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let bindings: Vec<_> = bindings.into_iter().collect();
    rust.push_str(&super::window::plan(
        bindings.iter().map(|(_, value)| value),
    ));
    for (version, value) in bindings {
        write!(
            rust,
            "let {}v{version}: {} = ",
            super::moves::mutability(*version),
            representation.rust_type(value.ty)
        )
        .unwrap();
        let start = rust.len();
        expression(value, indices, rust, line, mappings, representation);
        ungroup_statement(rust, start);
        rust.push_str("; ");
    }
    super::window::finish();
}

pub(super) fn field_lookup(
    access: &MapFieldAccess,
    subject: &str,
    key: Type,
    output: Type,
    representation: Representation<'_>,
) -> String {
    match access {
        MapFieldAccess::Map {
            domain,
            storage,
            field,
        } => {
            let lookup = map_lookup(subject, "&_key", key, *domain, representation);
            let shapes = representation.shapes;
            if !shapes.same_repr(*storage, *field) {
                let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(*storage) else {
                    unreachable!("literal map field has a subset of the storage layout");
                };
                let allowed = shapes.alternatives(field);
                let mut branches = format!("({lookup}).and_then(|value| match value {{ ");
                for (index, &member) in members.iter().enumerate() {
                    if shapes.contains_repr(allowed, member) {
                        let field = if needs_clone(member, representation) {
                            "value.clone()"
                        } else {
                            "*value"
                        };
                        let field = shapes.convert(field, member, output);
                        write!(branches, "Shape{id}::V{index}(value) => Some({field}), ").unwrap();
                    }
                }
                branches.push_str("_ => None, })");
                return branches;
            }
            let owned = if needs_clone(*field, representation) {
                "field.clone()"
            } else {
                "*field"
            };
            let result = representation.shapes.convert(owned, *field, output);
            format!("({lookup}).map(|field| {result})")
        }
        MapFieldAccess::Struct(entries) => {
            let name = if key.is_atom() {
                "Some(_key)".into()
            } else {
                let (Repr::Shape(id), Some(Shape::Union(members))) =
                    representation.shapes.layout(key)
                else {
                    unreachable!("struct lookup requires an atom key");
                };
                let member = members
                    .iter()
                    .position(|ty| ty.is_atom())
                    .expect("struct key can be an atom");
                format!("(match &_key {{ Shape{id}::V{member}(atom) => Some(*atom), _ => None }})")
            };
            let mut lookup = format!("match {name} {{ ");
            for (name, access) in entries {
                let (field, ty) = match access {
                    StructFieldAccess::Module(module) => (format!("{module:?}"), Type::ATOM),
                    StructFieldAccess::Field { index, ty } => {
                        let owned = if needs_clone(*ty, representation) {
                            ".clone()"
                        } else {
                            ""
                        };
                        (format!("{subject}.{index}{owned}"), *ty)
                    }
                };
                let result = representation.shapes.convert(&field, ty, output);
                write!(lookup, "Some({name:?}) => Some({result}), ").unwrap();
            }
            lookup.push_str("_ => None, }");
            lookup
        }
    }
}

pub(super) fn integer_size(ty: Type, representation: Representation<'_>) -> String {
    let conversion = if representation.bigint {
        "match _size { Integer::Small(value) => usize::try_from(value).ok(), Integer::Big(value) => usize::try_from(value.as_ref()).ok() }"
    } else {
        "usize::try_from(_size).ok()"
    };
    if let Repr::Shape(id) = representation.shapes.repr(ty) {
        let member = representation
            .shapes
            .alternatives(&ty)
            .iter()
            .position(|ty| ty.is_integer())
            .expect("size union contains an integer");
        format!("|size| match size {{ Shape{id}::V{member}(_size) => {conversion}, _ => None }}")
    } else {
        format!("|_size| {conversion}")
    }
}

fn match_subject<'a>(
    value: &'a TypedExpr,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) -> String {
    let ExprKind::CaseValue { subject, steps } = &value.kind else {
        unreachable!("pattern requires a match subject");
    };
    mappings.push(Mapping {
        generated_line: line,
        node: &value.id,
        source: &value.span,
    });
    match_value(*subject, steps, representation)
}

fn guard_test(ty: Type, representation: Representation<'_>) -> String {
    if ty.is_atom() {
        return "matches!(_guard, Ok(\"true\"))".into();
    }
    if let (Repr::Shape(id), Some(Shape::Union(members))) = representation.shapes.layout(ty)
        && let Some(index) = members.iter().position(|ty| ty.is_atom())
    {
        return format!("matches!(_guard, Ok(Shape{id}::V{index}(\"true\")))");
    }
    "false".into()
}

pub(super) fn map_key_order(left: Type, right: Type, representation: Representation<'_>) -> String {
    let shapes = representation.shapes;
    if shapes.uses_encoded_keys(left) || shapes.uses_encoded_keys(right) {
        let left = super::map_keys::identity("_left", left, representation);
        let right = super::map_keys::identity("_right", right, representation);
        return format!("({left}).term_cmp(&({right}))");
    }
    for (side, ty) in [("_left", left), ("_right", right)] {
        if let (Repr::Shape(id), Some(Shape::Union(members))) = representation.shapes.layout(ty) {
            let mut order = format!("match {side} {{ ");
            for (member, &ty) in members.iter().enumerate() {
                let comparison = if side == "_left" {
                    map_key_order(ty, right, representation)
                } else {
                    map_key_order(left, ty, representation)
                };
                write!(order, "Shape{id}::V{member}({side}) => {comparison}, ").unwrap();
            }
            order.push('}');
            return order;
        }
    }
    match (
        representation.shapes.get(left),
        representation.shapes.get(right),
    ) {
        (Some(Shape::Tuple(left)), Some(Shape::Tuple(right))) => {
            let arity = left.len().cmp(&right.len());
            let mut order = format!("std::cmp::Ordering::{arity:?}");
            if arity.is_eq() {
                for (index, (&left, &right)) in left.iter().zip(right).enumerate() {
                    let field = map_key_order(left, right, representation);
                    write!(order, ".then_with(|| {{ let _left = &_left.{index}; let _right = &_right.{index}; {field} }})").unwrap();
                }
            }
            return order;
        }
        (Some(Shape::Tuple(_)), _) if right.is_binary() => {
            return "std::cmp::Ordering::Less".into();
        }
        (_, Some(Shape::Tuple(_))) if left.is_binary() => {
            return "std::cmp::Ordering::Greater".into();
        }
        (Some(Shape::Tuple(_)), _) => return "std::cmp::Ordering::Greater".into(),
        (_, Some(Shape::Tuple(_))) => return "std::cmp::Ordering::Less".into(),
        _ => {}
    }
    match (left, right) {
        (Type::Float, Type::Float) => {
            "f64::from_bits(_left.0).total_cmp(&f64::from_bits(_right.0))".into()
        }
        (Type::Integer, Type::Float) => "std::cmp::Ordering::Less".into(),
        (Type::Float, Type::Integer) => "std::cmp::Ordering::Greater".into(),
        _ => scalar_order(Comparison::Less, left, right, representation).into(),
    }
}

fn emit_checks<'a>(
    checks: &'a [MatchCheck],
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
    mut after_check: impl FnMut(usize, &mut String, &mut Vec<Mapping<'a>>),
) {
    if checks.is_empty() {
        rust.push_str("true");
    }
    for (index, check) in checks.iter().enumerate() {
        if index > 0 {
            rust.push_str(" && ");
        }
        emit_match_check(check, indices, rust, line, mappings, representation);
        after_check(index + 1, rust, mappings);
    }
}

fn emit_guard<'a>(
    guard: &'a TypedExpr,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    rust.push_str("{ let _guard = (|| -> Result<_, RuntimeError> { Ok(");
    let test = if matches!(guard.kind, ExprKind::Compare(..)) {
        // The guard consumes a successful comparison as a Boolean.
        mappings.push(Mapping {
            generated_line: line,
            node: &guard.id,
            source: &guard.span,
        });
        comparison_expression(guard, indices, rust, line, mappings, representation, false);
        "matches!(_guard, Ok(true))".into()
    } else {
        expression(guard, indices, rust, line, mappings, representation);
        guard_test(guard.ty, representation)
    };
    write!(rust, ") }})(); {test} }}").unwrap();
}

fn emit_match_check<'a>(
    check: &'a MatchCheck,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    match check {
        MatchCheck::AvailableModule(value) => {
            rust.push_str("module_available(");
            expression(value, indices, rust, line, mappings, representation);
            rust.push(')');
        }
        MatchCheck::Predicate(check) => {
            rust.push('(');
            expression(check, indices, rust, line, mappings, representation);
            rust.push_str(") == \"true\"");
        }
        MatchCheck::BitExtent {
            value,
            start,
            width,
            id,
        } => {
            let value = match_bit_subject(value, line, mappings, representation);
            let bits = super::view::bits(&value);
            let start = bit_position(*start);
            write!(rust, "let Some(_bit_end{id}) = ").unwrap();
            match width {
                BitWidth::Constant(width) => {
                    write!(rust, "checked_bit_end({bits}, {start}, {width})").unwrap();
                }
                BitWidth::Remaining(unit) => {
                    write!(rust, "bit_remainder_end({bits}, {start}, {unit})").unwrap();
                }
                BitWidth::Sized {
                    value: size,
                    unit,
                    bindings,
                } => {
                    rust.push_str("{ ");
                    emit_bindings(bindings, indices, rust, line, mappings, representation);
                    rust.push_str("let _size = (|| -> Result<_, RuntimeError> { Ok(");
                    expression(size, indices, rust, line, mappings, representation);
                    let size = integer_size(size.ty, representation);
                    write!(rust, ") }})().ok(); _size.and_then({size}).and_then(|size| size.checked_mul({unit})).and_then(|width| checked_bit_end({bits}, {start}, width)) }}").unwrap();
                }
            }
        }
        MatchCheck::BitDecode {
            value,
            start,
            decoder,
            id,
        } => {
            let value = match_bit_subject(value, line, mappings, representation);
            let position = bit_position(*start);
            match decoder {
                BitDecoder::Float { end, order } => {
                    let width = bit_width(*start, *end);
                    let little = little_endian(*order);
                    let view = super::view::open(&value);
                    write!(
                        rust,
                        "let Some(_decoded{id}) = {view}.float({position}, {width}, {little})"
                    )
                    .unwrap();
                }
                BitDecoder::Unicode { encoding, order } => {
                    let decode = match encoding {
                        BitEncoding::Utf8 => format!("utf8({position})"),
                        BitEncoding::Utf16 => {
                            format!("utf16({position}, {})", little_endian(*order))
                        }
                        BitEncoding::Utf32 => {
                            format!("utf32({position}, {})", little_endian(*order))
                        }
                    };
                    let view = super::view::open(&value);
                    write!(
                        rust,
                        "let Some((_decoded{id}, _bit_end{id})) = {view}.{decode}"
                    )
                    .unwrap();
                }
            }
        }
        MatchCheck::ListPrefix {
            value,
            id,
            len,
            exact,
        } => {
            let value = match_subject(value, line, mappings, representation);
            write!(rust, "let Some((_list_items{id}, _list_tail{id})) = ({value}).match_prefix::<{len}>({exact})").unwrap();
        }
        MatchCheck::ConsFields {
            value,
            members,
            output,
            id,
        } => {
            let expression = match_subject(value, line, mappings, representation);
            let union = match representation.shapes.layout(value.ty) {
                (Repr::Shape(shape), Some(Shape::Union(_))) => Some(shape),
                _ => None,
            };
            write!(rust, "let Some(_tuple{id}) = {{ match &({expression}) {{ ").unwrap();
            for member in members {
                if let Some(shape) = union {
                    write!(rust, "Shape{shape}::V{}(_list) => ", member.index).unwrap();
                } else {
                    rust.push_str("_list => ");
                }
                let count = member.heads.len();
                let shapes = representation.shapes;
                let improper = match shapes.get(member.layout) {
                    Some(Shape::ImproperList { terminal, .. }) => Some(*terminal),
                    _ => None,
                };
                let recursive = match shapes.get(member.layout) {
                    Some(Shape::RecursiveList(leaf)) => Some(*leaf),
                    _ => None,
                };
                let list = improper.is_some()
                    || recursive.is_some()
                    || shapes.list_element(member.layout).is_some();
                if list {
                    let prefix = if improper.is_some() {
                        "_list.0"
                    } else {
                        "_list"
                    };
                    write!(
                        rust,
                        "{prefix}.match_prefix::<{count}>(false).map(|(_items, _rest)| ("
                    )
                    .unwrap();
                } else {
                    rust.push_str("Some((");
                }
                for (index, (&head, &target)) in member.heads.iter().zip(output).enumerate() {
                    if !super::moves::reads_column(check, index) {
                        rust.push_str("(), ");
                        continue;
                    }
                    if let Some(leaf) = recursive {
                        let leaf = shapes.convert(
                            &super::owned("*_leaf", leaf, representation),
                            leaf,
                            target,
                        );
                        let branch = shapes.convert("_branch.clone()", member.layout, target);
                        write!(
                            rust,
                            "match _items[{index}] {{ RecursiveItem::Leaf(_leaf) => {leaf}, RecursiveItem::Branch(_branch) => {branch}, }}, "
                        )
                        .unwrap();
                        continue;
                    }
                    let field = if list {
                        format!("*_items[{index}]")
                    } else {
                        format!("_list{}.0", ".1".repeat(index))
                    };
                    let field = super::owned(&field, head, representation);
                    write!(
                        rust,
                        "{}, ",
                        representation.shapes.convert(&field, head, target)
                    )
                    .unwrap();
                }
                let result = if !super::moves::reads_column(check, count) {
                    "()".to_owned()
                } else if let Some(terminal) = improper {
                    improper_remainder(
                        "_list",
                        "_rest",
                        member.layout,
                        terminal,
                        output[count],
                        shapes,
                    )
                } else {
                    let tail = if list {
                        "_rest".into()
                    } else {
                        let rest = format!("_list{}", ".1".repeat(count));
                        super::owned(&rest, member.tail, representation)
                    };
                    shapes.convert(&tail, member.tail, output[count])
                };
                write!(rust, "{result}, )), ").unwrap();
            }
            rust.push_str(uncovered(value.ty, members.len(), representation));
            rust.push_str("} }");
        }
        MatchCheck::ListFields {
            value,
            members,
            element,
            tail,
            id,
            len,
            exact,
        } => {
            let Repr::Shape(shape) = representation.shapes.repr(value.ty) else {
                unreachable!("list projection requires a union");
            };
            let others = uncovered(value.ty, members.len(), representation);
            let value = match_subject(value, line, mappings, representation);
            write!(
                rust,
                "let Some((_list_fields{id}, _list_tail{id})) = {{ match &({value}) {{ "
            )
            .unwrap();
            for (member, list_type, source) in members {
                let rest = representation.shapes.convert("_rest", *list_type, *tail);
                let fields = match element {
                    Some(target) => {
                        let source = source.expect("nonempty prefix has elements");
                        let owned = if needs_clone(source, representation) {
                            "_items[index].clone()"
                        } else {
                            "*_items[index]"
                        };
                        let item = representation.shapes.convert(owned, source, *target);
                        let target = representation.rust_type(*target);
                        format!("std::array::from_fn::<{target}, {len}, _>(|index| {item})")
                    }
                    None => "[] as [(); 0]".to_owned(),
                };
                write!(rust, "Shape{shape}::V{member}(list) => list.match_prefix::<{len}>({exact}).map(|(_items, _rest)| ({fields}, {rest})), ").unwrap();
            }
            rust.push_str(others);
            rust.push_str("} }");
        }
        MatchCheck::MapField {
            value,
            key,
            domain,
            id,
        } => {
            let value = match_subject(value, line, mappings, representation);
            write!(
                rust,
                "let Some(_map_value{id}) = {{ let _key: {} = ",
                representation.rust_type(key.ty)
            )
            .unwrap();
            expression(key, indices, rust, line, mappings, representation);
            let lookup = map_lookup(
                &format!("({value})"),
                "&_key",
                key.ty,
                *domain,
                representation,
            );
            write!(rust, "; {lookup} }}").unwrap();
        }
        MatchCheck::MapFields {
            value,
            key,
            members,
            output,
            id,
        } => {
            let subject = match_subject(value, line, mappings, representation);
            write!(
                rust,
                "let Some(_map_value{id}) = {{ let _key: {} = ",
                representation.rust_type(key.ty)
            )
            .unwrap();
            expression(key, indices, rust, line, mappings, representation);
            if let (Repr::Shape(shape), Some(Shape::Union(_))) =
                representation.shapes.layout(value.ty)
            {
                write!(rust, "; match &({subject}) {{ ").unwrap();
                for (member, access) in members {
                    let found = field_lookup(access, "member", key.ty, *output, representation);
                    let name = super::unread::or_wildcard("member", &found);
                    write!(rust, "Shape{shape}::V{member}({name}) => {found}, ").unwrap();
                }
                rust.push_str(uncovered(value.ty, members.len(), representation));
                rust.push_str("} }");
            } else {
                let [(_, access)] = members.as_slice() else {
                    unreachable!("concrete field projection has one representation");
                };
                let found = field_lookup(
                    access,
                    &format!("({subject})"),
                    key.ty,
                    *output,
                    representation,
                );
                write!(rust, "; {found} }}").unwrap();
            }
        }
        MatchCheck::Variant { value, member, id } => {
            let Repr::Shape(shape) = representation.shapes.repr(value.ty) else {
                unreachable!("variant match requires a union");
            };
            let value = match_subject(value, line, mappings, representation);
            write!(
                rust,
                "let Shape{shape}::V{member}(_variant{id}) = &({value})"
            )
            .unwrap();
        }
        MatchCheck::Variants {
            value,
            members,
            output,
            id,
        } => {
            let Repr::Shape(shape) = representation.shapes.repr(value.ty) else {
                unreachable!("variant match requires a union");
            };
            let others = uncovered(value.ty, members.len(), representation);
            let value = match_subject(value, line, mappings, representation);
            write!(rust, "let Some(_variants{id}) = {{ match &({value}) {{ ").unwrap();
            for (member, ty) in members {
                let owned = if needs_clone(*ty, representation) {
                    "value.clone()"
                } else {
                    "*value"
                };
                let narrowed = representation.shapes.convert(owned, *ty, *output);
                write!(rust, "Shape{shape}::V{member}(value) => Some({narrowed}), ").unwrap();
            }
            rust.push_str(others);
            rust.push_str("} }");
        }
        MatchCheck::TupleFields {
            value,
            members,
            output,
            id,
        } => {
            let Repr::Shape(shape) = representation.shapes.repr(value.ty) else {
                unreachable!("tuple projection requires a union");
            };
            let others = uncovered(value.ty, members.len(), representation);
            let value = match_subject(value, line, mappings, representation);
            write!(rust, "let Some(_tuple{id}) = {{ match &({value}) {{ ").unwrap();
            for (member, fields) in members {
                let mut copied = String::new();
                for (index, (&source, &target)) in fields.iter().zip(output).enumerate() {
                    if !super::moves::reads_column(check, index) {
                        copied.push_str("(), ");
                        continue;
                    }
                    let owned = if needs_clone(source, representation) {
                        ".clone()"
                    } else {
                        ""
                    };
                    let field = representation.shapes.convert(
                        &format!("member.{index}{owned}"),
                        source,
                        target,
                    );
                    write!(copied, "{field}, ").unwrap();
                }
                let name = super::unread::or_wildcard("member", &copied);
                write!(
                    rust,
                    "Shape{shape}::V{member}({name}) => Some(({copied})), "
                )
                .unwrap();
            }
            rust.push_str(others);
            rust.push_str("} }");
        }
    }
}

// Like `match_subject`, but a binary case subject is read through the view
// bound once for its case.
fn match_bit_subject<'a>(
    value: &'a TypedExpr,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) -> String {
    if let ExprKind::CaseValue { subject, steps } = &value.kind
        && steps.is_empty()
        && super::view::use_view(*subject)
    {
        mappings.push(Mapping {
            generated_line: line,
            node: &value.id,
            source: &value.span,
        });
        return format!("_case_view{subject}");
    }
    match_subject(value, line, mappings, representation)
}

#[cfg(test)]
mod ungroup_tests {
    use super::ungroup;

    #[test]
    fn removes_only_the_parentheses_of_a_plain_read() {
        let cases = [
            ("(*_case_subject0)", "*_case_subject0"),
            ("()", "()"),
            ("(&value.0)", "&value.0"),
            ("(a + b)", "(a + b)"),
            ("(*a).b", "(*a).b"),
            ("(a).(b)", "(a).(b)"),
        ];
        for (text, expected) in cases {
            let mut rust = format!("= {text}");
            ungroup(&mut rust, 2);
            assert_eq!(rust, format!("= {expected}"));
        }
    }
}
