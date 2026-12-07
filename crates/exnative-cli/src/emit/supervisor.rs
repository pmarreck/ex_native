use super::{
    Mapping, Representation, actor_exit_reason, application, coerce, down_message, emit_protected,
    exit_message, expression, monitor_message_matches, tuple_exit_status,
};
use crate::analysis::{
    ApplicationStateCase, ChildRestart, ChildShutdown, FunctionId, SupervisorChild, SupervisorPlan,
    SupervisorStrategy, Type,
};
use crate::shapes::Shape;
use std::collections::BTreeMap;
use std::fmt::Write;

pub(super) fn start<'a>(
    plan: &'a SupervisorPlan,
    result: Type,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let shapes = representation.shapes;
    rust.push_str("{ use actor_runtime::supervisor; let _children: Vec<supervisor::ChildSpec<ActorMessage, ActorExitReason, ActorDictionary>> = vec![");
    for child in &plan.children {
        emit_child(
            child,
            FactoryKind::Supervisor,
            indices,
            rust,
            line,
            mappings,
            representation,
        );
        rust.push_str(", ");
    }
    let strategy = match plan.strategy {
        SupervisorStrategy::OneForOne => "OneForOne",
        SupervisorStrategy::OneForAll => "OneForAll",
        SupervisorStrategy::RestForOne => "RestForOne",
    };
    let signals = signals(plan.exit_message, plan.down_message, representation);
    rust.push_str("]; let _name = ");
    if let Some(name) = &plan.name {
        rust.push_str("Some(");
        expression(name, indices, rust, line, mappings, representation);
        rust.push(')');
    } else {
        rust.push_str("None");
    }
    write!(rust, "; let _settings = supervisor::Options {{ name: _name, strategy: supervisor::Strategy::{strategy}, max_restarts: {}, max_seconds: {} }}; let _signals = {signals}; ", plan.max_restarts, plan.max_seconds).unwrap();

    let success = coerce(
        "crate::ExnShared::new((\"ok\", pid))",
        plan.success,
        result,
        shapes,
    );
    let Some(Shape::Tuple(failure)) = shapes.get(plan.failure) else {
        unreachable!()
    };
    let Some(Shape::Tuple(shutdown)) = shapes.get(failure[1]) else {
        unreachable!()
    };
    let Some(Shape::Tuple(detail)) = shapes.get(shutdown[1]) else {
        unreachable!()
    };
    let reason = startup_error_reason("reason.0", detail[2], representation);
    let failure = coerce(
        &format!(
            "crate::ExnShared::new((\"error\", crate::ExnShared::new((\"shutdown\", crate::ExnShared::new((\"failed_to_start_child\", id, {reason}))))))"
        ),
        plan.failure,
        result,
        shapes,
    );
    let taken = already_started(plan, result, representation);
    write!(rust, "match supervisor::start_link(_actor, _children, _settings, _signals).await? {{ Ok(pid) => {success}, Err(supervisor::StartFailure::Child {{ id, reason }}) => {failure}, Err(supervisor::StartFailure::AlreadyStarted(owner)) => {taken} }} }}").unwrap();
}

fn already_started(
    plan: &SupervisorPlan,
    result: Type,
    representation: Representation<'_>,
) -> String {
    let Some(taken) = plan.already_started else {
        return "unreachable!(\"unnamed supervisors have no registration conflict\")".into();
    };
    let shapes = representation.shapes;
    let Some(Shape::Tuple(fields)) = shapes.get(taken) else {
        unreachable!()
    };
    let Some(Shape::Tuple(reason)) = shapes.get(fields[1]) else {
        unreachable!()
    };
    let Some(Shape::Tuple(success)) = shapes.get(plan.success) else {
        unreachable!()
    };
    let pid = coerce("pid", success[1], reason[1], shapes);
    let undefined = coerce("\"undefined\"", Type::ATOM, reason[1], shapes);
    coerce(
        &format!(
            "crate::ExnShared::new((\"error\", crate::ExnShared::new((\"already_started\", match owner {{ Some(pid) => {pid}, None => {undefined} }}))))"
        ),
        taken,
        result,
        shapes,
    )
}

