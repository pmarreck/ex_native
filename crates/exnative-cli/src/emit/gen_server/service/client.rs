//! Client-side request encoding, monitoring and reply selection.
use super::{
    FunctionId, Mapping, Representation, Shape, Type, expression, system, variant_pattern,
};
use crate::analysis::{RequestKind, ServerReply, ServerRequest};
use crate::emit::{actor_delay, comparison_expression, down_message, owned};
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
    rust.push_str("{ let _from = ");
    expression(&reply.from, indices, rust, line, mappings, representation);
    rust.push_str("; let _response = ");
    expression(&reply.value, indices, rust, line, mappings, representation);
    rust.push_str("; match _from { ");
    for route in &reply.routes {
        use crate::analysis::ReplyTag;
        let mailbox = representation.actor_message.expect("GenServer mailbox");
        let pattern = representation
            .shapes
            .pattern_for("_from", reply.from.ty, route.input)
            .expect("reply tag alternative");
        let packet = representation.shapes.convert(
            "crate::ExnShared::new((_from.1.clone(), _response))",
            route.message,
            mailbox,
        );
        let target = match route.tag {
            ReplyTag::Reference => super::reply_target("_from", false),
            ReplyTag::AliasList => super::reply_target("_from", true),
            ReplyTag::Plain => "actor_runtime::gen_server::ReplyTarget::Tagged(_from.0)".into(),
        };
        write!(
            rust,
            "{pattern} => ({target}).deliver(_actor, ActorMessage({packet})), "
        )
        .unwrap();
    }
    let error = crate::emit::builtin_function_clause(reply.label);
    write!(rust, "_ => return Err({error}) }}; \"ok\" }}").unwrap();
}

