use crate::analysis::{ExprKind, FunctionId, Program, TypedExpr, actor_division_name};
use std::collections::BTreeMap;
use std::ptr;

type Site<'a> = (&'a str, &'a str, u32, u32);
pub(super) type Frames<'a> = BTreeMap<Site<'a>, &'a FunctionId>;

pub(super) fn site(expression: &TypedExpr) -> Site<'_> {
    let span = &expression.span;
    (&expression.id, &span.file, span.line, span.column)
}

pub(super) fn collect(program: &Program) -> Frames<'_> {
    let mut frames = BTreeMap::new();
    let native_clauses = native_clause_frames(program);
    if program.actor_failures.is_some() || native_clauses {
        for function in program.functions.values() {
            collect_calls(
                &function.body,
                &function.origin,
                true,
                native_clauses,
                &mut frames,
            );
        }
    }
    frames
}

fn native_clause_frames(program: &Program) -> bool {
    program.target == crate::analysis::Target::Native
        && program.functions.values().any(|function| {
            let mut has_failure = false;
            function.body.walk(&mut |expression| {
                has_failure |= named_clause_failure(expression);
            });
            has_failure
        })
}

fn named_clause_failure(expression: &TypedExpr) -> bool {
    matches!(
        expression.kind,
        ExprKind::Case {
            exhaustive: false,
            failure: crate::analysis::MatchFailure::Function(_, _, Some(_)),
            ..
        }
    )
}

fn collect_calls<'a>(
    expression: &'a TypedExpr,
    origin: &'a FunctionId,
    tail: bool,
    native_clauses: bool,
    frames: &mut Frames<'a>,
) {
    let failure = if native_clauses {
        named_clause_failure(expression)
    } else {
        actor_failure(expression)
    };
    if failure || (!tail && matches!(expression.kind, ExprKind::Call(..))) {
        frames.insert(site(expression), origin);
    }
    for child in expression.children() {
        let child_is_tail = match &expression.kind {
            // Invocation starts a fresh actor stack.
            ExprKind::ActorSpawn { body, .. } => ptr::eq(child, body.as_ref()),
            kind => tail && is_tail_child(kind, child),
        };
        collect_calls(child, origin, child_is_tail, native_clauses, frames);
    }
}

fn actor_failure(expression: &TypedExpr) -> bool {
    actor_division_name(&expression.kind).is_some()
        || matches!(
            &expression.kind,
            ExprKind::Cond(_)
                | ExprKind::BadFunction(_)
                | ExprKind::BadArity { .. }
                | ExprKind::BadMap { .. }
                | ExprKind::MapField { .. }
        )
        || matches!(
            &expression.kind,
            ExprKind::MapHasKey {
                actor_arguments: Some(_),
                ..
            } | ExprKind::ListLength {
                actor_arguments: Some(_),
                ..
            }
        )
        || matches!(
            &expression.kind,
            ExprKind::MapPut {
                require_present: true,
                ..
            }
        )
        || matches!(&expression.kind, ExprKind::Case { exhaustive: false, failure, .. }
            if matches!(failure, crate::analysis::MatchFailure::Function(_, Some(_), _))
                || (failure.actor_exception().is_some() && !matches!(failure, crate::analysis::MatchFailure::WithElse(_))))
}

fn is_tail_child(kind: &ExprKind, child: &TypedExpr) -> bool {
    match kind {
        ExprKind::Block(items) => items.last().is_some_and(|last| ptr::eq(last, child)),
        ExprKind::Case { clauses, .. } => clauses.iter().any(|clause| ptr::eq(&clause.body, child)),
        ExprKind::Cond(clauses) => clauses.iter().any(|(_, body)| ptr::eq(body, child)),
        ExprKind::ShortBoolean(_, _, right) | ExprKind::ActorWait { after: right, .. } => {
            ptr::eq(right.as_ref(), child)
        }
        ExprKind::ActorReceive { matcher, after } => {
            ptr::eq(matcher.as_ref(), child)
                || after
                    .as_ref()
                    .is_some_and(|(_, body)| ptr::eq(body.as_ref(), child))
        }
        ExprKind::TryHandle {
            success,
            rescues,
            caught,
            ..
        } => {
            success
                .as_ref()
                .is_some_and(|body| ptr::eq(body.as_ref(), child))
                || rescues.iter().any(|rescue| ptr::eq(&rescue.body, child))
                || caught.iter().any(|(_, body)| ptr::eq(body.as_ref(), child))
        }
        _ => false,
    }
}
