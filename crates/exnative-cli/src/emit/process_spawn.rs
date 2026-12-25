use super::{
    Representation, Shape, Type, down_message_value, exit_message, process_monitor, references,
};
use crate::analysis::ActorSpawnSettings;
use crate::emit::owned;

pub(super) fn options(settings: &ActorSpawnSettings, rep: Representation<'_>) -> String {
    let Some(Shape::Tuple(fields)) = rep.shapes.get(settings.down) else {
        unreachable!("spawn monitor notifications have tuple layouts");
    };
    let tag = fields[0];
    let position = settings.options_position;
    let parsed = references::variants(
        "_options",
        settings.option_list.ty,
        "_variant",
        rep.shapes,
        |value, ty| match rep.shapes.list_element(ty) {
            Some(Some(item)) => {
                let step = option("_style", item, tag, position, rep);
                format!(
                    "{{ let mut settings = (false, None); for _style in {value}.iter() {{ {step}; }} settings }}"
                )
            }
            Some(None) => "(false, None)".into(),
            None => {
                let reason = if matches!(
                    rep.shapes.get(ty),
                    Some(Shape::ImproperCons { .. } | Shape::ImproperList { .. })
                ) {
                    "not a proper list"
                } else {
                    "not a list"
                };
                argument_error(position, reason)
            }
        },
    );
    let tag_type = rep.rust_type(tag);
    format!(
        "{{ let settings: (bool, Option<(Option<actor_runtime::MonitorAliasMode>, bool, {tag_type})>) = {parsed};
            settings }}"
    )
}

fn option(value: &str, ty: Type, tag: Type, position: usize, rep: Representation<'_>) -> String {
    let invalid = argument_error(position, "invalid spawn option");
    let unsupported = r#"return Err(RuntimeError::UnsupportedActorOption("spawn option requires unsupported scheduler or heap settings"))"#;
    references::variants(value, ty, "_style_variant", rep.shapes, |value, ty| {
        if ty.is_atom() {
            let default = rep.shapes.convert("\"DOWN\"", Type::ATOM, tag);
            return format!(
                "match *{value} {{
                \"link\" => settings.0 = true,
                \"monitor\" => settings.1 = Some((None, false, {default})),
                _ => {invalid},
            }}"
            );
        }
        if let Some(Shape::Tuple(fields)) = rep.shapes.get(ty)
            && let [key, argument] = fields.as_slice()
        {
            let key =
                rep.project_operand(&owned(&format!("{value}.0"), *key, rep), *key, Type::ATOM);
            let monitor = process_monitor::options_in(
                &owned(&format!("{value}.1"), *argument, rep),
                *argument,
                tag,
                process_monitor::OptionContext::Spawn(position),
                rep,
            );
            let atom = rep.project_operand(
                &owned(&format!("{value}.1"), *argument, rep),
                *argument,
                Type::ATOM,
            );
            return format!("match {key} {{
                Some(\"monitor\") => settings.1 = Some({monitor}),
                Some(\"priority\") => match {atom} {{
                    Some(\"normal\") => (),
                    Some(\"low\" | \"high\" | \"max\") => {unsupported},
                    _ => {invalid},
                }},
                Some(\"min_heap_size\" | \"min_bin_vheap_size\" | \"max_heap_size\" | \"fullsweep_after\" | \"message_queue_data\") =>
                    {unsupported},
                _ => {invalid},
            }}");
        }
        invalid.clone()
    })
}

pub(super) fn finish(
    settings: &ActorSpawnSettings,
    result: Type,
    rep: Representation<'_>,
) -> String {
    let exit = exit_message(settings.exit, rep);
    let down = down_message_value(
        "_tag",
        "_pid.expect(\"spawned monitor subject\")",
        settings.down,
        rep,
    );
    let pid = || rep.shapes.convert("_child", settings.pid, result);
    let monitor = || {
        rep.shapes.convert(
            "crate::ExnShared::new((_child, _reference))",
            settings.monitored,
            result,
        )
    };
    let value = match settings.monitor {
        Some(false) => pid(),
        Some(true) => format!(
            "let _reference = _reference.expect(\"monitored spawn result\"); {}",
            monitor()
        ),
        None => format!(
            "match _reference {{ Some(_reference) => {}, None => {} }}",
            monitor(),
            pid()
        ),
    };
    format!(
        ", _link_enabled.then_some({exit}),
           _monitor_settings.map(|(_alias, _priority, _tag)| actor_runtime::SpawnMonitor {{
               alias: _alias,
               priority: _priority,
               notify: move |reference: actor_runtime::ActorReference, _pid: Option<actor_runtime::ActorId>, reason: ActorExitReason| {down},
           }}))?;
         {value} }}"
    )
}

fn argument_error(position: usize, reason: &str) -> String {
    let argument = if position == 2 { "2nd" } else { "4th" };
    let details = format!("  * {argument} argument: {reason}\n");
    format!("return Err(RuntimeError::BifArgument({details:?}))")
}

// Arguments are already evaluated. Inspect their shape without moving the
// list, which the child still needs when dispatching the entry function.
pub(super) fn argument_count(ty: Type, rep: Representation<'_>) -> String {
    references::variants(
        "&_actor_callback",
        ty,
        "_arguments",
        rep.shapes,
        |list, ty| {
            if rep.shapes.list_element(ty).is_some() {
                format!("({list}).len()")
            } else if matches!(
                rep.shapes.get(ty),
                Some(Shape::ImproperCons { .. } | Shape::ImproperList { .. })
            ) {
                r#"return Err(RuntimeError::BifArgument("  * 3rd argument: not a proper list\n"))"#
                    .into()
            } else {
                r#"return Err(RuntimeError::BifArgument("  * 3rd argument: not a list\n"))"#.into()
            }
        },
    )
}
