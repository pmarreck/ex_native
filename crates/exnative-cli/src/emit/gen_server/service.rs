pub(super) mod system;
use super::termination::Callback;
use super::{FunctionId, Mapping, Representation, Shape, Type, expression};
use crate::analysis::{ExprKind, GenServerStartPlan, RequestKind, ServerEvent};
use crate::emit::owned;
use crate::shapes::Repr;
use std::collections::BTreeMap;
use std::fmt::Write;

mod client;
pub(in crate::emit) use client::{reply, request};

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
    write!(rust, "move |_actor, (_state, _next): ({state_name}, gen_server::Next<{continuation_name}>)| Box::pin(async move {{ gen_server::serve(_actor, _state, _next, {select}, move |_actor, _event, _state, _suspended| ").unwrap();
    representation.begin_actor_callback(rust);
    rust.push_str("match _event { ");
    if let Some(mail) = representation.actor_message {
        rust.push_str("gen_server::Event::Message(message) => match &message.0 { ");

        if let Some(exit) = plan.exit_message {
            let pattern = variant_pattern(exit, "signal", representation);
            let Some(Shape::Tuple(fields)) = representation.shapes.get(exit) else {
                unreachable!()
            };
            let reason = representation.shapes.convert(
                &owned("signal.2", fields[2], representation),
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
        system::stops(plan, rust, representation);
        for callback in &plan.callbacks {
            let pattern = variant_pattern(callback.message, "signal", representation);
            let change = callback.request.kind == RequestKind::ChangeCode;
            let replace = callback.request.kind == RequestKind::ReplaceState;
            let guard = if change {
                r#" && signal.2.0 == "change_code""#
            } else if replace {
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
            let is_call = callback.request.kind.is_call();
            let shapes = representation.shapes;
            let Some(Shape::Tuple(parts)) = shapes.get(callback.message) else {
                unreachable!("a server message is a tuple")
            };
            // The message is only borrowed, and the callback owns its arguments.
            let part =
                |index: usize| owned(&format!("signal.{index}"), parts[index], representation);
            if change {
                let old = part(2);
                write!(rust, r#"let _server_arg0 = {old}; let _server_arg1 = _state; let _server_arg2 = if _suspended {{ "suspended" }} else {{ "running" }}; "#).unwrap();
            } else if replace {
                let Some(Shape::Tuple(payload)) = shapes.get(parts[2]) else {
                    unreachable!("replace_state comes with its function")
                };
                let replacement = owned("signal.2.1", payload[1], representation);
                write!(
                    rust,
                    "let _server_arg0 = {replacement}; let _server_arg1 = _state; "
                )
                .unwrap();
            } else if is_call {
                let (request, from) = (part(2), part(1));
                write!(rust, "let _server_arg0 = {request}; let _server_arg1 = {from}; let _server_arg2 = _state; ").unwrap();
            } else {
                let request = part(1);
                write!(
                    rust,
                    "let _server_arg0 = {request}; let _server_arg1 = _state; "
                )
                .unwrap();
            }
            rust.push_str("match ");
            Callback::request(callback.request.kind).protect(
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
            let failure = super::actor_exit_reason("error", representation);
            let message = if is_call {
                // Calls and alias requests carry their caller in the envelope.
                let request = crate::emit::case::value_text(
                    "&signal.2",
                    callback.request.payload.ty(),
                    representation,
                );
                format!(r#"format!("Last message (from <local PID>): {{}}", {request})"#)
            } else {
                let text =
                    crate::emit::case::value_text("&signal", callback.message, representation);
                format!(r#"format!("Last message: {{}}", {text})"#)
            };
            let has_terminate = plan.terminate.is_some();
            let from = if is_call { "Some(signal.1.0)" } else { "None" };
            write!(rust, " {{ Ok(value) => {checked}, Err(error) => gen_server::Step::failure(error.server_banner(), {failure}, {previous}) }}.with_message({has_terminate}, {from}, || {message}) }}, ").unwrap();
        }
        rust.push_str("_ => { ");
        if let Some(receive) = &actions.received {
            let ExprKind::Call(_, args) = &receive.invocation.kind else {
                unreachable!()
            };
            let input = representation.shapes.convert(
                &owned("message.0", mail, representation),
                mail,
                args[0].ty,
            );
            write!(rust, "let _server_arg0 = {input}; ").unwrap();
            emit_event(
                (receive, Callback::Info),
                plan,
                indices,
                rust,
                line,
                mappings,
                representation,
            );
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
        emit_event(
            (receive, Callback::Info),
            plan,
            indices,
            rust,
            line,
            mappings,
            representation,
        );
        rust.push_str(" }, ");
    }
    if let Some(continued) = &actions.continued {
        rust.push_str("gen_server::Event::Continue(_server_arg0) => { ");
        emit_event(
            (continued, Callback::Continue),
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
    (event, kind): (&'a ServerEvent, Callback),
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
    kind.protect(
        &event.invocation,
        indices,
        rust,
        line,
        mappings,
        representation,
    );
    super::catch_return(event.invocation.ty, &event.outcome, rust, representation);
    let ExprKind::Call(_, args) = &event.invocation.kind else {
        unreachable!()
    };
    let input = crate::emit::case::value_text("&_server_arg0", args[0].ty, representation);
    let message = match kind {
        Callback::Info => format!(r#"format!("Last message: {{}}", {input})"#),
        Callback::Continue => {
            format!(r#"format!("Last message: {{{{:continue, {{}}}}}}", {input})"#)
        }
        _ => unreachable!("only info and continue callbacks dispatch events"),
    };
    let failure = super::actor_exit_reason("error", representation);
    let has_terminate = plan.terminate.is_some();
    write!(rust, " {{ Ok(value) => {checked}, Err(error) => gen_server::Step::failure(error.server_banner(), {failure}, _server_arg1) }}.with_message({has_terminate}, None, || {message})").unwrap();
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
            cases.push_str(&crate::emit::layout::variant_arm(id, index, &decoded));
        }
        cases.push('}');
        return cases;
    }
    let is_call = kind.is_some_and(RequestKind::is_call);
    let alias_tag = kind == Some(RequestKind::AliasCall);
    let target = reply_target("signal.1", alias_tag);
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
    let text = crate::emit::case::value_text(&format!("&({value})"), returned, representation);
    let invalid = format!(
        r#"gen_server::Step::failure(format!("** (stop) bad return value: {{}}", {text}), ActorExitReason({reason}), {previous})"#
    );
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
    if (is_call
        || matches!(
            kind,
            Some(RequestKind::ReplaceState | RequestKind::ChangeCode)
        ))
        && matches!(fields.len(), 3 | 4)
        && tagged("reply")
        && shapes
            .alternatives(&fields[2])
            .iter()
            .all(|field| shapes.contains_repr(shapes.alternatives(&state), *field))
    {
        let payload = tagged_reply(
            &format!("{value}.1.clone()"),
            fields[1],
            alias_tag,
            representation,
        );
        let new_state = shapes.convert(
            &owned(&format!("{value}.2"), fields[2], representation),
            fields[2],
            state,
        );
        if matches!(
            kind,
            Some(RequestKind::ReplaceState | RequestKind::ChangeCode)
        ) {
            return format!(
                "{{ ({target}).deliver(_actor, ActorMessage({payload})); gen_server::Step::System({new_state}, None) }}"
            );
        }
        let next = callback_next(
            value,
            fields.get(3).copied(),
            3,
            continuation,
            representation,
        );
        write!(branches, "\"reply\" => match {next} {{ Some(next) => {{ ({target}).deliver(_actor, ActorMessage({payload})); gen_server::Step::Next({new_state}, next) }}, None => {invalid} }}, ").unwrap();
    }
    if matches!(fields.len(), 2 | 3)
        && tagged("noreply")
        && shapes
            .alternatives(&fields[1])
            .iter()
            .all(|field| shapes.contains_repr(shapes.alternatives(&state), *field))
    {
        let new_state = shapes.convert(
            &owned(&format!("{value}.1"), fields[1], representation),
            fields[1],
            state,
        );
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
            &owned(&format!("{value}.1"), fields[1], representation),
            fields[1],
            representation.actor_exit,
        );
        let state_index = fields.len() - 1;
        let state = shapes.convert(
            &owned(
                &format!("{value}.{state_index}"),
                fields[state_index],
                representation,
            ),
            fields[state_index],
            state,
        );
        if fields.len() == 4 {
            let response = tagged_reply(
                &format!("{value}.2.clone()"),
                fields[2],
                alias_tag,
                representation,
            );
            write!(branches, "\"stop\" => gen_server::Step::Stop {{ reason: ActorExitReason({reason}), state: {state}, last_message: None, banner: None, reply: Some(gen_server::FinalReply {{ target: {target}, response: ActorMessage({response}) }}) }}, ").unwrap();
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
    tagged_reply(value, layout, false, representation)
}

fn tagged_reply(
    value: &str,
    layout: Type,
    alias_tag: bool,
    representation: Representation<'_>,
) -> String {
    let shapes = representation.shapes;
    let mailbox = representation.actor_message.expect("GenServer mailbox");
    let tag_matches = |tag| match shapes.get(tag) {
        Some(Shape::ActorReference) => !alias_tag,
        Some(Shape::ImproperCons { head, tail }) => {
            alias_tag && head.is_atom() && matches!(shapes.get(*tail), Some(Shape::ActorReference))
        }
        _ => false,
    };
    let reply = shapes.alternatives(&mailbox).iter().copied().find(|&candidate| matches!(shapes.get(candidate), Some(Shape::Tuple(reply)) if reply.len() == 2 && tag_matches(reply[0]) && shapes.same_repr(reply[1], layout))).expect("callback reply mailbox");
    shapes.convert(
        &format!("crate::ExnShared::new((signal.1.1.clone(), {value}))"),
        reply,
        mailbox,
    )
}

fn reply_target(from: &str, alias_tag: bool) -> String {
    if alias_tag {
        format!(
            r#"if {from}.1.0 == "alias" {{ actor_runtime::gen_server::ReplyTarget::Alias({from}.1.1) }} else {{ actor_runtime::gen_server::ReplyTarget::Tagged({from}.0) }}"#
        )
    } else {
        format!("actor_runtime::gen_server::ReplyTarget::Reference({from}.0, {from}.1)")
    }
}
