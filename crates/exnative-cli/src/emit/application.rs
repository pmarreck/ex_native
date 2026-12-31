use super::{Mapping, Representation, caught_value, emit_protected, expression, supervisor};
use crate::analysis::{
    ApplicationMode, ApplicationPlan, ApplicationStateCase, FunctionId, Type, TypedExpr,
};
use crate::shapes::Shape;
use std::collections::BTreeMap;
use std::fmt::Write;

pub(super) fn process_owner<'a>(
    pid: Option<&'a TypedExpr>,
    (found, result): (Type, Type),
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    rust.push_str("match _actor.process_application(");
    if let Some(pid) = pid {
        expression(pid, indices, rust, line, mappings, representation);
    } else {
        rust.push_str("_actor.pid()");
    }
    let success =
        representation
            .shapes
            .convert("crate::ExnShared::new((\"ok\", app))", found, result);
    let missing = representation
        .shapes
        .convert("\"undefined\"", Type::ATOM, result);
    write!(rust, ") {{ Some(app) => {success}, None => {missing} }}").unwrap();
}

pub(super) fn stop(
    app: &str,
    not_started: Type,
    result: Type,
    rust: &mut String,
    representation: Representation<'_>,
) {
    let success = representation.shapes.convert("\"ok\"", Type::ATOM, result);
    let failure = representation.shapes.convert(
        &format!(
            "crate::ExnShared::new((\"error\", crate::ExnShared::new((\"not_started\", {app:?}))))"
        ),
        not_started,
        result,
    );
    let controller = if representation.environment_controller {
        ", &APPLICATION_ENVIRONMENT_CONTROLLER"
    } else {
        ""
    };
    write!(rust, "if NATIVE_APPLICATIONS.stop(_actor, {app:?}{controller}).await? {{ {success} }} else {{ {failure} }}").unwrap();
}

pub(super) fn start<'a>(
    plan: &'a ApplicationPlan,
    result: Type,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let shapes = representation.shapes;
    rust.push_str("{ use actor_runtime::{application, supervisor}; let _specs = vec![");
    for app in &plan.applications {
        let load_before = if representation.application_lifecycle {
            app.load_before.as_slice()
        } else {
            &[]
        };
        let required_running = &app.required_running;
        write!(
            rust,
            "application::Spec {{ app: {:?}, load_before: &{load_before:?}, required_running: &{required_running:?}, tree: ",
            app.app
        )
        .unwrap();
        if let Some(callback) = &app.callback {
            rust.push_str("Some(");
            supervisor::emit_child(
                &callback.tree,
                supervisor::FactoryKind::Application(&callback.shutdown),
                indices,
                rust,
                line,
                mappings,
                representation,
            );
            rust.push(')');
        } else {
            rust.push_str("None");
        }
        rust.push_str(" }, ");
    }
    let signals = supervisor::signals(plan.exit_message, plan.down_message, &[], representation);
    let mode = match plan.mode {
        ApplicationMode::Temporary => "Temporary",
        ApplicationMode::Transient => "Transient",
        ApplicationMode::Permanent => "Permanent",
    };
    let (started, success, dependency, missing_dependency) = if let Some(status) = plan.start_status
    {
        let ready = shapes.convert("\"ok\"", Type::ATOM, result);
        let (started, success) = if let Some(app) = &plan.already_started {
            let taken = startup_status(
                "already_started",
                &format!("{app:?}"),
                status,
                result,
                representation,
            );
            (
                "started",
                format!("if started.is_empty() {{ {taken} }} else {{ {ready} }}"),
            )
        } else {
            ("_", ready)
        };
        let missing = startup_status("not_started", "dependency", status, result, representation);
        (started, success, "dependency", missing)
    } else {
        let ready = shapes.convert(
            "crate::ExnShared::new((\"ok\", List::from_values(started.into_iter())))",
            plan.success,
            result,
        );
        (
            "started",
            ready,
            "_",
            "unreachable!(\"startup resolves all required dependencies\")".into(),
        )
    };
    let prepare = if representation.application_lifecycle {
        "exn_app_prepare"
    } else {
        "|_| Ok(())"
    };
    let controller = if representation.environment_controller {
        ", &APPLICATION_ENVIRONMENT_CONTROLLER"
    } else {
        ""
    };
    write!(rust, "]; match NATIVE_APPLICATIONS.ensure_started(_actor, _specs, actor_runtime::ApplicationMode::{mode}, {}, {signals}, {prepare}{controller}).await? {{ Ok({started}) => {success}, Err(application::StartFailure::MissingDependency({dependency})) => {missing_dependency}, ", plan.concurrent).unwrap();
    if plan.applications.iter().all(|app| app.callback.is_none()) {
        rust.push_str("Err(application::StartFailure::Callback { .. }) => unreachable!(\"only callback applications can report startup failure\"), } }");
        return;
    }
    rust.push_str("Err(application::StartFailure::Callback { app, error }) => match app { ");

    let Some(Shape::Tuple(failed)) = shapes.get(plan.callback_error) else {
        unreachable!()
    };
    let Some(Shape::Tuple(mfa)) = shapes.get(failed[1]) else {
        unreachable!()
    };
    let element = shapes
        .list_element(mfa[2])
        .flatten()
        .expect("nonempty callback argument list");
    let raw = supervisor::startup_error_reason("error.reason.0", plan.start_reason, representation);
    let exited = shapes.convert(
        "crate::ExnShared::new((\"EXIT\", _reason))",
        plan.exited,
        failed[0],
    );
    let rejected = shapes.convert("_reason", plan.start_reason, failed[0]);
    let reason =
        format!("{{ let _reason = {raw}; if error.exited {{ {exited} }} else {{ {rejected} }} }}");
    let callback = format!("crate::ExnShared::new(({reason}, _mfa))");
    let failure = if plan.start_status.is_some() {
        callback
    } else {
        format!("crate::ExnShared::new((app, {callback}))")
    };
    let error = shapes.convert(
        &format!("crate::ExnShared::new((\"error\", {failure}))"),
        plan.failure,
        result,
    );
    let normal = shapes.convert("\"normal\"", Type::ATOM, element);
    for app in &plan.applications {
        let Some(callback) = &app.callback else {
            continue;
        };
        let argument = &callback.tree.arguments.inputs()[1];
        write!(rust, "{:?} => {{ let _value = ", app.app).unwrap();
        expression(argument, indices, rust, line, mappings, representation);
        let value = shapes.convert("_value", argument.ty, element);
        let module = if callback
            .module
            .starts_with(|ch: char| ch.is_ascii_uppercase())
        {
            format!("Elixir.{}", callback.module)
        } else {
            callback.module.clone()
        };
        write!(rust, "; let _mfa = crate::ExnShared::new(({module:?}, \"start\", List::from_array([{normal}, {value}]))); {error} }}, ").unwrap();
    }
    rust.push_str(
        "_ => unreachable!(\"only callback applications can report startup failure\"), } } }",
    );
}

