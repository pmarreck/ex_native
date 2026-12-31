mod initializer;
use super::{
    Mapping, Representation, actor_exit_reason, application, down_message, emit_protected,
    exit_message, expression, monitor_message_matches, tuple_exit_status,
};
use crate::analysis::{
    ApplicationStateCase, ChildId, ChildRestart, ChildShutdown, FunctionId, SupervisorChild,
    SupervisorPlan, SupervisorStrategy, Type,
};
use crate::emit::{needs_clone, owned};
use crate::shapes::Repr;
use crate::shapes::Shape;
use std::collections::{BTreeMap, BTreeSet};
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
    rust.push_str("{ use actor_runtime::supervisor; ");
    // Evaluate the complete children list and options in the caller before
    // invoking any child_spec/1 callback. Restarts reuse its result.
    for (index, child) in plan
        .children
        .iter()
        .filter(|_| plan.initialize.is_none())
        .enumerate()
    {
        let inputs = child.arguments.inputs();
        for (position, input) in inputs.iter().enumerate() {
            write!(rust, "let _input{index}_{position} = ").unwrap();
            expression(input, indices, rust, line, mappings, representation);
            rust.push_str("; ");
        }
    }
    if let Some(init) = &plan.initialize {
        rust.push_str("let _actor_callback = ");
        super::case::operand(
            &init.argument,
            indices,
            rust,
            line,
            mappings,
            representation,
        );
        rust.push_str("; ");
    }
    rust.push_str("let _name = ");
    if let Some(name) = &plan.name {
        rust.push_str("Some(");
        expression(name, indices, rust, line, mappings, representation);
        rust.push(')');
        // Only Elixir treats a nil option as the absence of a name.
        // Erlang registers the atom in {:local, nil} like any other.
        if !plan.otp_registration {
            rust.push_str(".filter(|&name| name != \"nil\")");
        }
    } else {
        rust.push_str("None");
    }
    rust.push_str("; let _children: Vec<supervisor::ChildSpec<ActorMessage, ActorExitReason, ActorDictionary>> = vec![");
    for (index, child) in plan
        .children
        .iter()
        .filter(|_| plan.initialize.is_none())
        .enumerate()
    {
        emit_child(
            child,
            FactoryKind::Supervisor(index),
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
    let signals = signals(
        plan.exit_message,
        plan.down_message,
        &plan.stops,
        representation,
    );
    write!(rust, "]; let _settings = supervisor::Options {{ strategy: supervisor::Strategy::{strategy}, max_restarts: {}, max_seconds: {} }}; let _signals = {signals}; ", plan.max_restarts, plan.max_seconds).unwrap();

    let success = shapes.convert("crate::ExnShared::new((\"ok\", pid))", plan.success, result);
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
    let failure = shapes.convert(&format!(
            "crate::ExnShared::new((\"error\", crate::ExnShared::new((\"shutdown\", crate::ExnShared::new((\"failed_to_start_child\", id, {reason}))))))"
        ), plan.failure, result);
    let taken = already_started(plan, result, representation);
    let owner = super::unread::or_wildcard("owner", &taken);
    let (timeout, rollback) = timeout_paths(plan, result, representation);
    let mut ignored = String::from("unreachable!()");
    let mut rejected = String::from("unreachable!()");
    rust.push_str("match supervisor::start_link(_actor, _name, ");
    if let Some(init) = &plan.initialize {
        rust.push_str("move |_actor| ");
        representation.begin_actor_callback(rust);
        rust.push_str("match ");
        emit_protected(&init.call, indices, rust, line, mappings, representation);
        let error = actor_exit_reason("error", representation);
        rust.push_str(" { Ok(initialized) => { ");
        if init.ignore {
            ignored = shapes.convert("\"ignore\"", Type::ATOM, result);
        }
        if let Some(ready) = &init.ready {
            if init.ignore {
                let pattern = shapes
                    .pattern_for("initialized", init.call.ty, ready.result)
                    .expect("initializer plan alternative");
                write!(
                    rust,
                    "let {pattern} = initialized else {{return Ok(None)}}; "
                )
                .unwrap();
            }
            initializer::ready(
                plan,
                ready.flags,
                indices,
                rust,
                line,
                mappings,
                representation,
            );
        } else {
            rust.push_str("Ok(None)");
        }
        rejected = shapes.convert(
            "crate::ExnShared::new((\"error\", reason.0))",
            plan.init_failure.expect("init failure"),
            result,
        );
        write!(rust, " }}, Err(error) => Err({error}) }} }})").unwrap();
    } else {
        rust.push_str("move |_| Box::pin(async move { Ok(Some((_children, _settings))) })");
    }
    let [id, reason] = ["id", "reason"].map(|name| {
        if super::unread::or_wildcard(name, &failure) == name {
            name.to_owned()
        } else {
            format!("{name}: _")
        }
    });
    let init_reason = super::unread::or_wildcard("reason", &rejected);
    let pid = super::unread::or_wildcard("pid", &success);
    write!(rust, ", {timeout}, _signals).await? {{ Ok({pid}) => {success}, Err(supervisor::StartFailure::Ignore) => {ignored}, Err(supervisor::StartFailure::Init({init_reason})) => {rejected}, Err(supervisor::StartFailure::Child {{ {id}, {reason} }}) => {failure}, Err(supervisor::StartFailure::Timeout) => {rollback}, Err(supervisor::StartFailure::AlreadyStarted({owner})) => {taken} }} }}").unwrap();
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
    let pid = shapes.convert("pid", success[1], reason[1]);
    let undefined = shapes.convert("\"undefined\"", Type::ATOM, reason[1]);
    shapes.convert(&format!(
            "crate::ExnShared::new((\"error\", crate::ExnShared::new((\"already_started\", match owner {{ Some(pid) => {pid}, None => {undefined} }}))))"
        ), taken, result)
}

pub(super) fn signals(
    exit_type: Type,
    down_type: Type,
    stops: &[crate::analysis::ServerStop],
    representation: Representation<'_>,
) -> String {
    let shapes = representation.shapes;
    let exit = exit_message(exit_type, representation);
    let down = down_message(down_type, representation);
    let message = representation
        .actor_message
        .expect("supervisor contributes exit messages");
    let take_exit = take_exit(message, exit_type, representation);
    let take_stop = super::gen_server::supervisor_stop(stops, representation);
    let Some(Shape::Tuple(fields)) = shapes.get(down_type) else {
        unreachable!("monitor notifications have tuple layouts");
    };
    let matches_down = monitor_message_matches("&message.0", message, fields[1], shapes);
    format!(
        "supervisor::Signals::<ActorMessage, ActorExitReason> {{ exit: {exit}, down: {down}, take_exit: {take_exit}, take_stop: {take_stop}, matches_down: |message, _reference| {matches_down}, is_shutdown: actor_runtime::ShutdownReason::is_shutdown }}"
    )
}

#[derive(Clone, Copy)]
pub(super) enum FactoryKind<'a> {
    Supervisor(usize),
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
        ChildRestart::FromSpec => "_restart",
        ChildRestart::Permanent => "supervisor::Restart::Permanent",
        ChildRestart::Transient => "supervisor::Restart::Transient",
        ChildRestart::Temporary => "supervisor::Restart::Temporary",
    };
    let shutdown = match child.shutdown {
        ChildShutdown::FromSpec { .. } => "_shutdown".to_owned(),
        ChildShutdown::BrutalKill => "supervisor::Shutdown::BrutalKill".to_owned(),
        ChildShutdown::Graceful(time) => format!("supervisor::Shutdown::Graceful({time:?})"),
    };
    rust.push_str("{ ");
    // The arguments that need no clone, such as the names of the target.
    let mut copied = BTreeSet::new();
    let arity = if let Some((list, positions, select_target)) = child.arguments.callback() {
        let FactoryKind::Supervisor(index) = factory else {
            unreachable!("application start/2 takes direct arguments")
        };
        write!(rust, "let _start_arg0 = _input{index}_0; let _arguments = ").unwrap();
        expression(list, indices, rust, line, mappings, representation);
        rust.push_str("; ");
        let dynamic_restart = matches!(child.restart, ChildRestart::FromSpec);
        let dynamic_shutdown = matches!(child.shutdown, ChildShutdown::FromSpec { .. });
        let list_type = if dynamic_restart || dynamic_shutdown || select_target {
            let Some(Shape::Tuple(fields)) = representation.shapes.get(list.ty) else {
                unreachable!("policy and arguments")
            };
            if dynamic_restart {
                rust.push_str(r#"let _restart=match _arguments.0 { "permanent"=>supervisor::Restart::Permanent, "temporary"=>supervisor::Restart::Temporary, "transient"=>supervisor::Restart::Transient, _=>unreachable!("checked restart policy") }; "#);
            }
            if dynamic_shutdown {
                let index = usize::from(dynamic_restart);
                let value = shutdown_value(
                    &owned(
                        &format!("_arguments.{index}"),
                        fields[index],
                        representation,
                    ),
                    fields[index],
                    representation,
                );
                write!(rust, "let _shutdown = {value}; ").unwrap();
            }
            let position = fields.len() - 1;
            if select_target {
                let mfa = position - 2;
                for field in 0..2 {
                    let slot = positions.len() + field;
                    let selector = mfa + field;
                    if !needs_clone(fields[selector], representation) {
                        copied.insert(slot);
                    }
                    write!(rust, "let _child_arg{slot} = _arguments.{selector}; ").unwrap();
                }
            }
            write!(rust, "let _arguments = &_arguments.{position}; ").unwrap();
            fields[position]
        } else {
            list.ty
        };
        // A literal list has a fixed length. Even an empty list above
        // must execute child_spec/1 once before creating the factory.
        if !positions.is_empty() {
            let shapes = representation.shapes;
            let element = shapes
                .list_element(list_type)
                .flatten()
                .expect("nonempty literal argument list");
            write!(rust,"let (_items, _) = _arguments.match_prefix::<{}>(true).expect(\"child_spec arity\"); ",positions.len()).unwrap();
            for (position, &ty) in positions.iter().enumerate() {
                let value = owned(&format!("*_items[{position}]"), element, representation);
                let value = if shapes.same_repr(element, ty) {
                    value
                } else {
                    let narrow = super::tail::narrow_result(element, ty, shapes);
                    format!("{{ let _result = {value}; {narrow} }}")
                };
                write!(rust, "let _child_arg{position} = {value}; ").unwrap();
                if !needs_clone(ty, representation) {
                    copied.insert(position);
                }
            }
        }
        positions.len() + if select_target { 2 } else { 0 }
    } else {
        for (position, arg) in child.arguments.inputs().iter().enumerate() {
            write!(rust, "let _child_arg{position} = ").unwrap();
            match factory {
                FactoryKind::Supervisor(index) => write!(rust, "_input{index}_{position}").unwrap(),
                FactoryKind::Application(_) => {
                    expression(arg, indices, rust, line, mappings, representation)
                }
            }
            rust.push_str("; ");
            if !needs_clone(arg.ty, representation) {
                copied.insert(position);
            }
        }
        let arity = child.arguments.inputs().len();
        if child.arguments.returned_targets() {
            write!(
                rust,
                "let _child_arg{arity} = start.0; let _child_arg{} = start.1; ",
                arity + 1
            )
            .unwrap();
            arity + 2
        } else {
            arity
        }
    };
    let id = match &child.id {
        ChildId::Static(name) => format!("{name:?}"),
        ChildId::Returned => "_child_id".to_owned(),
    };
    write!(rust, "supervisor::ChildSpec {{ id: {id}, restart: {restart}, shutdown: {shutdown}, start: Box::new(move |_actor| {{ ").unwrap();
    for index in 0..arity {
        let clone = if copied.contains(&index) {
            ""
        } else {
            ".clone()"
        };
        write!(rust, "let _start_arg{index} = _child_arg{index}{clone}; ").unwrap();
    }
    representation.begin_actor_callback(rust);
    if let FactoryKind::Application(states) = factory {
        application::emit_shutdown(states, indices, rust, line, mappings, representation);
    }
    rust.push_str("match ");
    emit_protected(&child.start, indices, rust, line, mappings, representation);
    let mut decoded = startup_result("_value", child.start.ty, factory, representation);
    let raised = actor_exit_reason("_error", representation);
    let error = match factory {
        FactoryKind::Supervisor(_) => raised,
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
    if shapes.same_repr(actual, expected) {
        return value.into();
    }
    let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(actual) else {
        unreachable!("supervisor start errors are a subset of actor exit reasons");
    };
    let allowed = shapes.alternatives(&expected);
    let fallback = shapes.convert("\"error\"", Type::ATOM, expected);
    let mut branches = format!("match {value} {{ ");
    for (index, &ty) in members.iter().enumerate() {
        let branch = if shapes.contains_repr(allowed, ty) {
            shapes.convert("member", ty, expected)
        } else {
            fallback.clone()
        };
        branches.push_str(&super::layout::variant_arm(id, index, &branch));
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
    match shapes.layout(ty) {
        (Repr::Atom, _) => {
            format!("if {value} == \"ignore\" {{ Ok(None) }} else {{ {invalid} }}")
        }
        (Repr::Shape(id), Some(Shape::Union(members))) => {
            let mut branches = format!("match {value} {{ ");
            for (index, &ty) in members.iter().enumerate() {
                let member = startup_result("member", ty, factory, representation);
                branches.push_str(&super::layout::variant_arm(id, index, &member));
            }
            branches.push('}');
            branches
        }
        (_, Some(Shape::Tuple(fields)))
            if matches!(shapes.get(fields[1]), Some(Shape::ActorPid)) =>
        {
            let started = match factory {
                FactoryKind::Supervisor(_) => format!("{value}.1"),
                FactoryKind::Application(states) => {
                    application::started_tree(value, fields.get(2).copied(), states, representation)
                }
            };
            format!("if {value}.0 == \"ok\" {{ Ok(Some({started})) }} else {{ {invalid} }}")
        }
        (_, Some(Shape::Tuple(fields))) => {
            let reason = shapes.convert(
                &owned(&format!("{value}.1"), fields[1], representation),
                fields[1],
                representation.actor_exit,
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
    let reason = shapes.convert(
        &owned("signal.2", fields[2], representation),
        fields[2],
        representation.actor_exit,
    );
    let decode = format!(
        "if signal.0 == \"EXIT\" {{ Some((signal.1, ActorExitReason({reason}))) }} else {{ None }}"
    );
    if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(message) {
        let index = members
            .iter()
            .position(|ty| shapes.same_repr(*ty, exit))
            .expect("exit message layout");
        format!(
            "|message| match &message.0 {{ Shape{id}::V{index}(signal) => {decode}, _ => None }}"
        )
    } else {
        format!("|message| {{ let signal = &message.0; {decode} }}")
    }
}

pub(super) fn is_shutdown(value: &str, ty: Type, representation: Representation<'_>) -> String {
    match representation.shapes.layout(ty) {
        (Repr::Atom, _) => format!("matches!(*({value}), \"normal\" | \"shutdown\")"),
        (Repr::Shape(id), Some(Shape::Union(members))) => {
            let mut branches = format!("match {value} {{ ");
            for (index, &ty) in members.iter().enumerate() {
                let member = is_shutdown("member", ty, representation);
                branches.push_str(&super::layout::variant_arm(id, index, &member));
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

// Each branch is checked at the specification site. Preserve the
// difference between killing immediately and delivering a shutdown exit.
fn shutdown_value(value: &str, ty: Type, repr: Representation<'_>) -> String {
    match repr.shapes.layout(ty) {
        (Repr::Integer, _) if repr.bigint => format!(
            "supervisor::Shutdown::Graceful(Some(match {value} {{ Integer::Small(n) => n as u64, Integer::Big(_) => unreachable!(\"checked shutdown literal\") }}))"
        ),
        (Repr::Integer, _) => format!("supervisor::Shutdown::Graceful(Some({value} as u64))"),
        (Repr::Atom, _) => format!(
            r#"match {value} {{ "infinity"=>supervisor::Shutdown::Graceful(None),"brutal_kill"=>supervisor::Shutdown::BrutalKill,_=>unreachable!("checked shutdown policy") }}"#
        ),
        (Repr::Shape(id), Some(Shape::Union(members))) => {
            let mut code = format!("match {value} {{ ");
            for (index, &member) in members.iter().enumerate() {
                let policy = shutdown_value("_policy", member, repr);
                write!(code, "Shape{id}::V{index}(_policy)=>{policy}, ").unwrap();
            }
            code.push('}');
            code
        }
        _ => unreachable!("checked supervisor shutdown"),
    }
}

// OTP 28.5.0.8, stdlib 7.3.0.3. The supervised-wide fixture checks
// the source location against the pinned compiler.
// The first OTP frame identifies the receive in supervisor:shutdown/1.
// Construct it in the same representation as other monitored errors.
fn timeout_paths(
    plan: &SupervisorPlan,
    result: Type,
    repr: Representation<'_>,
) -> (String, String) {
    let Some(t) = &plan.timeout else {
        return (
            "|| unreachable!(\"bounded supervisor shutdown\")".into(),
            "unreachable!(\"bounded supervisor rollback\")".into(),
        );
    };
    let reason = super::otp_frame::failure(
        "timeout_value",
        ("supervisor", "shutdown", 1, 1568),
        (t.file, t.location),
        repr,
    );
    let exit = repr.shapes.convert(&reason, t.reason, repr.actor_exit);
    let rollback = repr.shapes.convert(
        &format!("crate::ExnShared::new((\"error\", {reason}))"),
        t.result,
        result,
    );
    (format!("|| ActorExitReason({exit})"), rollback)
}
