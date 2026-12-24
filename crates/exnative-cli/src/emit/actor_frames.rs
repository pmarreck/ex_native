use crate::analysis::{
    ExprKind, FunctionId, MatchFailure, Program, Projection, TypedExpr, actor_division_name,
};
use crate::wire::DirectFloatFrame;
use std::collections::{BTreeMap, BTreeSet};
use std::ptr;

type Site<'a> = (&'a str, &'a str, u32, u32);
pub(super) type Frames<'a> = BTreeMap<Site<'a>, &'a FunctionId>;
pub(super) type FloatMultiplySites<'a> = BTreeSet<Site<'a>>;
pub(super) type ArithmeticBlameSites<'a> = BTreeSet<Site<'a>>;

pub(super) fn site(expression: &TypedExpr) -> Site<'_> {
    let span = &expression.span;
    (&expression.id, &span.file, span.line, span.column)
}

pub(super) fn collect(
    program: &Program,
) -> (
    Frames<'_>,
    bool,
    FloatMultiplySites<'_>,
    ArithmeticBlameSites<'_>,
) {
    let mut frames = BTreeMap::new();
    let mut float_multiply = BTreeSet::new();
    let native = program.target == crate::analysis::Target::Native;
    let (native_frames, native_arithmetic) = if native {
        native_failures(program)
    } else {
        (false, false)
    };
    if native {
        for function in program.functions.values() {
            match function.direct_float_frame {
                Some(DirectFloatFrame::Bare) => {}
                Some(DirectFloatFrame::Multiply) if program.links_float_text() => {
                    float_multiply.insert(site(&function.body));
                }
                _ => continue,
            }
            frames.insert(site(&function.body), &function.origin);
        }
    }
    let native_float_frames = !frames.is_empty();
    // Without monitored exits an actor still reports an uncaught named
    // clause error at the root. Collect only those sites, so the emitter
    // can retain their arguments without enabling general caller tracing.
    if !native && program.actor_failures.is_none() {
        for function in program.functions.values() {
            function.body.walk(&mut |expr| {
                if matches!(
                    expr.kind,
                    ExprKind::Case {
                        exhaustive: false,
                        failure: MatchFailure::Function(_, _, Some(_)),
                        ..
                    }
                ) {
                    frames.insert(site(expr), &function.origin);
                }
            });
        }
    }
    if program.actor_failures.is_some() || native_frames || native_float_frames {
        // A native program has these failures when a handler reads a stack.
        let selected = |expr: &TypedExpr, _: bool| {
            (native && native_failure(expr))
                || (program.actor_failures.is_some() && actor_failure(expr))
        };
        for function in program.functions.values() {
            let callers = !native_float_frames || function.origin_verified;
            collect_calls(
                &function.body,
                &function.origin,
                true,
                &selected,
                callers,
                &mut frames,
            );
        }
    }
    // A native report blames arithmetic on an operand that was not a number
    // where the failure has a source frame (emit/arithmetic_blame.rs).
    let mut blame = BTreeSet::new();
    if native {
        for function in program.functions.values() {
            function.body.walk(&mut |expression| {
                if let ExprKind::Case {
                    exhaustive: false,
                    failure: MatchFailure::Arithmetic(failure),
                    ..
                } = &expression.kind
                    && failure.blame.is_some()
                    && frames.contains_key(&site(expression))
                {
                    blame.insert(site(expression));
                }
            });
        }
    }
    (frames, native_arithmetic, float_multiply, blame)
}

fn native_failures(program: &Program) -> (bool, bool) {
    let mut has_failure = false;
    let mut has_arithmetic = false;
    for function in program.functions.values() {
        function.body.walk(&mut |expression| {
            has_arithmetic |= actor_division_name(&expression.kind).is_some();
            has_failure |= native_match_failure(expression);
        });
    }
    (has_failure || has_arithmetic, has_arithmetic)
}

fn native_failure(expression: &TypedExpr) -> bool {
    actor_division_name(&expression.kind).is_some() || native_match_failure(expression)
}

fn native_match_failure(expression: &TypedExpr) -> bool {
    matches!(
        expression.kind,
        ExprKind::Case {
            exhaustive: false,
            failure: MatchFailure::Function(_, _, Some(_))
                | MatchFailure::SourceCase
                | MatchFailure::Assignment(Some(_))
                | MatchFailure::TryElse
                | MatchFailure::WithElse(Some(_))
                | MatchFailure::Arithmetic(_),
            ..
        }
    )
}

fn collect_calls<'a>(
    expression: &'a TypedExpr,
    origin: &'a FunctionId,
    tail: bool,
    select: &dyn Fn(&TypedExpr, bool) -> bool,
    callers: bool,
    frames: &mut Frames<'a>,
) {
    if select(expression, tail)
        || (callers && !tail && matches!(expression.kind, ExprKind::Call(..)))
    {
        frames.insert(site(expression), origin);
    }
    for child in expression.children() {
        let child_is_tail = match &expression.kind {
            // Invocation starts a fresh actor stack.
            ExprKind::ActorSpawn { body, .. } | ExprKind::ActorHibernate { body, .. } => {
                ptr::eq(child, body.as_ref())
            }
            // Server callbacks execute on the child stack. The start
            // arguments and options are still evaluated by the parent.
            ExprKind::GenServerStart(plan) => {
                ptr::eq(child, &plan.init)
                    || plan
                        .report_policy
                        .as_ref()
                        .is_some_and(|call| ptr::eq(child, call))
                    || plan
                        .terminate
                        .as_ref()
                        .is_some_and(|call| ptr::eq(child, call))
                    || plan.callbacks.iter().any(|c| ptr::eq(child, &c.invocation))
                    || plan.actions.as_ref().is_some_and(|actions| {
                        actions
                            .received
                            .iter()
                            .chain(&actions.continued)
                            .any(|event| ptr::eq(child, &event.invocation))
                    })
            }
            kind => tail && is_tail_child(kind, child),
        };
        collect_calls(child, origin, child_is_tail, select, callers, frames);
    }
}

