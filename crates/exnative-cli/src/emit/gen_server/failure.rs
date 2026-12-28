//! Reconstruct the invocation recorded in a failed synchronous call.
//! All argument expressions have already run, including any side effects.
use super::{Representation, Shape, Type};
use crate::analysis::{FailureContext, ServerRequest};
use crate::emit::owned;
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
        if request.kind == crate::analysis::RequestKind::ChangeCode {
            let Some(Shape::Tuple(fields)) = shapes.get(request.payload.ty) else {
                unreachable!()
            };
            for (i, &ty) in fields.iter().enumerate().skip(1) {
                args.push(shapes.convert(
                    &owned(&format!("_payload.{i}"), ty, representation),
                    ty,
                    element,
                ));
            }
        }
        if request.kind.includes_payload() {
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
                format!(
                    "if _calling_self {{ let _reason = \"calling_self\"; {self_exit} }} else {{ {bare} }}"
                ),
            )
        }
    };
    let reported =
        crate::emit::supervisor::startup_error_reason("reason.0", reason, representation);
    let atom = |label: &str| shapes.convert(label, Type::ATOM, reason);
    let timed_out = atom("\"timeout\"");
    let missing = atom("\"noproc\"");
    let missing = if let Some(address) = &request.qualified {
        let disconnected = address.disconnected.map_or_else(
            || "return Err(RuntimeError::BifArgument(\"\"))".into(),
            |pair| shapes.convert("crate::ExnShared::new((\"nodedown\", host))", pair, reason),
        );
        let host = crate::emit::unread::or_wildcard("host", &disconnected);
        format!("if let Some({host}) = _disconnected {{ {disconnected} }} else {{ {missing} }}")
    } else {
        missing
    };
    let missing = if let Some(frame) = request
        .qualified
        .as_ref()
        .and_then(|a| a.malformed.as_ref())
    {
        let stack = crate::emit::otp_frame::failure(
            "function_clause",
            ("gen", "do_for_proc", 2, 574),
            (frame.file, frame.location),
            representation,
        );
        let exit = shapes.convert(&stack, frame.failure, reason);
        format!("if _malformed {{ {exit} }} else {{ {missing} }}")
    } else {
        missing
    };
    let self_call = atom("\"calling_self\"");
    write!(rust, "let _calling_self = matches!(&_failed, gen_server::Call::CallingSelf); let _reason = match _failed {{ gen_server::Call::Exit(reason) => {reported}, gen_server::Call::InvalidTimeout => Err(RuntimeError::InvalidTimeout)?, gen_server::Call::Timeout => {timed_out}, gen_server::Call::Missing => {missing}, gen_server::Call::CallingSelf => {self_call}, gen_server::Call::Reply(_) | gen_server::Call::UnexpectedReply => unreachable!() }}; let _server_failure = {exit}; ").unwrap();
}
