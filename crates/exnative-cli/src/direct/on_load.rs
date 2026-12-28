//! Enforce the embedded release contract with a local `:ok = callback()`.
//! A local call works for a private callback without exporting it. A failed
//! match or exception propagates to startup before runtime.exs or main.
use super::{Failure, function};
use crate::wire::{Expr, Function, Implementation, LOAD_CHECK, Node, Pattern, PatternNode};

pub(super) fn check(module: &str, name: &str, functions: &[Function]) -> Result<Function, Failure> {
    if functions
        .iter()
        .any(|f| f.name == LOAD_CHECK && f.arity == 0)
    {
        return Err(format!("{module}.{LOAD_CHECK}/0 conflicts with @on_load").into());
    }
    let hook = functions
        .iter()
        .find(|f| f.name == name && f.arity == 0)
        .ok_or_else(|| format!("missing @on_load function {module}.{name}/0"))?;
    let span = &hook.span;
    let expr = |part: &str, node| Expr {
        id: format!("{module}.on_load.{part}"),
        span: span.clone(),
        node,
    };
    let ok = expr(
        "ok",
        Node::Atom {
            value: "ok".into(),
            inspected: None,
            ansi: None,
        },
    );
    let call = expr(
        "call",
        Node::Call {
            module: None,
            name: name.into(),
            args: vec![],
        },
    );
    let body = expr(
        "check",
        Node::Assignment {
            pattern: Box::new(Pattern {
                span: span.clone(),
                node: PatternNode::Literal { value: ok },
            }),
            value: Box::new(call),
        },
    );
    let mut check = function(
        module,
        LOAD_CHECK,
        0,
        span.clone(),
        Implementation::Direct {
            params: vec![],
            body,
        },
    );
    check.native_frame_file.clone_from(&hook.native_frame_file);
    // A failed result check belongs to the annotated function. Do not
    // report the generated private name as a frame in the user's code.
    check.stack_origin = Some(crate::wire::StackOrigin {
        name: name.into(),
        arity: 0,
    });
    Ok(check)
}