pub(in crate::emit) fn request<'a>(
    request: &'a ServerRequest,
    expr: &'a crate::analysis::TypedExpr,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let shapes = representation.shapes;
    let result = expr.ty;
    let mailbox = representation.actor_message.expect("GenServer mailbox");
    rust.push_str("{ use actor_runtime::gen_server; ");
    if let Some(nodes) = request
        .multi
        .as_ref()
        .and_then(|multi| multi.nodes.as_ref())
    {
        rust.push_str("let _nodes = ");
        expression(nodes, indices, rust, line, mappings, representation);
        rust.push_str("; ");
    }
    let result = request.multi.as_ref().map_or(result, |multi| multi.reply);
    rust.push_str("let _destination = ");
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
        &owned("_destination", request.destination.ty, representation),
        request.destination.ty,
        representation,
    );
    // Look up a registered name only after all arguments have run.
    // The timeout expression can itself register or unregister it.
    if let Some(call) = &request.call {
        rust.push_str("; let _timeout = ");
        expression(&call.timeout, indices, rust, line, mappings, representation);
    }
    if request.qualified.is_some() {
        rust.push_str(
            "; let mut _disconnected: Option<&'static str> = None; let mut _malformed = false",
        );
    }
    write!(rust, "; let _server = {recipient}; ").unwrap();
    if request
        .qualified
        .as_ref()
        .is_some_and(|pair| pair.malformed.is_none())
    {
        let failure = crate::emit::builtin_function_clause(":gen.do_for_proc/2");
        write!(rust, "if _malformed {{ return Err({failure}); }} ").unwrap();
    }
    let payload = owned("_payload", request.payload.ty, representation);
    let packet = match request.kind {
        RequestKind::AliasCall => unreachable!("alias calls use explicit packets"),
        RequestKind::Call => {
            format!("crate::ExnShared::new((\"$gen_call\", crate::ExnShared::new((pid, reference)), {payload}))")
        }
        RequestKind::Cast => "crate::ExnShared::new((\"$gen_cast\", _payload))".into(),
        RequestKind::Terminate => {
            format!(r#"crate::ExnShared::new(("system",crate::ExnShared::new((pid,reference)),crate::ExnShared::new(("terminate",{payload}))))"#)
        }
        RequestKind::ChangeCode => {
            format!(r#"crate::ExnShared::new(("system", crate::ExnShared::new((pid, reference)), {payload}))"#)
        }
        RequestKind::ReplaceState => {
            format!(r#"crate::ExnShared::new(("system", crate::ExnShared::new((pid, reference)), crate::ExnShared::new(("replace_state", {payload}))))"#)
        }
        RequestKind::GetState | RequestKind::Suspend | RequestKind::Resume => {
            r#"crate::ExnShared::new(("system", crate::ExnShared::new((pid, reference)), _payload))"#.into()
        }
        RequestKind::Stop => {
            format!("crate::ExnShared::new((\"$gen_stop\", crate::ExnShared::new((pid, reference)), {payload}))")
        }
    };
    let packet = shapes.convert(&packet, request.message, mailbox);
    let Some(call) = &request.call else {
        write!(
            rust,
            "if let Some(pid) = _server {{ _actor.post(pid, ActorMessage({packet})); }} \"ok\" }}"
        )
        .unwrap();
        return;
    };

    let wait = if request.multi.is_some() {
        system::relative_timeout(
            &owned("_timeout", call.timeout.ty, representation),
            call.timeout.ty,
            representation,
            ":gen_server.multi_call/4",
        )
    } else if request.kind.system_command().is_some() {
        system::wait(
            &owned("_timeout", call.timeout.ty, representation),
            call.timeout.ty,
            representation,
        )
    } else {
        actor_delay(
            &owned("_timeout", call.timeout.ty, representation),
            call.timeout.ty,
            representation,
        )
    };
    let down = down_message(call.down, representation);
    write!(rust, "let _wait = ({wait})?; ").unwrap();
    let mut select = String::from("match &message.0 { ");
    let mut tag = String::from("match &message.0 { ");
    for &reply in &call.replies {
        let Some(Shape::Tuple(fields)) = shapes.get(reply) else {
            unreachable!()
        };
        let response = if request.kind == RequestKind::GetState {
            let Some(Shape::Tuple(ok)) = shapes.get(fields[1]) else {
                unreachable!()
            };
            shapes.convert(&owned("signal.1.1", ok[1], representation), ok[1], result)
        } else {
            shapes.convert(
                &owned("signal.1", fields[1], representation),
                fields[1],
                result,
            )
        };
        let pattern = variant_pattern(reply, "signal", representation);
        write!(tag, "{pattern} => Some(signal.0), ").unwrap();
        write!(
            select,
            "{pattern} if signal.0 == reference => Some(gen_server::Call::Reply({response})), "
        )
        .unwrap();
    }
    // Ignore unrelated references. A reply to this request with an
    // unrecognized layout is a compiler error, never a server timeout.
    for &layout in shapes.alternatives(&mailbox) {
        if let Some(Shape::Tuple(fields)) = shapes.get(layout)
            && let [tag_type, _] = fields.as_slice()
            && matches!(shapes.get(*tag_type), Some(Shape::ActorReference))
            && !call
                .replies
                .iter()
                .any(|&known| shapes.same_repr(known, layout))
        {
            let pattern = variant_pattern(layout, "signal", representation);
            write!(tag, "{pattern} => Some(signal.0), ").unwrap();
            write!(
                select,
                "{pattern} if signal.0 == reference => Some(gen_server::Call::UnexpectedReply), "
            )
            .unwrap();
        }
    }
    let pattern = variant_pattern(call.down, "signal", representation);
    let Some(Shape::Tuple(fields)) = shapes.get(call.down) else {
        unreachable!()
    };
    let reason = shapes.convert(
        &owned("signal.4", fields[4], representation),
        fields[4],
        representation.actor_exit,
    );
    write!(select, "{pattern} if signal.0 == \"DOWN\" && signal.1 == reference => Some(gen_server::Call::Exit(ActorExitReason({reason}))), _ => None }}").unwrap();
    if let Some(multi) = &request.multi {
        // multi_call uses a timer, whose range exceeds a receive timeout.
        rust.push_str("if _wait.is_some_and(|ms| !exn_relative_timer_fits(ms, exn_monotonic_origin().elapsed())) { return Err(RuntimeError::BifArgument(\"\")); } ");
        write!(
            tag,
            "{pattern} if signal.0 == \"DOWN\" => Some(signal.1), _ => None }}"
        )
        .unwrap();
        let nodes = match &multi.nodes {
            None => r#"["nonode@nohost"].into_iter()"#,
            Some(nodes) if shapes.is_empty_list(nodes.ty) => "std::iter::empty()",
            Some(_) => "_nodes.iter().copied()",
        };
        write!(rust,"let (_good,_bad)=gen_server::multi_call(_actor, {nodes}, _server, _wait, |pid, reference| ActorMessage({packet}), gen_server::CallProtocol {{down:{down},select:|message, reference| {select}}}, |message| {tag}).await?; crate::ExnShared::new((List::from_values(_good.into_iter().map(crate::ExnShared::new)), List::from_values(_bad.into_iter()))) }}").unwrap();
        return;
    }
    let reply = if call.matches_stop.is_some() {
        "()"
    } else {
        "_"
    };
    if request.kind == RequestKind::Call
        && let crate::analysis::FailureContext::Wrapped {
            module, timeout, ..
        } = call.context
    {
        let api = match (module, timeout) {
            ("Elixir.GenServer", _) => "Elixir",
            (_, false) => "Erlang2",
            (_, true) => "Erlang3",
        };
        let frame = representation
            .client_frames
            .get(&crate::emit::actor_frames::site(expr))
            .map_or_else(
                || "None".to_owned(),
                |origin| {
                    format!(
                        "Some(&{})",
                        crate::emit::source_frame(origin, &expr.span, representation)
                    )
                },
            );
        write!(rust,"let _client = gen_server::waiting(_actor, {frame}, gen_server::CallApi::{api}, _wait.is_none()); ").unwrap();
    }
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
    // Both namespaces can share a tuple layout. Inspect the tag at runtime,
    // after evaluating the caller's arguments and before publishing a monitor.
    if let Some(Shape::Tuple(fields)) = representation.shapes.get(ty) {
        let key = crate::emit::map_keys::identity("&address.1", fields[1], representation);
        let host = representation.project_operand(
            &owned("address.1", fields[1], representation),
            fields[1],
            Type::ATOM,
        );
        let local = crate::analysis::LOCAL_NODE;
        return format!(
            r#"{{ let address = {value};
                if address.0 == "global" {{
                    _actor.global_whereis(&({key}).0)
                }} else if let Some(host) = {host} {{
                    if host == {local:?} {{ _actor.whereis(address.0) }}
                    else {{ _disconnected = Some(host); None }}
                }} else {{ _malformed = true; None }}
            }}"#
        );
    }
    format!("Some({value})")
}
