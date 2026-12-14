use super::{
    Mapping, Representation, actor_frames, bit_position, bit_width, borrow_expression, coerce,
    comparison_expression, expression, improper_remainder, little_endian, located_error,
    map_lookup, match_value, needs_clone, scalar_order, source_frame, sourced_error, type_name,
};
use crate::analysis::{
    BitDecoder, BitWidth, BooleanOp, CaseClause, ClauseChecks, ClausePatternChecks, ExprKind,
    FunctionClauseAttempts, FunctionId, MapFieldAccess, MatchCheck, MatchFailure, MatchStep,
    StructFieldAccess, TailMechanism, Type, TypedExpr,
};
use crate::compare::Comparison;
use crate::shapes::Shape;
use crate::wire::{BitEncoding, GuardHead, GuardOperator};
use std::collections::BTreeMap;
use std::fmt::Write as _;

pub(super) fn emit<'a>(
    expr: &'a TypedExpr,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    if let Some((subject, clause, binding)) = super::moves::simple_assignment(expr) {
        let name = type_name(subject.ty, representation);
        write!(rust, "{{ let v{binding}: {name} = ").unwrap();
        expression(subject, indices, rust, line, mappings, representation);
        rust.push_str("; ");
        let _moved = super::moves::ClauseScope::enter(super::moves::single_use_bindings(clause));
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
    } = &expr.kind
    else {
        unreachable!("case emitter requires an ordered case");
    };
    rust.push_str("{ ");
    for (index, subject) in subjects.iter().enumerate() {
        write!(rust, "let _case_subject{index}").unwrap();
        if !matches!(
            subject.kind,
            ExprKind::ForItem {
                bit_frame: true,
                ..
            }
        ) {
            write!(rust, ": &{}", type_name(subject.ty, representation)).unwrap();
        }
        rust.push_str(" = ");
        borrow_expression(subject, indices, rust, line, mappings, representation);
        rust.push_str("; ");
    }
    let views = subjects
        .iter()
        .map(|subject| {
            subject.ty == Type::Binary
                && !matches!(
                    subject.kind,
                    ExprKind::ForItem {
                        bit_frame: true,
                        ..
                    }
                )
        })
        .collect();
    let views = super::view::Scope::enter(views);
    let _case_moves = super::moves::CaseScope::enter();
    let view_at = rust.len();
    rust.push_str("'exn_case: { ");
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
        if movable {
            super::moves::set_subjects(super::moves::movable_subjects(clause, subjects, failure));
        }
        let _moved = movable
            .then(|| super::moves::ClauseScope::enter(super::moves::single_use_bindings(clause)));
        emit_bindings(
            clause.bindings.iter().filter(|(version, _)| {
                cursor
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
        super::moves::set_subjects(Default::default());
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
        if select {
            write!(rust, "break 'exn_case Some(ReceiveArm::Case{index}(").unwrap();
            for (version, _) in &clause.bindings {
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
        } else if clause.body.diverges() {
            expression(&clause.body, indices, rust, line, mappings, representation);
            rust.push_str("; ");
        } else {
            write!(
                rust,
                "let _body: {} = ",
                type_name(clause.body.ty, representation)
            )
            .unwrap();
            expression(&clause.body, indices, rust, line, mappings, representation);
            let result = coerce("_body", clause.body.ty, expr.ty, representation.shapes);
            write!(rust, "; break 'exn_case {result}; ").unwrap();
        }
        if guarded {
            rust.push_str("} ");
        }
        if has_checks || needs_scope {
            rust.push_str("} ");
        }
    }
    if *exhaustive
        && clauses
            .last()
            .is_some_and(|clause| !clause.checks.is_empty() || !clause.guards.is_empty())
    {
        rust.push_str("unreachable!(\"all native variants handled\"); ");
    } else if select {
        if !exhaustive {
            rust.push_str("None ");
        }
    } else if !exhaustive && matches!(failure, MatchFailure::Comprehension) {
        rust.push_str("continue 'exn_for; ");
    } else if !exhaustive && matches!(failure, MatchFailure::BinaryFrame) {
        rust.push_str(if representation.bigint {
            "break 'exn_case Integer::Small(-1); "
        } else {
            "break 'exn_case -1i64; "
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
                    failures
                        .function_clause
                        .as_ref()
                        .is_some_and(|layout| layout.arguments.contains(ty))
                })
            {
                let member = representation
                    .match_exception_terms
                    .binary_search(ty)
                    .expect("actor function arguments retained");
                let mut items = Vec::with_capacity(subjects.len());
                if let Some(element) = representation.shapes.list_element(*ty).flatten() {
                    items.extend(subjects.iter().enumerate().map(|(index, subject)| {
                        coerce(
                            &format!("(*_case_subject{index}).clone()"),
                            subject.ty,
                            element,
                            representation.shapes,
                        )
                    }));
                }
                format!(
                    "TypedFunctionClause {{ function: {}, arguments: Box::new(MatchExceptionTerm::V{member}(List::from_array([{}]))) }}",
                    function
                        .as_ref()
                        .expect("typed named clause failure has source metadata"),
                    items.join(", ")
                )
            } else if let (Some(function), Some(mfa)) = (function, mfa) {
                if report_source {
                    let values = subjects
                        .iter()
                        .enumerate()
                        .map(|(index, subject)| {
                            value_text(&format!("_case_subject{index}"), subject.ty, representation)
                        })
                        .collect::<Vec<_>>();
                    let (attempts, total) = mfa.attempts.as_ref().map_or_else(
                        || (String::new(), 0),
                        |report| {
                            emit_attempts(
                                report,
                                &mfa.id.name,
                                clauses,
                                indices,
                                line,
                                representation,
                            )
                        },
                    );
                    format!(
                        "SourceFunctionClause({function}, Some(Box::new(NativeClauseReport {{ arguments: Box::new([{}]), attempts: Box::new([{attempts}]), total: {total} }})))",
                        values.join(", ")
                    )
                } else {
                    format!("SourceFunctionClause({function}, None)")
                }
            } else {
                format!("FunctionClause({:?})", id.to_string())
            }
        } else {
            let exception = failure
                .exception()
                .expect("non-exception alternatives handled");
            if let Ok(member) = representation
                .match_exception_terms
                .binary_search(&subjects[0].ty)
            {
                let class = exception.class();
                let description = exception.description();
                format!(
                    "TypedMatchException {{ class: {class:?}, description: {description:?}, term: Box::new(MatchExceptionTerm::V{member}(_case_subject0.clone())) }}"
                )
            } else {
                let variant = match failure {
                    MatchFailure::Case | MatchFailure::SourceCase => "CaseClause",
                    MatchFailure::Assignment(_) => "Match",
                    MatchFailure::WithElse(_) => "WithClause",
                    MatchFailure::TryElse => "TryClause",
                    _ => unreachable!(),
                };
                let value = value_text("_case_subject0", subjects[0].ty, representation);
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
        } else if report_source && let Some(origin) = origin {
            let span = match failure {
                MatchFailure::Assignment(Some(span)) => span,
                _ => &expr.span,
            };
            located_error(runtime, origin, span, representation)
        } else {
            sourced_error(runtime, origin, &expr.span, representation)
        };
        write!(rust, "return Err({runtime}); ").unwrap();
    }
    rust.push_str("} }");
    // Bind the views that the clauses read, ahead of the first clause.
    let declarations: String = views
        .finish()
        .into_iter()
        .enumerate()
        .filter(|(_, used)| *used)
        .map(|(index, _)| format!("let _case_view{index} = _case_subject{index}.bit_view(); "))
        .collect();
    rust.insert_str(view_at, &declarations);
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
    if prefix.value.ty != Type::Binary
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
        if subjects[*subject].ty != Type::Binary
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

fn emit_attempts(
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
            guard_parts.push_str("NativeGuardPart::Text(\" when \"), ");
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

fn emit_attempt_guards<'a>(
    guards: impl Iterator<Item = (usize, &'a TypedExpr)>,
    bindings: impl IntoIterator<Item = &'a (u32, TypedExpr)>,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let mut guards = guards.peekable();
    if guards.peek().is_none() {
        return;
    }
    rust.push_str("{ ");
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
            write!(
                parts,
                "NativeGuardPart::Check({text:?}, _guards[{index}]), "
            )
            .unwrap();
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
                parts.push_str("NativeGuardPart::Text(\"(\"), ");
            }
            emit_guard_parts(left, left_guard, parts, checks);
            let separator = format!(" {} ", operation.name());
            write!(parts, "NativeGuardPart::Text({separator:?}), ").unwrap();
            emit_guard_parts(right, right_guard, parts, checks);
            if *parenthesized {
                parts.push_str("NativeGuardPart::Text(\")\"), ");
            }
        }
    }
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
            "let v{version}: {} = ",
            type_name(value.ty, representation)
        )
        .unwrap();
        expression(value, indices, rust, line, mappings, representation);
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
            if storage != field {
                let (Type::Shape(id), Some(Shape::Union(members))) =
                    (*storage, shapes.get(*storage))
                else {
                    unreachable!("literal map field has a subset of the storage layout");
                };
                let allowed = shapes.alternatives(field);
                let mut branches = format!("({lookup}).and_then(|value| match value {{ ");
                for (index, &member) in members.iter().enumerate() {
                    if allowed.contains(&member) {
                        let field = if needs_clone(member, representation) {
                            "value.clone()"
                        } else {
                            "*value"
                        };
                        let field = coerce(field, member, output, shapes);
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
            let result = coerce(owned, *field, output, representation.shapes);
            format!("({lookup}).map(|field| {result})")
        }
        MapFieldAccess::Struct(entries) => {
            let name = if key.is_atom() {
                "Some(_key)".into()
            } else {
                let (Type::Shape(id), Some(Shape::Union(members))) =
                    (key, representation.shapes.get(key))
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
                let result = coerce(&field, ty, output, representation.shapes);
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
    if let Type::Shape(id) = ty {
        let member = representation
            .shapes
            .alternatives(&ty)
            .iter()
            .position(|ty| *ty == Type::Integer)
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
    if let (Type::Shape(id), Some(Shape::Union(members))) = (ty, representation.shapes.get(ty))
        && let Some(index) = members.iter().position(|ty| ty.is_atom())
    {
        return format!("matches!(_guard, Ok(Shape{id}::V{index}(\"true\")))");
    }
    "false".into()
}

pub(super) fn value_text(value: &str, ty: Type, representation: Representation<'_>) -> String {
    if representation
        .shapes
        .recursive_source_stack_body(ty)
        .is_some()
    {
        return format!("inspect_recursive_source_stack({value})");
    }
    if representation
        .shapes
        .recursive_actor_exit_body(ty)
        .is_some()
    {
        return format!("inspect_recursive_exit({value})");
    }
    if let Type::Shape(id) = ty
        && representation.shapes.recursive_map_body(ty).is_some()
    {
        return format!("inspect_recursive_map_{id}({value})");
    }

    match ty {
        Type::Atom(_) => format!("inspect_atom(*({value}))"),
        Type::Integer => format!("({value}).to_string()"),
        Type::Float => format!("format!(\"{{:?}}\", f64::from_bits(({value}).0))"),
        Type::Bitstring => format!("({value}).bit_view().inspect_segments()"),
        Type::Binary => {
            let bytes = if representation.owned_binary {
                format!("({value}).as_bytes()")
            } else {
                format!("*({value})")
            };
            format!("inspect_binary({bytes})")
        }
        Type::Shape(id) => match representation.shapes.get(ty).expect("interned case type") {
            Shape::Union(members) => {
                let mut text = format!("match {value} {{ ");
                for (index, ty) in members.iter().enumerate() {
                    let text_for_type = value_text("_member", *ty, representation);
                    write!(text, "Shape{id}::V{index}(_member) => {text_for_type}, ").unwrap();
                }
                text.push('}');
                text
            }
            Shape::Tuple(fields) => {
                let fields: Vec<_> = fields
                    .iter()
                    .enumerate()
                    .map(|(index, ty)| {
                        value_text(&format!("&({value}).{index}"), *ty, representation)
                    })
                    .collect();
                format!("inspect_sequence(\"{{\", \"}}\", [{}])", fields.join(", "))
            }
            Shape::List(Some(element)) => list_text(value, *element, representation),
            Shape::ListPrefix { element, .. } => list_text(value, *element, representation),
            Shape::List(None) => "\"[]\".to_owned()".into(),
            Shape::ImproperCons { .. } => {
                let (heads, tail) = representation.shapes.cons_prefix(ty);
                let tail_ref = format!("&({value}){}", ".1".repeat(heads.len()));
                let tail = value_text(&tail_ref, tail, representation);
                let fields = heads
                    .iter()
                    .enumerate()
                    .map(|(index, &head)| {
                        let field = format!("&({value}){}.0", ".1".repeat(index));
                        value_text(&field, head, representation)
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(r#"format!("[{{}} | {{}}]", [{fields}].join(", "), {tail})"#)
            }
            Shape::RecursiveList(leaf) => {
                let leaf = value_text("_leaf", *leaf, representation);
                format!("inspect_recursive_list({value}, &|_leaf| {leaf})")
            }
            Shape::ImproperList { item, terminal } => {
                let head = value_text("_head", *item, representation);
                let terminal = value_text(&format!("&({value}).1"), *terminal, representation);
                format!(
                    r#"format!("[{{}} | {{}}]", ({value}).0.iter().map(|_head| {head}).collect::<Vec<_>>().join(", "), {terminal})"#
                )
            }
            Shape::Map(Some((key, item)), _) => map_text(value, *key, *item, representation),
            Shape::Map(None, _) => "\"%{}\".to_owned()".into(),
            Shape::Struct {
                module,
                fields,
                declaration_order,
            } => {
                let fields: Vec<_> = declaration_order
                    .iter()
                    .filter(|&&index| fields[index].0 != "__exception__")
                    .map(|&index| {
                        let (field, ty) = &fields[index];
                        let text = value_text(&format!("&({value}).{index}"), *ty, representation);
                        format!("format!(\"{{}}: {{}}\", atom_key({field:?}), {text})")
                    })
                    .collect();
                format!(
                    "format!(\"%{{}}{{}}\", inspect_atom({module:?}), inspect_sequence(\"{{\", \"}}\", [{}]))",
                    fields.join(", ")
                )
            }
            Shape::Function { id, .. } => format!("{:?}.to_owned()", format!("&{id}")),
            Shape::Closure { .. }
            | Shape::StreamIterate { .. }
            | Shape::StreamUnfold { .. }
            | Shape::StreamResource { .. } => "\"anonymous function\".to_owned()".into(),
            Shape::RegexProgram => "\"compiled regex pattern\".to_owned()".into(),
            Shape::BinaryPatternReference => "\"<binary pattern reference>\".to_owned()".into(),
            Shape::ActorPid => "\"<local PID>\".to_owned()".into(),
            Shape::TcpSocket => "\"<local TCP socket>\".to_owned()".into(),
            Shape::RawFile { .. } => "\"<local raw file descriptor>\".to_owned()".into(),
            Shape::UdpSocket => "\"<local UDP socket>\".to_owned()".into(),
            Shape::ForeignHandle(_) => "\"<scoped C handle>\".to_owned()".into(),
            Shape::ActorReference => "\"<local reference>\".to_owned()".into(),
        },
        Type::BinaryList => list_text(value, Type::Binary, representation),
    }
}

fn list_text(value: &str, element: Type, representation: Representation<'_>) -> String {
    let item = value_text("_item", element, representation);
    let list = format!("inspect_sequence(\"[\", \"]\", ({value}).iter().map(|_item| {item}))");
    if let Some(keyword) = keyword_item_text("_item", element, representation) {
        // Inspect.List shows a list as a keyword list when every item is a
        // pair whose key is an atom other than an alias.
        return format!(
            "match ({value}).iter().map(|_item| {keyword}).collect::<Option<Vec<String>>>() {{ Some(_items) => inspect_sequence(\"[\", \"]\", _items), None => {list} }}"
        );
    }
    if element != Type::Integer {
        return list;
    }
    let ascii = if representation.bigint {
        "match _item { Integer::Small(value) => u8::try_from(*value).ok(), Integer::Big(_) => None }"
    } else {
        "u8::try_from(*_item).ok()"
    };
    format!("inspect_charlist(({value}).iter().map(|_item| {ascii})).unwrap_or_else(|| {list})")
}

/// `Option<String>`: a list item shown as `key: value`, when it is a pair
/// whose first element is an atom that does not start with `Elixir.`.
fn keyword_item_text(value: &str, ty: Type, representation: Representation<'_>) -> Option<String> {
    match representation.shapes.get(ty)? {
        Shape::Tuple(fields) if fields.len() == 2 => {
            let key = match (fields[0], representation.shapes.get(fields[0])) {
                (Type::Atom(_), _) => format!("Some(*(&({value}).0))"),
                (Type::Shape(id), Some(Shape::Union(members)))
                    if members.iter().any(|member| member.is_atom()) =>
                {
                    let index = members.iter().position(|&member| member.is_atom())?;
                    format!(
                        "match &({value}).0 {{ Shape{id}::V{index}(_key) => Some(*_key), _ => None }}"
                    )
                }
                _ => return None,
            };
            let item = value_text(&format!("&({value}).1"), fields[1], representation);
            Some(format!(
                "({key}).and_then(keyword_label).map(|_key| format!(\"{{}}: {{}}\", atom_key(_key), {item}))"
            ))
        }
        Shape::Union(members) => {
            let Type::Shape(id) = ty else { return None };
            let arms: Vec<_> = members
                .iter()
                .enumerate()
                .map(|(index, &member)| {
                    let text = keyword_item_text("_member", member, representation)
                        .unwrap_or_else(|| "None".into());
                    format!("Shape{id}::V{index}(_member) => {text}, ")
                })
                .collect();
            arms.iter()
                .any(|arm| !arm.ends_with("=> None, "))
                .then(|| format!("match {value} {{ {} }}", arms.concat()))
        }
        _ => None,
    }
}

pub(super) fn emit_recursive_map_text(rust: &mut String, representation: Representation<'_>) {
    fn references(source: &str) -> impl Iterator<Item = usize> {
        super::rust_identifiers(source)
            .filter_map(|name| name.strip_prefix("inspect_recursive_map_")?.parse().ok())
    }

    let mut pending: Vec<_> = references(rust).collect();
    let mut emitted = std::collections::BTreeSet::new();
    while let Some(id) = pending.pop() {
        let Some(map) = representation.shapes.recursive_map_body(Type::Shape(id)) else {
            continue;
        };
        if !emitted.insert(id) {
            continue;
        }
        let Some(Shape::Map(fields, _)) = representation.shapes.get(map) else {
            unreachable!("a resolved map variable references a map");
        };
        let document = fields.map_or_else(
            || "\"%{}\".to_owned()".into(),
            |(key, value)| map_text("map", key, value, representation),
        );
        pending.extend(references(&document));
        writeln!(
            rust,
            "fn inspect_recursive_map_{id}(map: &Shape{id}) -> String {{ {document} }}"
        )
        .unwrap();
    }
}

fn map_text(value: &str, key: Type, item: Type, representation: Representation<'_>) -> String {
    let order = map_key_order(key, key, representation);
    let label = match (key, representation.shapes.get(key)) {
        (Type::Atom(_), _) => "keyword_label(*_key)".into(),
        (Type::Shape(id), Some(Shape::Union(members))) => members
            .iter().position(|ty| ty.is_atom())
            .map_or_else(|| "None".into(), |member| {
                format!("match _key {{ Shape{id}::V{member}(atom) => keyword_label(*atom), _ => None }}")
            }),
        _ => "None".into(),
    };
    let key = value_text("_key", key, representation);
    let item = value_text("_item", item, representation);
    format!(
        "inspect_map(({value}).iter(), |_left, _right| {order}, |_key| {label}, |_key| {key}, |_item| {item})"
    )
}

pub(super) fn map_key_order(left: Type, right: Type, representation: Representation<'_>) -> String {
    let shapes = representation.shapes;
    if shapes.uses_encoded_keys(left) || shapes.uses_encoded_keys(right) {
        let left = super::map_keys::identity("_left", left, representation);
        let right = super::map_keys::identity("_right", right, representation);
        return format!("({left}).term_cmp(&({right}))");
    }
    for (side, ty) in [("_left", left), ("_right", right)] {
        if let (Type::Shape(id), Some(Shape::Union(members))) = (ty, representation.shapes.get(ty))
        {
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
        (Some(Shape::Tuple(_)), _) if right == Type::Binary => {
            return "std::cmp::Ordering::Less".into();
        }
        (_, Some(Shape::Tuple(_))) if left == Type::Binary => {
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
            let start = bit_position(*start);
            write!(rust, "let Some(_bit_end{id}) = ").unwrap();
            match width {
                BitWidth::Constant(width) => {
                    write!(
                        rust,
                        "checked_bit_end(({value}).bit_length(), {start}, {width})"
                    )
                    .unwrap();
                }
                BitWidth::Remaining(unit) => {
                    write!(
                        rust,
                        "bit_remainder_end(({value}).bit_length(), {start}, {unit})"
                    )
                    .unwrap();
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
                    write!(rust, ") }})().ok(); _size.and_then({size}).and_then(|size| size.checked_mul({unit})).and_then(|width| checked_bit_end(({value}).bit_length(), {start}, width)) }}").unwrap();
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
                    write!(rust, "let Some(_decoded{id}) = ({value}).bit_view().float({position}, {width}, {little})").unwrap();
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
                    write!(
                        rust,
                        "let Some((_decoded{id}, _bit_end{id})) = ({value}).bit_view().{decode}"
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
            let union = match (value.ty, representation.shapes.get(value.ty)) {
                (Type::Shape(shape), Some(Shape::Union(_))) => Some(shape),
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
                    if let Some(leaf) = recursive {
                        let leaf = coerce("_leaf.clone()", leaf, target, shapes);
                        let branch = coerce("_branch.clone()", member.layout, target, shapes);
                        write!(
                            rust,
                            "match _items[{index}] {{ RecursiveItem::Leaf(_leaf) => {leaf}, RecursiveItem::Branch(_branch) => {branch}, }}, "
                        )
                        .unwrap();
                        continue;
                    }
                    let field = if list {
                        format!("(*_items[{index}]).clone()")
                    } else {
                        format!("_list{}.0.clone()", ".1".repeat(index))
                    };
                    write!(
                        rust,
                        "{}, ",
                        coerce(&field, head, target, representation.shapes)
                    )
                    .unwrap();
                }
                let result = if let Some(terminal) = improper {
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
                        format!("_list{}.clone()", ".1".repeat(count))
                    };
                    coerce(&tail, member.tail, output[count], shapes)
                };
                write!(rust, "{result}, )), ").unwrap();
            }
            if union.is_some() {
                rust.push_str("_ => None, ");
            }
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
            let Type::Shape(shape) = value.ty else {
                unreachable!("list projection requires a union");
            };
            let value = match_subject(value, line, mappings, representation);
            write!(
                rust,
                "let Some((_list_fields{id}, _list_tail{id})) = {{ match &({value}) {{ "
            )
            .unwrap();
            for (member, list_type, source) in members {
                let rest = coerce("_rest", *list_type, *tail, representation.shapes);
                let fields = match element {
                    Some(target) => {
                        let source = source.expect("nonempty prefix has elements");
                        let owned = if needs_clone(source, representation) {
                            "_items[index].clone()"
                        } else {
                            "*_items[index]"
                        };
                        let item = coerce(owned, source, *target, representation.shapes);
                        let target = type_name(*target, representation);
                        format!("std::array::from_fn::<{target}, {len}, _>(|index| {item})")
                    }
                    None => "[] as [(); 0]".to_owned(),
                };
                write!(rust, "Shape{shape}::V{member}(list) => list.match_prefix::<{len}>({exact}).map(|(_items, _rest)| ({fields}, {rest})), ").unwrap();
            }
            rust.push_str("_ => None, } }");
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
                type_name(key.ty, representation)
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
                type_name(key.ty, representation)
            )
            .unwrap();
            expression(key, indices, rust, line, mappings, representation);
            if let (Type::Shape(shape), Some(Shape::Union(_))) =
                (value.ty, representation.shapes.get(value.ty))
            {
                write!(rust, "; match &({subject}) {{ ").unwrap();
                for (member, access) in members {
                    let found = field_lookup(access, "member", key.ty, *output, representation);
                    write!(rust, "Shape{shape}::V{member}(member) => {found}, ").unwrap();
                }
                rust.push_str("_ => None, } }");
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
            let Type::Shape(shape) = value.ty else {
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
            let Type::Shape(shape) = value.ty else {
                unreachable!("variant match requires a union");
            };
            let value = match_subject(value, line, mappings, representation);
            write!(rust, "let Some(_variants{id}) = {{ match &({value}) {{ ").unwrap();
            for (member, ty) in members {
                let owned = if needs_clone(*ty, representation) {
                    "value.clone()"
                } else {
                    "*value"
                };
                let narrowed = coerce(owned, *ty, *output, representation.shapes);
                write!(rust, "Shape{shape}::V{member}(value) => Some({narrowed}), ").unwrap();
            }
            rust.push_str("_ => None, } }");
        }
        MatchCheck::TupleFields {
            value,
            members,
            output,
            id,
        } => {
            let Type::Shape(shape) = value.ty else {
                unreachable!("tuple projection requires a union");
            };
            let value = match_subject(value, line, mappings, representation);
            write!(rust, "let Some(_tuple{id}) = {{ match &({value}) {{ ").unwrap();
            for (member, fields) in members {
                write!(rust, "Shape{shape}::V{member}(member) => Some((").unwrap();
                for (index, (&source, &target)) in fields.iter().zip(output).enumerate() {
                    let owned = if needs_clone(source, representation) {
                        ".clone()"
                    } else {
                        ""
                    };
                    let field = coerce(
                        &format!("member.{index}{owned}"),
                        source,
                        target,
                        representation.shapes,
                    );
                    write!(rust, "{field}, ").unwrap();
                }
                rust.push_str(")), ");
            }
            rust.push_str("_ => None, } }");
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
