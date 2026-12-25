//! Which function bodies never return.

use crate::analysis::{ExprKind, FunctionId, TypedExpr};
use crate::wire::SpecType;

/// Whether no value has the type. A union has the values of its members, so
/// one of only such types has none either.
pub(super) fn is_never(ty: &SpecType) -> bool {
    match ty {
        SpecType::NoReturn => true,
        SpecType::Union { members } => members.iter().all(is_never),
        _ => false,
    }
}

/// Whether every path through a body raises, waits forever, or ends in a call
/// for which `declared` holds. The contract of the called function is checked
/// on its own, so functions can rely on each other, and a loop on itself.
pub(super) fn never_returns(body: &TypedExpr, declared: &impl Fn(&FunctionId) -> bool) -> bool {
    body.ends_without_value(&|last| match &last.kind {
        ExprKind::Call(target, arguments) => {
            declared(target) || is_sleep(target) && arguments.first().is_some_and(is_infinity)
        }
        // So does a receive as long as no message is known. The check runs
        // again when one is.
        ExprKind::ActorWait { timeout, .. } | ExprKind::NativeWait { timeout, .. } => {
            is_infinity(timeout)
        }
        ExprKind::ActorReceive { after: None, .. } => true,
        _ => false,
    })
}

fn is_sleep(function: &FunctionId) -> bool {
    let name = function.name.split("$native").next();
    name == Some("sleep") && matches!(function.module.as_str(), "Process" | "timer")
}

fn is_infinity(timeout: &TypedExpr) -> bool {
    matches!(&timeout.kind, ExprKind::Atom(name) if name == "infinity")
}
