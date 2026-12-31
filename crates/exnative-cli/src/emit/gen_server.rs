mod actions;
mod failure;
mod service;
pub(super) use service::system::supervisor_stop;
mod termination;

pub(super) use service::{reply, request};

use super::{Mapping, Representation, actor_exit_reason, emit_protected, exit_message, expression};
use crate::analysis::{FunctionId, GenServerStartPlan, Type};
use crate::emit::owned;
use crate::shapes::Repr;
use crate::shapes::Shape;
use std::collections::BTreeMap;
use std::fmt::Write;

pub(super) fn start<'a>(
    plan: &'a GenServerStartPlan,
    call: &crate::analysis::TypedExpr,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let result = call.ty;
    let shapes = representation.shapes;
    rust.push_str("{ use actor_runtime::gen_server; ");
    // OTP passes the registration before the callback argument. The
    // Elixir options follow it, and name: nil means no registration.
    let emit_name = |rust: &mut String, mappings: &mut Vec<Mapping<'a>>| {
        if plan.options.directory.is_some() {
            rust.push_str("let _directory_key = ");
            expression(
                plan.options.name.as_ref().expect("directory key"),
                indices,
                rust,
                line,
                mappings,
                representation,
            );
            rust.push_str("; let _server_name: Option<&'static str> = None; ");
            return;
        }
        rust.push_str("let _server_name = ");
        if let Some(name) = &plan.options.name {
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
    super::case::operand(
        &plan.argument,
        indices,
        rust,
        line,
        mappings,
        representation,
    );
    rust.push_str("; ");
    // Evaluate both options once in source order. Validation follows
    // evaluation, as it does for an ordinary function call.
    let emit_timeout = |rust: &mut String, mappings: &mut Vec<Mapping<'a>>| {
        if let Some(timeout) = &plan.options.timeout {
            rust.push_str("let _init_delay = ");
            super::case::operand(timeout, indices, rust, line, mappings, representation);
            rust.push_str("; ");
        }
    };
    if plan.options.timeout_first {
        emit_timeout(rust, mappings);
    }
    if !plan.otp {
        emit_name(rust, mappings);
    }
    if !plan.options.timeout_first {
        emit_timeout(rust, mappings);
    }
    // The lookup runs after argument evaluation but before timeout validation.
    // A directory that always exits has no owner value to project.
    if let Some(directory) = &plan.options.directory
        && directory.probe.diverges()
    {
        rust.push_str("let _actor_callback = _directory_key; let _ = ");
        expression(
            &directory.probe,
            indices,
            rust,
            line,
            mappings,
            representation,
        );
        rust.push_str("; unreachable!() }");
        return;
    }
    let timeout = plan.options.timeout.as_ref().map_or_else(
        || "None".to_owned(),
        |expr| {
            format!(
                "{}?",
                super::actor_sourced_delay(
                    &format!(
                        "({})",
                        super::actor_delay("_init_delay", expr.ty, representation)
                    ),
                    call,
                    representation
                )
            )
        },
    );
    let relation = if let Some(message) = plan.down_message {
        let Some(Shape::Tuple(fields)) = shapes.get(message) else {
            unreachable!("a monitored start contributes a DOWN tuple")
        };
        let down = super::down_message(message, representation);
        let matches = super::monitor_message_matches(
            "&message.0",
            representation.actor_message.expect("DOWN message"),
            fields[1],
            shapes,
        );
        format!("gen_server::Relation::Monitored({down}, |message, _reference| {matches})")
    } else if let Some(message) = plan.exit_message {
        format!(
            "gen_server::Relation::Linked({})",
            exit_message(message, representation)
        )
    } else {
        "gen_server::Relation::Unlinked".to_owned()
    };
    let error = actor_exit_reason("error", representation);
    rust.push_str("let _server_parent = _actor.pid(); let _existing = ");
    if let Some(directory) = &plan.options.directory {
        rust.push_str("{ let _actor_callback = _directory_key.clone(); let _probe = ");
        expression(
            &directory.probe,
            indices,
            rust,
            line,
            mappings,
            representation,
        );
        rust.push_str(
            "; (_probe.0 == \"false\").then(|| gen_server::Start::Occupied(_probe.1.clone())) }",
        );
    } else {
        rust.push_str("gen_server::registered(_actor, _server_name)");
    }
    write!(rust, "; match if let Some(start) = _existing {{ start }} else {{ gen_server::start(_actor, _server_name, {relation}, {timeout}, move |_actor| ").unwrap();
    representation.begin_actor_callback(rust);
    if let Some(directory) = &plan.options.directory {
        rust.push_str("{ let _actor_callback = _directory_key.clone(); match ");
        emit_protected(
            &directory.claim,
            indices,
            rust,
            line,
            mappings,
            representation,
        );
        rust.push_str(" { Ok(\"yes\") => (), Ok(_) => { match ");
        emit_protected(
            &directory.probe,
            indices,
            rust,
            line,
            mappings,
            representation,
        );
        write!(rust," {{ Ok(probe) => return gen_server::Init::Occupied(probe.1.clone()), Err(error) => return gen_server::Init::Reject({error}) }} }}, Err(error) => return gen_server::Init::Reject({error}) }} }} ").unwrap();
    }
    rust.push_str("let _outcome = match ");
    termination::Callback::Init.protect(&plan.init, indices, rust, line, mappings, representation);
    catch_return(plan.init.ty, &plan.initialization, rust, representation);
    let initialized = init_result(plan, representation);
    write!(
        rust,
        " {{ Ok(initialized) => {initialized}, Err(error) => gen_server::Init::Reject({error}) }}; "
    )
    .unwrap();
    if let Some(directory) = &plan.options.directory {
        rust.push_str("if !matches!(&_outcome, gen_server::Init::Ready(_)) { let _actor_callback = _directory_key; if let Err(error) = ");
        emit_protected(
            &directory.release,
            indices,
            rust,
            line,
            mappings,
            representation,
        );
        write!(rust, " {{ return gen_server::Init::Reject({error}); }} }} ").unwrap();
    }
    rust.push_str("_outcome }), ");
    service::run(plan, indices, rust, line, mappings, representation);
    rust.push_str(").await? } { ");

    let success = if plan.down_message.is_some() {
        r#"crate::ExnShared::new(("ok", crate::ExnShared::new((pid, _monitor.expect("start monitor")))))"#
    } else {
        r#"crate::ExnShared::new(("ok", pid))"#
    };
    let started = shapes.convert(success, plan.success, result);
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
    let pid = if plan.down_message.is_some() {
        let Some(Shape::Tuple(pair)) = shapes.get(success_fields[1]) else {
            unreachable!("monitored start returns a pair")
        };
        pair[0]
    } else {
        success_fields[1]
    };
    let taken = owner("pid", pid);
    let occupied = if let Some(directory) = &plan.options.directory {
        let Some(Shape::Tuple(fields)) = shapes.get(directory.probe.ty) else {
            unreachable!("directory probe returns availability and owner")
        };
        owner("_occupied", fields[1])
    } else {
        "unreachable!()".to_owned()
    };
    let undefined = owner("\"undefined\"", Type::ATOM);
    write!(rust, "gen_server::Start::Ready(pid, _monitor) => {started}, gen_server::Start::Ignore => {ignored}, gen_server::Start::Reject(reason) => {rejected}, gen_server::Start::Taken(pid) => {taken}, gen_server::Start::UndefinedName => {undefined}, gen_server::Start::Occupied(_occupied) => {occupied} }} }}").unwrap();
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
    if let (Repr::Shape(id), Some(Shape::Union(members))) =
        shapes.layout(plan.initialization.result)
    {
        let mut cases = String::from("match initialized { ");
        for (index, &member) in members.iter().enumerate() {
            let handled = init_alternative(member, "member", plan, representation);
            cases.push_str(&super::layout::variant_arm(id, index, &handled));
        }
        cases.push('}');
        cases
    } else {
        init_alternative(
            plan.initialization.result,
            "initialized",
            plan,
            representation,
        )
    }
}