fn actor_failure(expression: &TypedExpr) -> bool {
    actor_division_name(&expression.kind).is_some()
        || expression.actor_timeout_failure_span().is_some()
        || matches!(
            &expression.kind,
            ExprKind::Cond(_)
                | ExprKind::BadFunction(_)
                | ExprKind::ActorIdentityText(_, _)
                | ExprKind::BadArity { .. }
                | ExprKind::BadMap { .. }
                | ExprKind::MapField { .. }
                | ExprKind::MapGetRequired { .. }
                | ExprKind::MapReplace(_)
        )
        || matches!(
            &expression.kind,
            ExprKind::MapHasKey {
                actor_arguments: Some(_),
                ..
            } | ExprKind::MapSize {
                actor_arguments: Some(_),
                ..
            } | ExprKind::ListLength {
                actor_arguments: Some(_),
                ..
            } | ExprKind::TupleSize {
                actor_arguments: Some(_),
                ..
            } | ExprKind::Project {
                projection: Projection::ActorTupleElement { .. },
                ..
            } | ExprKind::DynamicTupleElement {
                actor_arguments: Some(_),
                ..
            } | ExprKind::BitSize {
                actor_arguments: Some(_),
                ..
            } | ExprKind::BinaryPart {
                actor_arguments: Some(_),
                ..
            } | ExprKind::AtomToBinary {
                actor_arguments: Some(_),
                ..
            }
        )
        || expression.kind.builtin_call().is_some()
        || matches!(&expression.kind, ExprKind::DecodePacket(call) if call.actor_arguments.is_some())
        || matches!(
            &expression.kind,
            ExprKind::MapPut {
                require_present: true,
                ..
            }
        )
        || matches!(&expression.kind, ExprKind::Case { exhaustive: false, failure, .. }
            if matches!(failure, crate::analysis::MatchFailure::Function(_, Some(_), _) | crate::analysis::MatchFailure::Arithmetic(_))
                || (failure.actor_exception().is_some() && !matches!(failure, crate::analysis::MatchFailure::WithElse(_))))
}

fn is_tail_child(kind: &ExprKind, child: &TypedExpr) -> bool {
    match kind {
        ExprKind::Block(items) => {
            TypedExpr::block_tail(items).is_some_and(|tail| ptr::eq(&items[tail], child))
        }
        ExprKind::Case { clauses, .. } => clauses.iter().any(|clause| ptr::eq(&clause.body, child)),
        ExprKind::Cond(clauses) => clauses.iter().any(|(_, body)| ptr::eq(body, child)),
        ExprKind::ShortBoolean(_, _, right) | ExprKind::ActorWait { after: right, .. } => {
            ptr::eq(right.as_ref(), child)
        }
        ExprKind::ActorReceive { matcher, after, .. } => {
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

// A parked client has no error to unwind. Keep the live call sites
// with the same tail and actor boundaries as source error stacks.
pub(super) fn response_wait(function: &crate::analysis::LoweredFunction) -> Option<&'static str> {
    let origin = &function.origin;
    if !function.native_helper || origin.module != "gen_server" {
        return None;
    }
    match (origin.name.as_str(), origin.arity) {
        ("wait_response", 2) => Some("Wait2"),
        ("wait_response", 3) => Some("Wait3"),
        ("receive_response", 2) => Some("Receive2"),
        ("receive_response", 3) => Some("Receive3"),
        _ => None,
    }
}

pub(super) fn clients(program: &Program) -> Frames<'_> {
    use crate::analysis::RequestKind;
    let mut frames = Frames::new();
    if !program.reachability.capabilities.contains_key("gen-server") {
        return frames;
    }

    // Propagate backwards once, including tail transfers. Only the
    // non-tail edges on paths to a response wait need live frames.
    let synchronous = |expr: &TypedExpr| {
        matches!(&expr.kind, ExprKind::GenServerRequest(request)
            if request.kind == RequestKind::Call && request.multi.is_none())
    };
    let mut parents = BTreeMap::<&FunctionId, Vec<&FunctionId>>::new();
    let mut clients = BTreeSet::new();
    let mut work = Vec::new();
    for (id, function) in &program.functions {
        if response_wait(function).is_some() && clients.insert(id) {
            work.push(id);
        }
        function.body.walk(&mut |expr| match &expr.kind {
            ExprKind::Call(next, _) | ExprKind::TailCall { target: next, .. } => {
                parents.entry(next).or_default().push(id);
            }
            _ if synchronous(expr) && clients.insert(id) => work.push(id),
            _ => {}
        });
    }
    while let Some(id) = work.pop() {
        for parent in parents.remove(id).unwrap_or_default() {
            if clients.insert(parent) {
                work.push(parent);
            }
        }
    }
    for id in &clients {
        let function = &program.functions[*id];
        collect_calls(
            &function.body,
            &function.origin,
            true,
            &|expr, tail| {
                !tail
                    && (synchronous(expr)
                        || matches!(&expr.kind, ExprKind::Call(target, _) if clients.contains(target)))
            },
            false,
            &mut frames,
        );
    }
    frames
}
