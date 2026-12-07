use super::{Mapping, Representation, Type, actor_exit_reason, emit_protected};
use crate::analysis::{FunctionId, GenServerStartPlan};
use std::collections::BTreeMap;
use std::fmt::Write;

pub(super) fn emit<'a>(
    plan: &'a GenServerStartPlan,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let Some(callback) = &plan.terminate else {
        rust.push_str("|_, reason, _| Box::pin(async move { reason })");
        return;
    };

    rust.push_str("|_actor, _reason, _server_arg1| Box::pin(async move { let _server_arg0 = _reason.0.clone(); match ");
    emit_protected(callback, indices, rust, line, mappings, representation);
    let failure = actor_exit_reason("error", representation);
    write!(rust, " {{ Ok(_) => _reason, Err(error) => {failure} }} }})").unwrap();
}

pub(super) fn report(
    error: &str,
    state: &str,
    state_type: Type,
    message: Option<(&str, Type)>,
    representation: Representation<'_>,
) -> String {
    let reason = actor_exit_reason(error, representation);
    let state_text =
        crate::emit::case::value_text(&format!("&{state}"), state_type, representation);
    let message = message.map_or_else(
        || "\"internal callback\".to_owned()".into(),
        |(value, ty)| crate::emit::case::value_text(value, ty, representation),
    );
    let name = crate::emit::case::value_text("&name", Type::ATOM, representation);
    format!(
        "{{ let reason = {reason}; gen_server::report(_server_name.map(|name| {name}), reason.inspect(), || {message}, || {state_text}); gen_server::Step::stop(reason, {state}) }}"
    )
}
