mod actions;
mod failure;
mod service;
mod termination;

pub(super) use service::{reply, request};

use super::{Mapping, Representation, actor_exit_reason, emit_protected, exit_message, expression};
use crate::analysis::{FunctionId, GenServerStartPlan, Type};
use crate::shapes::Repr;
use crate::shapes::Shape;
use std::collections::BTreeMap;
use std::fmt::Write;

pub(super) fn start<'a>(
    plan: &'a GenServerStartPlan,
    result: Type,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let shapes = representation.shapes;
    rust.push_str("{ use actor_runtime::gen_server; ");
    // OTP passes the registration before the callback argument. The
    // Elixir options follow it, and name: nil means no registration.
    let emit_name = |rust: &mut String, mappings: &mut Vec<Mapping<'a>>| {
        rust.push_str("let _server_name = ");
        if let Some(name) = &plan.name {
            rust.push_str("Some(");
            expression(name, indices, rust, line, mappings, representation);
            rust.push(')');
            if !plan.otp {
                rust.push_str(".filter(|&name| name != \"nil\")");
            }
        } else {
            rust.push_str("None");
        }
        rust.push_str("; ");
    };
    if plan.otp {
        emit_name(rust, mappings);
    }
    rust.push_str("let _actor_callback = ");
    expression(
        &plan.argument,
        indices,
        rust,
        line,
        mappings,
        representation,
    );
    rust.push_str("; ");
    if !plan.otp {
        emit_name(rust, mappings);
    }
    let linked = plan.exit_message.map_or_else(
        || "None".to_owned(),
        |message| format!("Some({})", exit_message(message, representation)),
    );
    write!(rust, "let _server_parent = _actor.pid(); match gen_server::start(_actor, _server_name, {linked}, move |_actor| Box::pin(async move {{ match ").unwrap();
    emit_protected(&plan.init, indices, rust, line, mappings, representation);
    let initialized = init_result(plan, representation);
    let error = actor_exit_reason("error", representation);
    write!(rust, " {{ Ok(initialized) => {initialized}, Err(error) => gen_server::Init::Reject({error}) }} }}), ").unwrap();
    service::run(plan, indices, rust, line, mappings, representation);
    rust.push_str(").await? { ");

    let started = shapes.convert("crate::ExnShared::new((\"ok\", pid))", plan.success, result);
    let ignored = shapes.convert("\"ignore\"", Type::ATOM, result);
    let Some(Shape::Tuple(failure)) = shapes.get(plan.failure) else {
        unreachable!()
    };
    let rejected_reason =
        super::supervisor::startup_error_reason("reason.0", failure[1], representation);
    let rejected = start_failure(&rejected_reason, failure[1], plan, result, representation);
    let Some(Shape::Tuple(started_fields)) = shapes.get(plan.already_started) else {
        unreachable!()
    };
    let Some(Shape::Tuple(success_fields)) = shapes.get(plan.success) else {
        unreachable!()
    };
    let owner = |value, ty| {
        let owner = shapes.convert(value, ty, started_fields[1]);
        let reason = format!("crate::ExnShared::new((\"already_started\", {owner}))");
        start_failure(&reason, plan.already_started, plan, result, representation)
    };
    let taken = owner("pid", success_fields[1]);
    let undefined = owner("\"undefined\"", Type::ATOM);
    write!(rust, "gen_server::Start::Ready(pid) => {started}, gen_server::Start::Ignore => {ignored}, gen_server::Start::Reject(reason) => {rejected}, gen_server::Start::Taken(pid) => {taken}, gen_server::Start::UndefinedName => {undefined} }} }}").unwrap();
}

fn start_failure(
    value: &str,
    ty: Type,
    plan: &GenServerStartPlan,
    result: Type,
    representation: Representation<'_>,
) -> String {
    let shapes = representation.shapes;
    let Some(Shape::Tuple(fields)) = shapes.get(plan.failure) else {
        unreachable!()
    };
    let reason = shapes.convert(value, ty, fields[1]);
    shapes.convert(
        &format!("crate::ExnShared::new((\"error\", {reason}))"),
        plan.failure,
        result,
    )
}

fn init_result(plan: &GenServerStartPlan, representation: Representation<'_>) -> String {
    let shapes = representation.shapes;
    if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(plan.init.ty) {
        let mut cases = String::from("match initialized { ");
        for (index, &member) in members.iter().enumerate() {
            let handled = init_alternative(member, "value", plan, representation);
            write!(cases, "Shape{id}::V{index}(value) => {handled}, ").unwrap();
        }
        cases.push('}');
        cases
    } else {
        init_alternative(plan.init.ty, "initialized", plan, representation)
    }
}

fn init_alternative(
    member: Type,
    value: &str,
    plan: &GenServerStartPlan,
    representation: Representation<'_>,
) -> String {
    let shapes = representation.shapes;
    let complete = shapes.convert(value, member, plan.init.ty);
    let invalid = shapes.convert(
        &format!("crate::ExnShared::new((\"bad_return_value\", {complete}))"),
        plan.bad_return,
        representation.actor_exit,
    );
    let invalid = format!("gen_server::Init::Reject(ActorExitReason({invalid}))");
    match (member, shapes.get(member)) {
        (Type::Atom(_), _) => {
            format!("match {value} {{ \"ignore\" => gen_server::Init::Ignore, _ => {invalid} }}")
        }
        (_, Some(Shape::Tuple(fields)))
            if matches!(fields.as_slice(), [Type::Atom(_), _, ..]) && fields.len() <= 3 =>
        {
            let rejected = if fields.len() == 2
                && (shapes.may_have_tuple_tag(plan.init.ty, member, "stop")
                    || shapes.may_have_tuple_tag(plan.init.ty, member, "error"))
            {
                let reason = shapes.convert(
                    &format!("{value}.1.clone()"),
                    fields[1],
                    representation.actor_exit,
                );
                format!(
                    "\"stop\" | \"error\" => gen_server::Init::Reject(ActorExitReason({reason})), "
                )
            } else {
                String::new()
            };
            let ready = if let Some(state) = plan.state
                && shapes.may_have_tuple_tag(plan.init.ty, member, "ok")
            {
                let initial_state = shapes.convert(&format!("{value}.1.clone()"), fields[1], state);
                if let Some(&action) = fields.get(2) {
                    let continuation = plan
                        .actions
                        .as_ref()
                        .and_then(|actions| actions.continuation);
                    let next = actions::next(
                        &format!("{value}.2.clone()"),
                        action,
                        continuation,
                        representation,
                    );
                    format!(
                        "\"ok\" => match {next} {{ Some(next) => gen_server::Init::Ready(({initial_state}, next)), None => {invalid} }}, "
                    )
                } else {
                    format!(
                        "\"ok\" => gen_server::Init::Ready(({initial_state}, gen_server::Next::Receive(None))), "
                    )
                }
            } else {
                String::new()
            };
            format!("match {value}.0 {{ {ready}{rejected}_ => {invalid} }}")
        }
        _ => invalid,
    }
}
