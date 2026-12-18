//! Client-side request encoding, monitoring and reply selection.
use super::{
    FunctionId, Mapping, Representation, Shape, Type, expression, system, variant_pattern,
};
use crate::analysis::{RequestKind, ServerReply, ServerRequest};
use crate::emit::{actor_delay, comparison_expression, down_message};
use crate::shapes::Repr;
use std::collections::BTreeMap;
use std::fmt::Write;

pub(in crate::emit) fn reply<'a>(
    reply: &'a ServerReply,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let mailbox = representation.actor_message.expect("GenServer mailbox");
    let message = representation.shapes.convert(
        "crate::ExnShared::new((_from.1, _response))",
        reply.message,
        mailbox,
    );
    rust.push_str("{ let _from = ");
    expression(&reply.from, indices, rust, line, mappings, representation);
    rust.push_str("; let _response = ");
    expression(&reply.value, indices, rust, line, mappings, representation);
    write!(rust, "; actor_runtime::gen_server::reply(_actor, _from.0, _from.1, ActorMessage({message})); \"ok\" }}").unwrap();
}

pub(in crate::emit) fn request<'a>(
    request: &'a ServerRequest,
    result: Type,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let shapes = representation.shapes;
    let mailbox = representation.actor_message.expect("GenServer mailbox");
    rust.push_str("{ use actor_runtime::gen_server; let _destination = ");
    expression(
        &request.destination,
        indices,
        rust,
        line,
        mappings,
        representation,
    );
    rust.push_str("; let _payload = ");
    expression(
        &request.payload,
        indices,
        rust,
        line,
        mappings,
        representation,
    );
    let recipient = find_recipient(
        "_destination.clone()",
        request.destination.ty,
        representation,
    );
    // Look up a registered name only after all arguments have run.
    // The timeout expression can itself register or unregister it.
    if let Some(call) = &request.call {
        rust.push_str("; let _timeout = ");
        expression(&call.timeout, indices, rust, line, mappings, representation);
    }
    write!(rust, "; let _server = {recipient}; ").unwrap();
    let packet = match request.kind {
        RequestKind::Call => {
            "crate::ExnShared::new((\"$gen_call\", crate::ExnShared::new((pid, reference)), _payload.clone()))"
        }
        RequestKind::Cast => "crate::ExnShared::new((\"$gen_cast\", _payload))",
        RequestKind::Terminate => {
            r#"crate::ExnShared::new(("system",crate::ExnShared::new((pid,reference)),crate::ExnShared::new(("terminate",_payload.clone()))))"#
        }
        RequestKind::ReplaceState => {
            r#"crate::ExnShared::new(("system", crate::ExnShared::new((pid, reference)), crate::ExnShared::new(("replace_state", _payload.clone()))))"#
        }
        RequestKind::GetState | RequestKind::Suspend | RequestKind::Resume => {
            r#"crate::ExnShared::new(("system", crate::ExnShared::new((pid, reference)), _payload))"#
        }
        RequestKind::Stop => {
            "crate::ExnShared::new((\"$gen_stop\", crate::ExnShared::new((pid, reference)), _payload.clone()))"
        }
    };
    let packet = shapes.convert(packet, request.message, mailbox);
    let Some(call) = &request.call else {
        write!(
            rust,
            "if let Some(pid) = _server {{ _actor.post(pid, ActorMessage({packet})); }} \"ok\" }}"
        )
        .unwrap();
        return;
    };

    let wait = if request.kind.system_command().is_some() {
        system::wait("_timeout.clone()", call.timeout.ty, representation)
    } else {
        actor_delay("_timeout.clone()", call.timeout.ty, representation)
    };
    let down = down_message(call.down, representation);
    write!(rust, "; let _wait = ({wait})?; ").unwrap();
    let mut select = String::from("match &message.0 { ");
    for &reply in &call.replies {
        let Some(Shape::Tuple(fields)) = shapes.get(reply) else {
            unreachable!()
        };
        let response = if request.kind == RequestKind::GetState {
            let Some(Shape::Tuple(ok)) = shapes.get(fields[1]) else {
                unreachable!()
            };
            shapes.convert("signal.1.1.clone()", ok[1], result)
        } else {
            shapes.convert("signal.1.clone()", fields[1], result)
        };
        let pattern = variant_pattern(reply, "signal", representation);
        write!(
            select,
            "{pattern} if signal.0 == reference => Some(gen_server::Call::Reply({response})), "
        )
        .unwrap();
    }
    let pattern = variant_pattern(call.down, "signal", representation);
    let Some(Shape::Tuple(fields)) = shapes.get(call.down) else {
        unreachable!()
    };
    let reason = shapes.convert("signal.4.clone()", fields[4], representation.actor_exit);
    write!(select, "{pattern} if signal.0 == \"DOWN\" && signal.1 == reference => Some(gen_server::Call::Exit(ActorExitReason({reason}))), _ => None }}").unwrap();
    let reply = if call.matches_stop.is_some() {
        "()"
    } else {
        "_"
    };
    write!(rust, "let _outcome: gen_server::Call<{reply}, ActorExitReason> = gen_server::call(_actor, _server, _wait, |pid, reference| ActorMessage({packet}), gen_server::CallProtocol {{ down: {down}, select: |message, reference| {select} }}).await?; match _outcome {{ ").unwrap();
    if let Some(matches_stop) = &call.matches_stop {
        rust.push_str("gen_server::Call::Exit(_actual_reason) if ");
        comparison_expression(
            matches_stop,
            indices,
            rust,
            line,
            mappings,
            representation,
            false,
        );
        rust.push_str(" => \"ok\", ");
    } else {
        rust.push_str("gen_server::Call::Reply(value) => value, ");
    }
    rust.push_str("_failed => { ");

    let crate::analysis::ExprKind::Transfer(_, failure, _) = &call.failure.kind else {
        unreachable!()
    };
    super::super::failure::emit(request, failure.ty, rust, representation);
    expression(&call.failure, indices, rust, line, mappings, representation);
    rust.push_str(" } } }");
}

fn find_recipient(value: &str, ty: Type, representation: Representation<'_>) -> String {
    if ty.is_atom() {
        return format!("_actor.whereis({value})");
    }
    if let (Repr::Shape(id), Some(Shape::Union(members))) = representation.shapes.layout(ty) {
        let mut branches = String::from("match ");
        write!(branches, "{value} {{ ").unwrap();
        for (index, &member) in members.iter().enumerate() {
            let destination = find_recipient("name", member, representation);
            write!(branches, "Shape{id}::V{index}(name) => {destination}, ").unwrap();
        }
        branches.push('}');
        return branches;
    }
    format!("Some({value})")
}
