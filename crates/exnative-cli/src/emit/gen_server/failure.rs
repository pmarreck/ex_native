//! Reconstruct the invocation recorded in a failed synchronous call.
//! All argument expressions have already run, including any side effects.
use super::{Representation, Shape, Type};
use crate::analysis::{FailureContext, ServerRequest};
use std::fmt::Write;

pub(super) fn emit(
    request: &ServerRequest,
    result: Type,
    rust: &mut String,
    representation: Representation<'_>,
) {
    let call = request.call.as_ref().expect("synchronous request");
    let shapes = representation.shapes;
    let frame = |ty,
                 module: &str,
                 operation: &str,
                 destination: &str,
                 receiver: Type,
                 timeout: bool| {
        let Some(Shape::Tuple(fields)) = shapes.get(ty) else {
            unreachable!()
        };
        let Some(Shape::Tuple(mfa)) = shapes.get(fields[1]) else {
            unreachable!()
        };
        let element = shapes
            .list_element(mfa[2])
            .flatten()
            .expect("call failure arguments");
        let mut args = vec![shapes.convert(destination, receiver, element)];
        if request.kind.system_command().is_none() {
            args.push(shapes.convert("_payload", request.payload.ty, element));
        }
        if timeout {
            args.push(shapes.convert("_timeout", call.timeout.ty, element));
        }
        let args = args.join(", ");
        let operation = if request.kind == crate::analysis::RequestKind::ReplaceState {
            r#"crate::ExnShared::new(("replace_state", _payload))"#.to_owned()
        } else {
            format!("{operation:?}")
        };
        let value = format!(
            "crate::ExnShared::new((_reason, crate::ExnShared::new(({module:?}, {operation}, List::from_array([{args}])))))"
        );
        (fields[0], shapes.convert(&value, ty, result))
    };
    let (reason, exit) = match call.context {
        FailureContext::Wrapped {
            module,
            operation,
            timeout,
        } => frame(
            result,
            module,
            operation,
            "_destination",
            request.destination.ty,
            timeout,
        ),
        FailureContext::ErlangStop {
            pid,
            reason,
            self_call,
        } => {
            let (_, self_exit) = frame(self_call, "sys", "terminate", "_actor.pid()", pid, true);
            let bare = shapes.convert("_reason", reason, result);
            (
                reason,
                format!("if _calling_self {{ {self_exit} }} else {{ {bare} }}"),
            )
        }
    };
    let reported =
        crate::emit::supervisor::startup_error_reason("reason.0", reason, representation);
    let atom = |label: &str| shapes.convert(label, Type::ATOM, reason);
    let timed_out = atom("\"timeout\"");
    let missing = atom("\"noproc\"");
    let self_call = atom("\"calling_self\"");
    write!(rust, "let _calling_self = matches!(&_failed, gen_server::Call::CallingSelf); let _reason = match _failed {{ gen_server::Call::Exit(reason) => {reported}, gen_server::Call::InvalidTimeout => Err(RuntimeError::InvalidTimeout)?, gen_server::Call::Timeout => {timed_out}, gen_server::Call::Missing => {missing}, gen_server::Call::CallingSelf => {self_call}, gen_server::Call::Reply(_) => unreachable!() }}; let _server_failure = {exit}; ").unwrap();
}
