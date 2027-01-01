use super::failure_site::{FailureSite, failure_site};
use crate::analysis::Capability;
use crate::analysis::{
    ExprKind, FunctionId, LoweredFunction, MatchFailure, Program, ReplacementOrigin, TypedExpr,
    actor_division_name,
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
    let (reported_frames, arithmetic) = reported_failures(program);
    // Only a native report blames the operands of arithmetic.
    let native_arithmetic = native && arithmetic;
    let reported_frames = reported_frames || native_arithmetic;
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
    // An actor program reports the errors of every process, and any call may
    // be the one that fails. A program has `actor_failures` when a handler
    // reads a stack.
    let all_failures = !native || program.actor_failures.is_some();
    if all_failures || reported_frames || native_float_frames {
        // The report of an uncaught error names its place and its callers.
        let selected = |expr: &TypedExpr, _: bool| {
            reported_failure(expr)
                || (native && actor_division_name(&expr.kind).is_some())
                || (all_failures && actor_failure(expr))
                || (all_failures && placed_failure(expr))
        };
        for function in program.functions.values() {
            let callers = !native_float_frames || function.origin_verified;
            Calls::new(program, function, &selected, callers).collect(&mut frames);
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

/// The calls that replace the frame of the function they are in.
pub(super) fn replaced_callers(program: &Program) -> Frames<'_> {
    let mut frames = BTreeMap::new();
    let selected = |expr: &TypedExpr, tail: bool| {
        let library = || matches!(failure_site(expr), FailureSite::Call);
        let builtin = || {
            expr.kind
                .builtin_call()
                .is_some_and(|call| call.replaces_caller())
        };
        tail && (library() || builtin())
    };
    for function in program.functions.values() {
        Calls::new(program, function, &selected, false).collect(&mut frames);
    }
    frames
}

fn reported_failures(program: &Program) -> (bool, bool) {
    let mut has_failure = false;
    let mut has_arithmetic = false;
    for function in program.functions.values() {
        function.body.walk(&mut |expression| {
            has_arithmetic |= actor_division_name(&expression.kind).is_some();
            has_failure |= reported_failure(expression);
        });
    }
    (has_failure, has_arithmetic)
}

fn reported_failure(expression: &TypedExpr) -> bool {
    if let ExprKind::MapReplace(replacement) = &expression.kind {
        return replacement.origin == ReplacementOrigin::Syntax
            && (replacement.missing.is_some() || replacement.bad_map.is_some());
    }
    matches!(
        expression.kind,
        ExprKind::MapPut {
            require_present: true,
            ..
        } | ExprKind::MapGetRequired {
            missing: Some(_),
            ..
        } | ExprKind::MapField {
            missing: Some(_),
            ..
        } | ExprKind::Case {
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

/// Live and unwinding traces agree on which calls keep their caller.
pub(super) fn collect_callers<'a>(
    program: &'a Program,
    function: &'a LoweredFunction,
    frames: &mut Frames<'a>,
) {
    Calls::new(program, function, &|_, _| false, true).collect(frames);
}

/// The calls and failures of a function that get its frame.
struct Calls<'a, 's> {
    program: &'a Program,
    function: &'a LoweredFunction,
    /// Whether an expression gets a frame, given whether it is in tail
    /// position.
    select: &'s dyn Fn(&TypedExpr, bool) -> bool,
    /// Whether each call that is in no tail position gets one.
    callers: bool,
}

impl<'a, 's> Calls<'a, 's> {
    fn new(
        program: &'a Program,
        function: &'a LoweredFunction,
        select: &'s dyn Fn(&TypedExpr, bool) -> bool,
        callers: bool,
    ) -> Self {
        Self {
            program,
            function,
            select,
            callers,
        }
    }

    fn collect(&self, frames: &mut Frames<'a>) {
        self.visit(&self.function.body, true, true, frames);
    }

    /// `replaceable` tells whether a call here can take the place of the
    /// function's frame: nothing around it, such as a `try`, needs the frame.
    fn visit(
        &self,
        expression: &'a TypedExpr,
        tail: bool,
        replaceable: bool,
        frames: &mut Frames<'a>,
    ) {
        if (self.select)(expression, tail)
            || (self.callers && !tail && matches!(expression.kind, ExprKind::Call(..)))
        {
            frames.insert(site(expression), &self.function.origin);
        }
        for child in expression.children() {
            let child_is_tail = child_starts_stack(&expression.kind, child).unwrap_or_else(|| {
                tail && is_tail_child(&expression.kind, child)
                    || replaceable && self.never_returns(&expression.kind, child)
            });
            let replaceable =
                child_is_tail || replaceable && keeps_no_frame(&expression.kind, child);
            self.visit(child, child_is_tail, replaceable, frames);
        }
    }

    /// Whether `child` is a call that the BEAM compiler knows never to
    /// return. It removes all code after the call, which is then in tail
    /// position wherever it stands.
    fn never_returns(&self, parent: &ExprKind, child: &TypedExpr) -> bool {
        let ExprKind::Block(items) = parent else {
            return false;
        };
        items
            .last()
            .is_some_and(|last| matches!(last.kind, ExprKind::Unreachable))
            && is_tail_child(parent, child)
            && matches!(&child.kind, ExprKind::Call(target, _)
            if self.program.functions.get(target).is_some_and(|target| {
                target.beam_proves_no_return
                    && target.origin.module == self.function.origin.module
            }))
    }
}

/// Whether nothing in `parent` needs the frame of the function while `child`
/// runs, and `child` runs in the function itself.
fn keeps_no_frame(parent: &ExprKind, child: &TypedExpr) -> bool {
    match parent {
        ExprKind::Block(_)
        | ExprKind::Case { .. }
        | ExprKind::Cond(_)
        | ExprKind::Discard(_)
        | ExprKind::ShortBoolean(..)
        | ExprKind::Call(..)
        | ExprKind::Tuple(_)
        | ExprKind::List { .. } => true,
        ExprKind::TryHandle { body, .. } | ExprKind::TryAfter { body, .. } => {
            !ptr::eq(child, body.as_ref())
        }
        _ => false,
    }
}

/// Whether `child` runs on a stack of its own, for the kinds that start one.
fn child_starts_stack(parent: &ExprKind, child: &TypedExpr) -> Option<bool> {
    Some(match parent {
        // Invocation starts a fresh actor stack.
        ExprKind::ActorSpawn { body, .. } | ExprKind::ActorHibernate { body, .. } => {
            ptr::eq(child, body.as_ref())
        }
        // A callback starts a new stack. Its synthesized invocation
        // must not add the site that installed it. Expressions that
        // compute its arguments still belong to the installing actor.
        ExprKind::SupervisorStart(plan) => {
            plan.initialize
                .as_ref()
                .is_some_and(|init| ptr::eq(child, &init.call))
                || plan.children.iter().any(|spec| ptr::eq(child, &spec.start))
        }
        ExprKind::ApplicationStart(plan) => plan
            .applications
            .iter()
            .filter_map(|app| app.callback.as_ref())
            .any(|callback| {
                ptr::eq(child, &callback.tree.start)
                    || callback.shutdown.iter().any(|state| {
                        state
                            .prepare
                            .iter()
                            .chain(&state.stop)
                            .any(|call| ptr::eq(child, call))
                    })
            }),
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
        _ => return None,
    })
}

fn placed_failure(expression: &TypedExpr) -> bool {
    matches!(
        failure_site(expression),
        FailureSite::Place | FailureSite::Call
    )
}

fn actor_failure(expression: &TypedExpr) -> bool {
    matches!(failure_site(expression), FailureSite::Frame)
}

fn is_tail_child(kind: &ExprKind, child: &TypedExpr) -> bool {
    match kind {
        ExprKind::Block(items) => {
            TypedExpr::block_tail(items).is_some_and(|tail| ptr::eq(&items[tail], child))
        }
        ExprKind::Case { clauses, .. } => clauses.iter().any(|clause| ptr::eq(&clause.body, child)),
        ExprKind::Cond(clauses) => clauses.iter().any(|(_, body)| ptr::eq(body, child)),
        // The source has the value itself there.
        ExprKind::Discard(value) => ptr::eq(value.as_ref(), child),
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
    if !program
        .reachability
        .capabilities
        .contains_key(&Capability::GEN_SERVER)
    {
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
        let selected = |expr: &TypedExpr, tail: bool| {
            !tail
                && (synchronous(expr)
                    || matches!(&expr.kind, ExprKind::Call(target, _) if clients.contains(target)))
        };
        Calls::new(program, function, &selected, false).collect(&mut frames);
    }
    frames
}
