mod system;
use super::{FunctionId, Mapping, Representation, Shape, Type, emit_protected, expression};
use crate::analysis::{
    ExprKind, GenServerStartPlan, RequestKind, ServerEvent, ServerReply, ServerRequest,
};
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
    super::failure::emit(request, failure.ty, rust, representation);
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

fn variant_pattern(layout: Type, binding: &str, representation: Representation<'_>) -> String {
    let mailbox = representation.actor_message.expect("GenServer mailbox");
    if let (Repr::Shape(id), Some(Shape::Union(members))) = representation.shapes.layout(mailbox) {
        let index = members
            .iter()
            .position(|candidate| representation.shapes.same_repr(*candidate, layout))
            .expect("registered message layout");
        format!("Shape{id}::V{index}({binding})")
    } else {
        debug_assert!(representation.shapes.same_repr(layout, mailbox));
        binding.to_owned()
    }
}

pub(super) fn run<'a>(
    plan: &'a GenServerStartPlan,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let Some(state) = plan.state else {
        rust.push_str("|_actor, _initial: ()| Box::pin(async {})");
        return;
    };
    let state_name = representation.rust_type(state);
    let actions = plan
        .actions
        .as_ref()
        .expect("actions accompany initialized state");
    let continuation = actions.continuation;
    let continuation_name =
        continuation.map_or_else(|| "()".into(), |layout| representation.rust_type(layout));
    let select = system::selector(plan, representation);
    write!(rust, "move |_actor, (_state, _next): ({state_name}, gen_server::Next<{continuation_name}>)| Box::pin(async move {{ gen_server::serve(_actor, _state, _next, {select}, move |_actor, _event, _state| Box::pin(async move {{ match _event {{ ").unwrap();
    if let Some(mail) = representation.actor_message {
        rust.push_str("gen_server::Event::Message(message) => match &message.0 { ");

        if let Some(exit) = plan.exit_message {
            let pattern = variant_pattern(exit, "signal", representation);
            let Some(Shape::Tuple(fields)) = representation.shapes.get(exit) else {
                unreachable!()
            };
            let reason = representation.shapes.convert(
                "signal.2.clone()",
                fields[2],
                representation.actor_exit,
            );
            write!(rust, "{pattern} if signal.0 == \"EXIT\" && signal.1 == _server_parent => gen_server::Step::stop(ActorExitReason({reason}), _state), ").unwrap();
        }
        if let Some((request, reply)) = plan.state_query {
            let pattern = variant_pattern(request, "signal", representation);
            let value = reply_message(
                r#"crate::ExnShared::new(("ok", _state.clone()))"#,
                reply,
                representation,
            );
            // OTP resumes the same receive timeout after a system message.
            write!(
                rust,
                r#"{pattern} if signal.0 == "system" && signal.2 == "get_state" => {{ gen_server::reply(_actor, signal.1.0, signal.1.1, ActorMessage({value})); gen_server::Step::System(_state, None) }}, "#
            )
            .unwrap();
        }
        system::suspension(plan, rust, representation);
        for stop in &plan.stops {
            let pattern = variant_pattern(stop.message, "signal", representation);
            let reason = representation.shapes.convert(
                "signal.2.clone()",
                stop.reason,
                representation.actor_exit,
            );
            write!(rust, "{pattern} if signal.0 == \"$gen_stop\" => gen_server::Step::stop(ActorExitReason({reason}), _state), ").unwrap();
        }
        for callback in &plan.callbacks {
            let pattern = variant_pattern(callback.message, "signal", representation);
            let replace = callback.request.kind == RequestKind::ReplaceState;
            let guard = if replace {
                r#" && signal.2.0 == "replace_state""#
            } else {
                ""
            };
            write!(
                rust,
                "{pattern} if signal.0 == {:?}{guard} => {{ ",
                callback.request.kind.tag()
            )
            .unwrap();
            let is_call = callback.request.kind == RequestKind::Call;
            if replace {
                rust.push_str("let _server_arg0 = signal.2.1.clone(); let _server_arg1 = _state; ");
            } else if is_call {
                rust.push_str("let _server_arg0 = signal.2.clone(); let _server_arg1 = signal.1.clone(); let _server_arg2 = _state; ");
            } else {
                rust.push_str("let _server_arg0 = signal.1.clone(); let _server_arg1 = _state; ");
            }
            rust.push_str("match ");
            emit_protected(
                &callback.invocation,
                indices,
                rust,
                line,
                mappings,
                representation,
            );

            super::catch_return(
                callback.invocation.ty,
                &callback.outcome,
                rust,
                representation,
            );
            let checked = callback_result(
                (&callback.outcome, callback.outcome.result),
                "value",
                state,
                Some(callback.request.kind),
                continuation,
                representation,
            );
            let previous = if is_call {
                "_server_arg2"
            } else {
                "_server_arg1"
            };
            let error = super::termination::report(
                "error",
                previous,
                state,
                Some(("signal", callback.message)),
                representation,
            );
            write!(
                rust,
                " {{ Ok(value) => {checked}, Err(error) => {error} }} }}, "
            )
            .unwrap();
        }
        rust.push_str("_ => { ");
        if let Some(receive) = &actions.received {
            let ExprKind::Call(_, args) = &receive.invocation.kind else {
                unreachable!()
            };
            let input = representation
                .shapes
                .convert("message.0.clone()", mail, args[0].ty);
            write!(rust, "let _server_arg0 = {input}; ").unwrap();
            emit_event(receive, plan, indices, rust, line, mappings, representation);
        } else {
            rust.push_str("gen_server::Step::Next(_state, gen_server::Next::Receive(None))");
        }
        rust.push_str(" }, }, ");
    }
    if let Some(receive) = &actions.received {
        let ExprKind::Call(_, args) = &receive.invocation.kind else {
            unreachable!()
        };
        let input = representation
            .shapes
            .convert("\"timeout\"", Type::ATOM, args[0].ty);
        write!(
            rust,
            "gen_server::Event::Timeout => {{ let _server_arg0 = {input}; "
        )
        .unwrap();
        emit_event(receive, plan, indices, rust, line, mappings, representation);
        rust.push_str(" }, ");
    }
    if let Some(continued) = &actions.continued {
        rust.push_str("gen_server::Event::Continue(_server_arg0) => { ");
        emit_event(
            continued,
            plan,
            indices,
            rust,
            line,
            mappings,
            representation,
        );
        rust.push_str(" }, ");
    }
    rust.push_str("_ => gen_server::Step::Next(_state, gen_server::Next::Receive(None)), } }), ");
    super::termination::emit(plan, indices, rust, line, mappings, representation);
    rust.push_str(").await; })");
}