fn init_alternative(
    member: Type,
    value: &str,
    plan: &GenServerStartPlan,
    representation: Representation<'_>,
) -> String {
    let shapes = representation.shapes;
    let complete = shapes.convert(value, member, plan.initialization.result);
    let invalid = shapes.convert(
        &format!("crate::ExnShared::new((\"bad_return_value\", {complete}))"),
        plan.initialization.bad_return,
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
                && (shapes.may_have_tuple_tag(plan.initialization.result, member, "stop")
                    || shapes.may_have_tuple_tag(plan.initialization.result, member, "error"))
            {
                let reason = shapes.convert(
                    &owned(&format!("{value}.1"), fields[1], representation),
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
                && shapes.may_have_tuple_tag(plan.initialization.result, member, "ok")
            {
                let initial_state = shapes.convert(
                    &super::owned(&format!("{value}.1"), fields[1], representation),
                    fields[1],
                    state,
                );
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

fn catch_return(
    normal: Type,
    outcome: &crate::analysis::ServerOutcome,
    rust: &mut String,
    representation: Representation<'_>,
) {
    let Some(thrown) = outcome.thrown else { return };
    let shapes = representation.shapes;
    let success = shapes.convert("value", normal, outcome.result);
    let projection = super::caught_value(thrown, representation);
    let caught = shapes.convert("value", thrown, outcome.result);
    write!(rust, ".map(|value| {success}).or_else(|_try_error| {{ if let RuntimeError::Thrown(TransferReason(_reason)) = _try_error.source_error() {{ let value = {projection}; Ok({caught}) }} else {{ Err(_try_error) }} }})").unwrap();
}