fn startup_status(
    tag: &str,
    app: &str,
    status: Type,
    result: Type,
    representation: Representation<'_>,
) -> String {
    representation.shapes.convert(
        &format!("crate::ExnShared::new((\"error\", crate::ExnShared::new(({tag:?}, {app}))))"),
        status,
        result,
    )
}

pub(super) fn emit_shutdown<'a>(
    states: &'a [ApplicationStateCase],
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let shapes = representation.shapes;
    for (index, state) in states.iter().enumerate() {
        let ty = representation.rust_type(state.state);
        write!(rust, "let _prepare_shutdown{index} = |_state: {ty}| -> application::Prepare<ActorMessage, ActorExitReason, ActorDictionary> {{ Box::new(move |_actor| ").unwrap();
        representation.begin_actor_callback(rust);
        if let Some(prepare) = &state.prepare {
            rust.push_str("let _start_arg0 = _state.clone(); let _prepared = match ");
            emit_protected(prepare, indices, rust, line, mappings, representation);
            let success = shapes.convert("new_state", prepare.ty, state.prepared);
            let fallback = shapes.convert("_state", state.state, state.prepared);
            if let Some(thrown) = state.thrown {
                let projection = caught_value(thrown, representation);
                let projected = shapes.convert("thrown", thrown, state.prepared);
                let result = representation.rust_type(state.prepared);
                write!(rust, " {{ Ok(new_state) => {success}, Err(_try_error) => (|| -> Result<{result}, RuntimeError> {{ if let RuntimeError::Thrown(TransferReason(_reason)) = _try_error.source_error() {{ let thrown = {projection}; Ok({projected}) }} else {{ Err(_try_error) }} }})().unwrap_or_else(|_| {fallback}) }}; ").unwrap();
            } else {
                write!(
                    rust,
                    " {{ Ok(new_state) => {success}, Err(_) => {fallback} }}; "
                )
                .unwrap();
            }
        } else {
            rust.push_str("let _prepared = _state; ");
        }
        if let Some(stop) = &state.stop {
            rust.push_str("let _stop: application::Stop<ActorMessage, ActorExitReason, ActorDictionary> = Box::new(move |_actor| ");
            representation.begin_actor_callback(rust);
            rust.push_str("let _start_arg0 = _prepared; let _ = ");
            emit_protected(stop, indices, rust, line, mappings, representation);
            rust.push_str("; })); Some(_stop)");
        } else {
            rust.push_str("None");
        }
        rust.push_str(" })) }; ");
    }
}

pub(super) fn started_tree(
    value: &str,
    state: Option<Type>,
    states: &[ApplicationStateCase],
    representation: Representation<'_>,
) -> String {
    let prepare = match states.iter().position(|case| {
        case.initial.map(|ty| representation.shapes.repr(ty))
            == state.map(|ty| representation.shapes.repr(ty))
    }) {
        Some(index) => {
            let input = match state {
                Some(ty) if super::needs_clone(ty, representation) => format!("{value}.2.clone()"),
                Some(_) => format!("{value}.2"),
                None => "List::from_array([])".into(),
            };
            format!("Some(_prepare_shutdown{index}({input}))")
        }
        None => "None".into(),
    };
    format!("application::Started {{ root: {value}.1, prepare: {prepare} }}")
}
