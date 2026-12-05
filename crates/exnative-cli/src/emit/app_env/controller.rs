use super::{Mapping, Representation, expression};
use crate::analysis::{EnvironmentCall, EnvironmentOption, ExprKind, FunctionId, Type, TypedExpr};
use crate::emit::{actor_delay, coerce, typed_operand};
use std::collections::BTreeMap;
use std::fmt::Write as _;

pub(in crate::emit) fn controlled<'a>(
    call: &'a EnvironmentCall,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    rust.push_str("{ ");
    for (index, value) in call.arguments.iter().enumerate() {
        write!(rust, "let _env_arg_{index} = ").unwrap();
        expression(value, indices, rust, line, mappings, representation);
        rust.push_str("; ");
        if call.queued && call.failures.is_some() {
            write!(rust, "let _env_job_{index} = _env_arg_{index}.clone(); ").unwrap();
        }
    }
    let timeout = match &call.deadline {
        EnvironmentOption::Literal(None) => "None".into(),
        EnvironmentOption::Literal(Some(ms)) if u32::try_from(*ms).is_err() => {
            rust.push_str("let _env_oversized = true; ");
            "Some(0)".into()
        }
        EnvironmentOption::Literal(Some(ms)) => format!("Some({ms})"),
        EnvironmentOption::Selected(value) => {
            let selected = format!("_env_arg_{}", call.arguments.len());
            write!(rust, "let {selected} = ").unwrap();
            expression(value, indices, rust, line, mappings, representation);
            let parsed = actor_delay(&format!("{selected}.clone()"), value.ty, representation);
            let integer = typed_operand(
                &format!("{selected}.clone()"),
                value.ty,
                Type::Integer,
                representation,
            );
            let nonnegative = if representation.bigint {
                "value.as_big().as_ref() >= &ibig::IBig::from(0)"
            } else {
                "value >= 0"
            };
            write!(rust, "; let (_env_timeout, _env_oversized) = match {parsed} {{ Ok(wait) => (wait, false), Err(_) if ({integer}).is_some_and(|value| {nonnegative}) => (Some(0), true), Err(_) => ").unwrap();
            let failures = call.failures.as_ref().expect("a selected timeout can fail");
            if let Some(raw) = failures.invalid_raw.as_deref() {
                expression(raw, indices, rust, line, mappings, representation);
            } else {
                wait_error(
                    call,
                    "function_clause",
                    indices,
                    rust,
                    line,
                    mappings,
                    representation,
                );
            }
            rust.push_str(" }; ");
            "_env_timeout".into()
        }
    };
    if let Some(value) = &call.persistence {
        rust.push_str("let _env_persistent_value = ");
        expression(value, indices, rust, line, mappings, representation);
        let atom = typed_operand(
            "_env_persistent_value",
            value.ty,
            Type::Atom,
            representation,
        );
        write!(rust, "; let _env_persistent = match {atom} {{ Some(\"true\") => true, Some(\"false\") => false, _ => return Err(RuntimeError::BifArgument(\"invalid application environment persistent option\")), }}; ").unwrap();
    }
    if !call.queued {
        if call.failures.is_some() {
            rust.push_str("let _env_late_arguments = _env_oversized.then(|| (");
            for index in 0..call.arguments.len() {
                write!(rust, "_env_arg_{index}.clone(), ").unwrap();
            }
            rust.push_str(")); ");
        }
        rust.push_str("let _env_value = ");
        expression(&call.action, indices, rust, line, mappings, representation);
        rust.push_str("; ");
        if call.failures.is_some() {
            rust.push_str("if let Some((");
            for index in 0..call.arguments.len() {
                write!(rust, "_env_arg_{index}, ").unwrap();
            }
            rust.push_str(")) = _env_late_arguments ");
            wait_error(
                call,
                "timeout_value",
                indices,
                rust,
                line,
                mappings,
                representation,
            );
        }
        rust.push_str(" _env_value }");
        return;
    }
    if representation.application_start
        && matches!(
            call.action.kind,
            ExprKind::EnvTransition { load: false, .. }
        )
    {
        rust.push_str("let _env_process_live = _actor.process_liveness(); ");
    }
    rust.push_str("let _env_update = move || -> Result<_, RuntimeError> { ");
    if call.failures.is_some() {
        for index in 0..call.arguments.len() {
            write!(rust, "let _env_arg_{index} = _env_job_{index}; ").unwrap();
        }
    }
    rust.push_str("Ok(");
    expression(
        &call.action,
        indices,
        rust,
        line,
        mappings,
        Representation {
            inside_environment_controller: true,
            ..representation
        },
    );
    rust.push_str(") }; ");
    let ordinary =
        format!("APPLICATION_ENVIRONMENT_CONTROLLER.call({timeout}, _env_update).await?");
    if let Some(message) = call
        .failures
        .as_ref()
        .and_then(|failures| failures.late_reply)
    {
        let mailbox = representation
            .actor_message
            .expect("a late reply uses the actor mailbox");
        let packet = coerce(
            r#"crate::ExnShared::new((crate::ExnShared::new(("alias", _env_reference)), reply))"#,
            message,
            mailbox,
            representation.shapes,
        );
        write!(rust, "let _env_reply = if _env_oversized {{ let (_env_reference, _env_post) = _actor.controller_reply_alias()?; let response = APPLICATION_ENVIRONMENT_CONTROLLER.call_with_oversized_timeout(_env_update, move |result| {{ if let Ok(reply) = result {{ _env_post(ActorMessage({packet})); }} }}); if response.is_some() {{ _actor.demonitor(_env_reference); }} response }} else {{ {ordinary} }}; ").unwrap();
    } else {
        write!(rust, "let _env_reply = {ordinary}; ").unwrap();
    }
    if let Some(failures) = &call.failures {
        rust.push_str("match _env_reply { Some(value) => value?, ");
        if failures.invalid_timeout.is_some() {
            rust.push_str("None if _env_oversized => ");
            wait_error(
                call,
                "timeout_value",
                indices,
                rust,
                line,
                mappings,
                representation,
            );
            rust.push_str(", ");
        }
        rust.push_str("None => ");
        if let Some(expired) = &failures.expired {
            failure(
                call,
                expired,
                None,
                indices,
                rust,
                line,
                mappings,
                representation,
            );
        } else {
            rust.push_str("unreachable!(\"controller call has no ordinary deadline\")");
        }
        rust.push_str(" }");
    } else {
        rust.push_str("_env_reply.expect(\"controller call has no deadline\")?");
    }
    rust.push_str(" }");
}

#[allow(clippy::too_many_arguments)]
fn wait_error<'a>(
    call: &'a EnvironmentCall,
    reason: &str,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let plan = call
        .failures
        .as_ref()
        .expect("deadline validation has an error plan");
    let invalid = plan
        .invalid_timeout
        .as_deref()
        .expect("deadline can be invalid");
    failure(
        call,
        invalid,
        Some(reason),
        indices,
        rust,
        line,
        mappings,
        representation,
    );
}

#[allow(clippy::too_many_arguments)]
fn failure<'a>(
    call: &'a EnvironmentCall,
    error: &'a TypedExpr,
    reason: Option<&str>,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let plan = call
        .failures
        .as_ref()
        .expect("a failed call has an error plan");
    write!(rust, "{{ let _env_arg_{} = ", call.arguments.len() + 1).unwrap();
    expression(&plan.command, indices, rust, line, mappings, representation);
    rust.push_str("; ");
    if let Some(reason) = reason {
        write!(
            rust,
            "let _env_arg_{} = {reason:?}; ",
            call.arguments.len() + 2
        )
        .unwrap();
    }
    expression(error, indices, rust, line, mappings, representation);
    rust.push_str(" }");
}