pub(super) fn signals(
    exit_type: Type,
    down_type: Type,
    representation: Representation<'_>,
) -> String {
    let shapes = representation.shapes;
    let exit = exit_message(exit_type, representation);
    let down = down_message(down_type, representation);
    let message = representation
        .actor_message
        .expect("supervisor contributes exit messages");
    let take_exit = take_exit(message, exit_type, representation);
    let Some(Shape::Tuple(fields)) = shapes.get(down_type) else {
        unreachable!("monitor notifications have tuple layouts");
    };
    let matches_down = monitor_message_matches("&message.0", message, fields[1], shapes);
    let is_shutdown = is_shutdown("&reason.0", representation.actor_exit, representation);
    format!(
        "supervisor::Signals::<ActorMessage, ActorExitReason> {{ exit: {exit}, down: {down}, take_exit: {take_exit}, matches_down: |message, _reference| {matches_down}, is_shutdown: |reason| {is_shutdown} }}"
    )
}

#[derive(Clone, Copy)]
pub(super) enum FactoryKind<'a> {
    Supervisor,
    Application(&'a [ApplicationStateCase]),
}

pub(super) fn emit_child<'a>(
    child: &'a SupervisorChild,
    factory: FactoryKind<'a>,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let restart = match child.restart {
        ChildRestart::Permanent => "Permanent",
        ChildRestart::Transient => "Transient",
        ChildRestart::Temporary => "Temporary",
    };
    let shutdown = match child.shutdown {
        ChildShutdown::BrutalKill => "supervisor::Shutdown::BrutalKill".to_owned(),
        ChildShutdown::Graceful(time) => format!("supervisor::Shutdown::Graceful({time:?})"),
    };
    rust.push_str("{ ");
    for (index, arg) in child.arguments.iter().enumerate() {
        write!(rust, "let _child_arg{index} = ").unwrap();
        expression(arg, indices, rust, line, mappings, representation);
        rust.push_str("; ");
    }
    write!(rust, "supervisor::ChildSpec {{ id: {:?}, restart: supervisor::Restart::{restart}, shutdown: {shutdown}, start: Box::new(move |_actor| {{ ", child.id).unwrap();
    for index in 0..child.arguments.len() {
        write!(rust, "let _start_arg{index} = _child_arg{index}.clone(); ").unwrap();
    }
    rust.push_str("Box::pin(async move { ");
    if let FactoryKind::Application(states) = factory {
        application::emit_shutdown(states, indices, rust, line, mappings, representation);
    }
    rust.push_str("match ");
    emit_protected(&child.start, indices, rust, line, mappings, representation);
    let mut decoded = startup_result("_value", child.start.ty, factory, representation);
    let raised = actor_exit_reason("_error", representation);
    let error = match factory {
        FactoryKind::Supervisor => raised,
        FactoryKind::Application(_) => {
            decoded = format!("({decoded}).map_err(application::StartError::rejected)");
            format!("application::StartError {{ reason: {raised}, exited: true }}")
        }
    };
    write!(
        rust,
        " {{ Ok(_value) => {decoded}, Err(_error) => Err({error}) }} }}) }}) }} }}"
    )
    .unwrap();
}

pub(super) fn startup_error_reason(
    value: &str,
    expected: Type,
    representation: Representation<'_>,
) -> String {
    let shapes = representation.shapes;
    let actual = representation.actor_exit;
    if actual == expected {
        return value.into();
    }
    let (Type::Shape(id), Some(Shape::Union(members))) = (actual, shapes.get(actual)) else {
        unreachable!("supervisor start errors are a subset of actor exit reasons");
    };
    let allowed = shapes.alternatives(&expected);
    let fallback = coerce("\"error\"", Type::ATOM, expected, shapes);
    let mut branches = format!("match {value} {{ ");
    for (index, &ty) in members.iter().enumerate() {
        let branch = if allowed.contains(&ty) {
            coerce("member", ty, expected, shapes)
        } else {
            fallback.clone()
        };
        write!(branches, "Shape{id}::V{index}(member) => {branch}, ").unwrap();
    }
    branches.push('}');
    branches
}

