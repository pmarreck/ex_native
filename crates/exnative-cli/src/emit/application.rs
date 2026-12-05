use super::{Mapping, Representation, coerce, expression, supervisor};
use crate::analysis::{ApplicationMode, ApplicationPlan, FunctionId, Type};
use crate::shapes::Shape;
use std::collections::BTreeMap;
use std::fmt::Write;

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
        write!(
            rust,
            "application::Spec {{ app: {:?}, load_before: &{load_before:?}, tree: ",
            app.app
        )
        .unwrap();
        if let Some(callback) = &app.callback {
            rust.push_str("Some(");
            supervisor::emit_child(
                &callback.tree,
                supervisor::FactoryKind::Application,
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
    let signals = supervisor::signals(plan.exit_message, plan.down_message, representation);
    let mode = match plan.mode {
        ApplicationMode::Temporary => "Temporary",
        ApplicationMode::Transient => "Transient",
        ApplicationMode::Permanent => "Permanent",
    };
    let success = coerce(
        "crate::ExnShared::new((\"ok\", List::from_values(started.into_iter())))",
        plan.success,
        result,
        shapes,
    );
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
    write!(rust, "]; match NATIVE_APPLICATIONS.ensure_started(_actor, _specs, actor_runtime::ApplicationMode::{mode}, {signals}, {prepare}{controller}).await? {{ Ok(started) => {success}, Err(failure) => match failure.app {{ ").unwrap();
    let Some(Shape::Tuple(failure)) = shapes.get(plan.failure) else {
        unreachable!()
    };
    let Some(Shape::Tuple(application)) = shapes.get(failure[1]) else {
        unreachable!()
    };
    let Some(Shape::Tuple(failed)) = shapes.get(application[1]) else {
        unreachable!()
    };
    let Some(Shape::Tuple(mfa)) = shapes.get(failed[1]) else {
        unreachable!()
    };
    let element = shapes
        .list_element(mfa[2])
        .flatten()
        .expect("nonempty callback argument list");
    let raw = supervisor::startup_error_reason(
        "failure.error.reason.0",
        plan.start_reason,
        representation,
    );
    let exited = coerce(
        "crate::ExnShared::new((\"EXIT\", _reason))",
        plan.exited,
        failed[0],
        shapes,
    );
    let rejected = coerce("_reason", plan.start_reason, failed[0], shapes);
    let reason = format!(
        "{{ let _reason = {raw}; if failure.error.exited {{ {exited} }} else {{ {rejected} }} }}"
    );
    let error = coerce(
        &format!(
            "crate::ExnShared::new((\"error\", crate::ExnShared::new((failure.app, crate::ExnShared::new(({reason}, _mfa))))))"
        ),
        plan.failure,
        result,
        shapes,
    );
    let normal = coerce("\"normal\"", Type::Atom, element, shapes);
    for app in &plan.applications {
        let Some(callback) = &app.callback else {
            continue;
        };
        let argument = &callback.tree.arguments[1];
        write!(rust, "{:?} => {{ let _value = ", app.app).unwrap();
        expression(argument, indices, rust, line, mappings, representation);
        let value = coerce("_value", argument.ty, element, shapes);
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