fn emit_event<'a>(
    event: &'a ServerEvent,
    plan: &'a GenServerStartPlan,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let continuation = plan
        .actions
        .as_ref()
        .and_then(|actions| actions.continuation);

    let checked = callback_result(
        (&event.outcome, event.outcome.result),
        "value",
        plan.state.expect("event runs in an initialized server"),
        None,
        continuation,
        representation,
    );
    rust.push_str("let _server_arg1 = _state; match ");
    emit_protected(
        &event.invocation,
        indices,
        rust,
        line,
        mappings,
        representation,
    );
    super::catch_return(event.invocation.ty, &event.outcome, rust, representation);
    let state = plan.state.expect("event runs in initialized server");
    let error = super::termination::report("error", "_server_arg1", state, None, representation);
    write!(rust, " {{ Ok(value) => {checked}, Err(error) => {error} }}").unwrap();
}

fn callback_next(
    value: &str,
    layout: Option<Type>,
    index: usize,
    continuation: Option<Type>,
    representation: Representation<'_>,
) -> String {
    match layout {
        Some(layout) => super::actions::next(
            &format!("{value}.{index}.clone()"),
            layout,
            continuation,
            representation,
        ),
        None => "Some(gen_server::Next::Receive(None))".into(),
    }
}

fn callback_result(
    (outcome, returned): (&crate::analysis::ServerOutcome, Type),
    value: &str,
    state: Type,
    kind: Option<RequestKind>,
    continuation: Option<Type>,
    representation: Representation<'_>,
) -> String {
    let shapes = representation.shapes;
    if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(returned) {
        // The complete result retains the possible callback tags for each variant.
        let mut cases = format!("match {value} {{ ");
        for (index, &member) in members.iter().enumerate() {
            let decoded = callback_result(
                (outcome, member),
                "member",
                state,
                kind,
                continuation,
                representation,
            );
            write!(cases, "Shape{id}::V{index}(member) => {decoded}, ").unwrap();
        }
        cases.push('}');
        return cases;
    }
    let is_call = kind == Some(RequestKind::Call);
    let previous = if is_call {
        "_server_arg2"
    } else {
        "_server_arg1"
    };
    let result = outcome.result;
    let complete = shapes.convert(value, returned, result);
    let reason = shapes.convert(
        &format!("crate::ExnShared::new((\"bad_return_value\", {complete}))"),
        outcome.bad_return,
        representation.actor_exit,
    );
    let invalid = format!("gen_server::Step::stop(ActorExitReason({reason}), {previous})");
    let Some(Shape::Tuple(fields)) = shapes.get(returned) else {
        return invalid;
    };
    if !fields.first().is_some_and(|field| field.is_atom()) {
        return invalid;
    }
    let tag = outcome.tag.as_deref();
    let tagged = |wanted| {
        tag.is_none_or(|known| known == wanted)
            && shapes.may_have_tuple_tag(result, returned, wanted)
    };
    let mut branches = format!("match {value}.0 {{ ");
    if (is_call || kind == Some(RequestKind::ReplaceState))
        && matches!(fields.len(), 3 | 4)
        && tagged("reply")
        && shapes
            .alternatives(&fields[2])
            .iter()
            .all(|field| shapes.contains_repr(shapes.alternatives(&state), *field))
    {
        let payload = reply_message(&format!("{value}.1.clone()"), fields[1], representation);
        let new_state = shapes.convert(&format!("{value}.2.clone()"), fields[2], state);
        if kind == Some(RequestKind::ReplaceState) {
            return format!(
                "{{ gen_server::reply(_actor, signal.1.0, signal.1.1, ActorMessage({payload})); gen_server::Step::System({new_state}, None) }}"
            );
        }
        let next = callback_next(
            value,
            fields.get(3).copied(),
            3,
            continuation,
            representation,
        );
        write!(branches, "\"reply\" => match {next} {{ Some(next) => {{ gen_server::reply(_actor, signal.1.0, signal.1.1, ActorMessage({payload})); gen_server::Step::Next({new_state}, next) }}, None => {invalid} }}, ").unwrap();
    }
    if matches!(fields.len(), 2 | 3)
        && tagged("noreply")
        && shapes
            .alternatives(&fields[1])
            .iter()
            .all(|field| shapes.contains_repr(shapes.alternatives(&state), *field))
    {
        let new_state = shapes.convert(&format!("{value}.1.clone()"), fields[1], state);
        let next = callback_next(
            value,
            fields.get(2).copied(),
            2,
            continuation,
            representation,
        );
        write!(
            branches,
            "\"noreply\" => match {next} {{ Some(next) => gen_server::Step::Next({new_state}, next), None => {invalid} }}, "
        )
        .unwrap();
    }
    if (fields.len() == 3 || is_call && fields.len() == 4) && tagged("stop") {
        let reason = shapes.convert(
            &format!("{value}.1.clone()"),
            fields[1],
            representation.actor_exit,
        );
        let state_index = fields.len() - 1;
        let state = shapes.convert(
            &format!("{value}.{state_index}.clone()"),
            fields[state_index],
            state,
        );
        if fields.len() == 4 {
            let response = reply_message(&format!("{value}.2.clone()"), fields[2], representation);
            write!(branches, "\"stop\" => gen_server::Step::Stop {{ reason: ActorExitReason({reason}), state: {state}, reply: Some(gen_server::FinalReply {{ caller: signal.1.0, reference: signal.1.1, response: ActorMessage({response}) }}) }}, ").unwrap();
        } else {
            write!(
                branches,
                "\"stop\" => gen_server::Step::stop(ActorExitReason({reason}), {state}), "
            )
            .unwrap();
        }
    }
    write!(branches, "_ => {invalid} }}").unwrap();
    branches
}

fn reply_message(value: &str, layout: Type, representation: Representation<'_>) -> String {
    let shapes = representation.shapes;
    let mailbox = representation.actor_message.expect("GenServer mailbox");
    let reply = shapes.alternatives(&mailbox).iter().copied().find(|&candidate| matches!(shapes.get(candidate), Some(Shape::Tuple(reply)) if reply.len() == 2 && matches!(shapes.get(reply[0]), Some(Shape::ActorReference)) && shapes.same_repr(reply[1], layout))).expect("callback reply mailbox");
    shapes.convert(
        &format!("crate::ExnShared::new((signal.1.1, {value}))"),
        reply,
        mailbox,
    )
}
