//! Refuses an exit reason or a stack that a program would read wrong.
//!
//! In Elixir, both hold the arguments of a call that no clause takes. A regex
//! cannot leave its process here, so such a reason has no layout, and whoever
//! watches the process would get another one. For the same cause, the stack
//! has the number of the arguments in their place.
use super::{
    ExprKind, FunctionClauseMfa, FunctionId, MatchFailure, Program, RescueHandler, TypedExpr,
};
use crate::diagnostic::Diagnostic;
use std::collections::{BTreeMap, BTreeSet};

/// Watches the device of a request, as any output can do, and does not read
/// the reason for its end.
const IGNORES_REASONS: &str = "ExNative.Native.IoRequest";

/// O(expressions), as each function is entered once.
pub(super) fn check(program: &Program) -> Result<(), Diagnostic> {
    // A program that starts no process and sends nothing has one thread.
    let processes = program
        .reachability
        .capabilities
        .contains_key("actor-context");
    if !processes || !holds_unsent_reason(program) {
        return Ok(());
    }
    let mut stacks = Vec::new();
    let mut bodies = Vec::new();
    // Any of these can name a process that was started without a watcher. A
    // link also ends another process with the reason, whose own watchers and
    // report then get it.
    let mut watches_any = false;
    for (id, function) in &program.functions {
        function
            .body
            .walk(&mut |expression| match &expression.kind {
                ExprKind::ActorSpawn { body, signal, .. } => {
                    bodies.push((body.as_ref(), signal.is_some()));
                }
                ExprKind::TryHandle {
                    body,
                    rescues,
                    caught,
                    ..
                } => {
                    let reads = match rescue_of_unmatched(rescues) {
                        Some(rescue) => reads_error(&rescue.body),
                        None => caught.iter().any(|(_, handler)| reads_error(handler)),
                    };
                    if reads {
                        stacks.push(body.as_ref());
                    }
                }
                // The library reads the reasons of servers.
                ExprKind::GenServerStart(plan) => {
                    watches_any = true;
                    bodies.extend(plan.process_bodies().map(|body| (body, true)));
                }
                ExprKind::SupervisorStart(plan) => {
                    watches_any = true;
                    bodies.extend(plan.initialize.iter().map(|init| (&init.call, true)));
                }
                ExprKind::ActorMonitor { .. }
                | ExprKind::ActorLink { .. }
                | ExprKind::ActorTrapExit(_) => watches_any |= id.module != IGNORES_REASONS,
                _ => {}
            });
    }
    let watched = bodies.into_iter();
    let watched = watched.filter_map(|(body, watched)| (watched || watches_any).then_some(body));
    let mut search = Search {
        functions: &program.functions,
        entered: BTreeSet::new(),
        found: None,
    };
    for body in watched {
        search.walk(body);
    }
    if let Some((site, mfa)) = search.found {
        return Err(refusal(
            site,
            mfa,
            "the exit reason",
            "cannot leave its process, which this program watches",
        ));
    }
    for body in stacks {
        search.walk(body);
    }
    if let Some((site, mfa)) = search.found {
        return Err(refusal(
            site,
            mfa,
            "the stack",
            "cannot leave its process, so that a handler would not find them",
        ));
    }
    Ok(())
}

fn refusal(site: &TypedExpr, mfa: &FunctionClauseMfa, holder: &str, cause: &str) -> Diagnostic {
    let call = &mfa.formatted;
    Diagnostic::error(
        "EXN-ACTOR-UNSUPPORTED",
        format!(
            "{holder} of an unmatched call to {call} holds its arguments, and one of them {cause}"
        ),
    )
    .at(&site.span)
}

/// Whether a handler reads the stack, or raises the error again with it.
fn reads_error(handler: &TypedExpr) -> bool {
    let mut reads = false;
    handler.walk(&mut |expression| reads |= expression.kind.reads_caught_error());
    reads
}

/// The first rescue that gets the error of a call that no clause takes.
fn rescue_of_unmatched(rescues: &[RescueHandler]) -> Option<&RescueHandler> {
    rescues.iter().find(|rescue| {
        !rescue.raw_only
            && rescue
                .classes
                .as_ref()
                .is_none_or(|classes| classes.iter().any(|class| class == "FunctionClauseError"))
    })
}

fn holds_unsent_reason(program: &Program) -> bool {
    let mut holds = false;
    for function in program.functions.values() {
        function
            .body
            .walk(&mut |expression| holds |= unsent_reason(expression).is_some());
    }
    holds
}

/// The call that no clause takes, if its arguments have no layout for a reason.
fn unsent_reason(expression: &TypedExpr) -> Option<&FunctionClauseMfa> {
    match &expression.kind {
        ExprKind::Case {
            failure: MatchFailure::Function(_, None, Some(mfa)),
            exhaustive: false,
            ..
        } => Some(mfa),
        _ => None,
    }
}

struct Search<'a> {
    functions: &'a BTreeMap<FunctionId, super::LoweredFunction>,
    entered: BTreeSet<&'a FunctionId>,
    found: Option<(&'a TypedExpr, &'a FunctionClauseMfa)>,
}

impl<'a> Search<'a> {
    /// Finds such a call whose error ends the process that evaluates this.
    fn walk(&mut self, expression: &'a TypedExpr) {
        if self.found.is_some() {
            return;
        }
        if let Some(mfa) = unsent_reason(expression) {
            self.found = Some((expression, mfa));
            return;
        }
        let elsewhere = match &expression.kind {
            ExprKind::Call(target, _) | ExprKind::TailCall { target, .. } => {
                if self.entered.insert(target)
                    && let Some(function) = self.functions.get(target)
                {
                    self.walk(&function.body);
                }
                None
            }
            // Another process, which is one of the bodies itself.
            ExprKind::ActorSpawn { body, .. } => Some(body.as_ref()),
            // The first rescue that fits ends the error.
            ExprKind::TryHandle { body, rescues, .. } if rescue_of_unmatched(rescues).is_some() => {
                Some(body.as_ref())
            }
            _ => None,
        };
        for child in expression.children() {
            if !elsewhere.is_some_and(|skipped| std::ptr::eq(skipped, child)) {
                self.walk(child);
            }
        }
    }
}