fn startup_result(
    value: &str,
    ty: Type,
    factory: FactoryKind<'_>,
    representation: Representation<'_>,
) -> String {
    let invalid = "Err(<ActorExitReason as actor_runtime::ExitReason>::atom(\"bad_child_start\"))";
    let shapes = representation.shapes;
    match (ty, shapes.get(ty)) {
        (Type::Atom(_), _) => {
            format!("if {value} == \"ignore\" {{ Ok(None) }} else {{ {invalid} }}")
        }
        (Type::Shape(id), Some(Shape::Union(members))) => {
            let mut branches = format!("match {value} {{ ");
            for (index, &ty) in members.iter().enumerate() {
                let member = startup_result("member", ty, factory, representation);
                write!(branches, "Shape{id}::V{index}(member) => {member}, ").unwrap();
            }
            branches.push('}');
            branches
        }
        (_, Some(Shape::Tuple(fields)))
            if matches!(shapes.get(fields[1]), Some(Shape::ActorPid)) =>
        {
            let started = match factory {
                FactoryKind::Supervisor => format!("{value}.1"),
                FactoryKind::Application(states) => {
                    application::started_tree(value, fields.get(2).copied(), states, representation)
                }
            };
            format!("if {value}.0 == \"ok\" {{ Ok(Some({started})) }} else {{ {invalid} }}")
        }
        (_, Some(Shape::Tuple(fields))) => {
            let reason = coerce(
                &format!("{value}.1.clone()"),
                fields[1],
                representation.actor_exit,
                shapes,
            );
            format!(
                "if {value}.0 == \"error\" {{ Err(ActorExitReason({reason})) }} else {{ {invalid} }}"
            )
        }
        _ => unreachable!("validated child startup layout"),
    }
}

fn take_exit(message: Type, exit: Type, representation: Representation<'_>) -> String {
    let shapes = representation.shapes;
    let Some(Shape::Tuple(fields)) = shapes.get(exit) else {
        unreachable!()
    };
    let reason = coerce(
        "signal.2.clone()",
        fields[2],
        representation.actor_exit,
        shapes,
    );
    let decode = format!(
        "if signal.0 == \"EXIT\" {{ Some((signal.1, ActorExitReason({reason}))) }} else {{ None }}"
    );
    if let (Type::Shape(id), Some(Shape::Union(members))) = (message, shapes.get(message)) {
        let index = members
            .iter()
            .position(|ty| *ty == exit)
            .expect("exit message layout");
        format!(
            "|message| match &message.0 {{ Shape{id}::V{index}(signal) => {decode}, _ => None }}"
        )
    } else {
        format!("|message| {{ let signal = &message.0; {decode} }}")
    }
}

fn is_shutdown(value: &str, ty: Type, representation: Representation<'_>) -> String {
    match (ty, representation.shapes.get(ty)) {
        (Type::Atom(_), _) => format!("matches!(*({value}), \"normal\" | \"shutdown\")"),
        (Type::Shape(id), Some(Shape::Union(members))) => {
            let mut branches = format!("match {value} {{ ");
            for (index, &ty) in members.iter().enumerate() {
                let member = is_shutdown("member", ty, representation);
                write!(branches, "Shape{id}::V{index}(member) => {member}, ").unwrap();
            }
            branches.push('}');
            branches
        }
        (_, Some(Shape::Tuple(fields))) if fields.len() == 2 => {
            tuple_exit_status(&format!("&({value}).0"), fields[0], representation, true)
        }
        _ => "false".into(),
    }
}
