use super::{Representation, Shape, Type, down_message_value, references};
use crate::emit::owned;
use crate::shapes::Repr;
use std::fmt::Write;

#[derive(Clone, Copy)]
pub(super) enum OptionContext {
    Monitor,
    Spawn(usize),
}

impl OptionContext {
    fn error(self, reason: &str) -> String {
        let details = match self {
            Self::Monitor => format!("  * 3rd argument: {reason}\n"),
            Self::Spawn(position) => {
                let argument = if position == 2 { "2nd" } else { "4th" };
                format!("  * {argument} argument: invalid spawn option\n")
            }
        };
        format!("return Err(RuntimeError::BifArgument({details:?}))")
    }
}

pub(super) fn configured(
    target: &str,
    ty: Type,
    named_subject: Option<Type>,
    message: Type,
    rep: Representation<'_>,
) -> String {
    let Some(Shape::Tuple(fields)) = rep.shapes.get(message) else {
        unreachable!("monitor notifications have tuple layouts");
    };
    references::variants(target, ty, "_subject", rep.shapes, |value, ty| {
        let (target, object) = if ty.is_atom() {
            let target = format!("actor_runtime::MonitorDestination::Registered({value})");
            let object = rep.shapes.convert(
                &format!(
                    "crate::ExnShared::new(({value}, {:?}))",
                    crate::analysis::LOCAL_NODE
                ),
                named_subject.expect("registered name layout"),
                fields[3],
            );
            (target, object)
        } else if matches!(rep.shapes.get(ty), Some(Shape::Tuple(_))) {
            let local = crate::analysis::LOCAL_NODE;
            let target = format!(
                r#"{{ if {value}.1 != {local:?} {{ return Err(RuntimeError::BifArgument("  * 2nd argument: not a pid\n")); }} actor_runtime::MonitorDestination::Registered({value}.0) }}"#
            );
            let object = rep
                .shapes
                .convert(&format!("{value}.clone()"), ty, fields[3]);
            (target, object)
        } else {
            let target = format!("actor_runtime::MonitorDestination::Process({value})");
            let object = rep
                .shapes
                .convert("pid.expect(\"PID monitor subject\")", ty, fields[3]);
            (target, object)
        };
        let notification = down_message_value("tag", &object, message, rep);
        let [reference, pid, reason] = ["reference", "pid", "reason"]
            .map(|name| super::unread::or_wildcard(name, &notification));
        format!(
            "_actor.monitor_configured({target}, alias, priority, move |{reference}, {pid}, {reason}| {notification})?"
        )
    })
}

pub(super) fn options(source: &str, ty: Type, tag: Type, rep: Representation<'_>) -> String {
    options_in(source, ty, tag, OptionContext::Monitor, rep)
}

pub(super) fn options_in(
    source: &str,
    ty: Type,
    tag: Type,
    context: OptionContext,
    rep: Representation<'_>,
) -> String {
    match rep.shapes.layout(ty) {
        (Repr::Shape(id), Some(Shape::Union(members))) => {
            let mut code = format!("match {source} {{ ");
            for (index, &member) in members.iter().enumerate() {
                let settings = options_in("_member", member, tag, context, rep);
                write!(code, "Shape{id}::V{index}(_member) => {settings}, ").unwrap();
            }
            code.push('}');
            code
        }
        _ => match rep.shapes.list_element(ty) {
            Some(element) => {
                let default_tag = rep.shapes.convert("\"DOWN\"", Type::ATOM, tag);
                let default =
                    format!("(None::<actor_runtime::MonitorAliasMode>, false, {default_tag})");
                if let Some(element) = element {
                    let setting = option("_option", element, tag, context, rep);
                    format!(
                        "{{ let mut settings = {default};
                            for _option in {source}.iter() {{ {setting} }}
                            settings
                        }}"
                    )
                } else {
                    default
                }
            }
            None => {
                let reason = if matches!(
                    rep.shapes.get(ty),
                    Some(Shape::ImproperCons { .. } | Shape::ImproperList { .. })
                ) {
                    "not a proper list"
                } else {
                    "not a list"
                };
                context.error(reason)
            }
        },
    }
}

fn option(
    value: &str,
    ty: Type,
    tag: Type,
    context: OptionContext,
    rep: Representation<'_>,
) -> String {
    let invalid_option = context.error("invalid option in list");
    match rep.shapes.layout(ty) {
        (Repr::Atom, _) => format!(
            "match *{value} {{
                \"priority\" => settings.1 = true,
                _ => {invalid_option},
            }}"
        ),
        (Repr::Shape(id), Some(Shape::Union(members))) => {
            let mut code = format!("match {value} {{ ");
            for (index, &member) in members.iter().enumerate() {
                let update = option("_member", member, tag, context, rep);
                write!(code, "Shape{id}::V{index}(_member) => {update}, ").unwrap();
            }
            code.push('}');
            code
        }
        (_, Some(Shape::Tuple(fields)))
            if let [key, argument] = fields.as_slice()
                && rep
                    .shapes
                    .alternatives(key)
                    .iter()
                    .any(|member| member.is_atom()) =>
        {
            let key =
                rep.project_operand(&owned(&format!("{value}.0"), *key, rep), *key, Type::ATOM);
            let argument_value = owned(&format!("{value}.1"), *argument, rep);
            let alias = rep.project_operand(&argument_value, *argument, Type::ATOM);
            let tag_value = rep.shapes.convert(&argument_value, *argument, tag);
            format!(
                "match {key} {{
                    Some(\"alias\") => settings.0 = Some(match {alias} {{
                        Some(\"explicit_unalias\") => actor_runtime::MonitorAliasMode::Explicit,
                        Some(\"demonitor\") => actor_runtime::MonitorAliasMode::Demonitor,
                        Some(\"reply_demonitor\") => actor_runtime::MonitorAliasMode::ReplyDemonitor,
                        _ => {invalid_option},
                    }}),
                    Some(\"tag\") => settings.2 = {tag_value},
                    _ => {invalid_option},
                }}"
            )
        }
        _ => invalid_option,
    }
}
