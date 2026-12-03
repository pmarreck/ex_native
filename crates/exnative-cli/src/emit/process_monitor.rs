use super::{Representation, Shape, Type, coerce, down_message_value, references, typed_operand};
use std::fmt::Write;

const INVALID_OPTION: &str =
    "return Err(RuntimeError::BifArgument(\"  * 3rd argument: invalid option in list\\n\"))";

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
        let (target, object) = if ty == Type::Atom {
            let target = format!("actor_runtime::MonitorDestination::Registered({value})");
            let object = coerce(
                &format!("crate::ExnShared::new(({value}, \"nonode@nohost\"))"),
                named_subject.expect("registered name layout"),
                fields[3],
                rep.shapes,
            );
            (target, object)
        } else {
            let target = format!("actor_runtime::MonitorDestination::Process({value})");
            let object = coerce(
                "pid.expect(\"PID monitor subject\")",
                ty,
                fields[3],
                rep.shapes,
            );
            (target, object)
        };
        let notification = down_message_value("tag", &object, message, rep);
        format!(
            "_actor.monitor_configured({target}, alias, priority, move |reference, pid, reason| {notification})?"
        )
    })
}

pub(super) fn options(source: &str, ty: Type, tag: Type, rep: Representation<'_>) -> String {
    match (ty, rep.shapes.get(ty)) {
        (Type::Shape(id), Some(Shape::Union(members))) => {
            let mut code = format!("match {source} {{ ");
            for (index, &member) in members.iter().enumerate() {
                let settings = options("_member", member, tag, rep);
                write!(code, "Shape{id}::V{index}(_member) => {settings}, ").unwrap();
            }
            code.push('}');
            code
        }
        _ => match rep.shapes.list_element(ty) {
            Some(element) => {
                let default_tag = coerce("\"DOWN\"", Type::Atom, tag, rep.shapes);
                let default =
                    format!("(None::<actor_runtime::MonitorAliasMode>, false, {default_tag})");
                if let Some(element) = element {
                    let setting = option("_option", element, tag, rep);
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
                let error = format!("  * 3rd argument: {reason}\n");
                format!("return Err(RuntimeError::BifArgument({error:?}))")
            }
        },
    }
}

fn option(value: &str, ty: Type, tag: Type, rep: Representation<'_>) -> String {
    match (ty, rep.shapes.get(ty)) {
        (Type::Atom, _) => format!(
            "match *{value} {{
                \"priority\" => settings.1 = true,
                _ => {INVALID_OPTION},
            }}"
        ),
        (Type::Shape(id), Some(Shape::Union(members))) => {
            let mut code = format!("match {value} {{ ");
            for (index, &member) in members.iter().enumerate() {
                let update = option("_member", member, tag, rep);
                write!(code, "Shape{id}::V{index}(_member) => {update}, ").unwrap();
            }
            code.push('}');
            code
        }
        (_, Some(Shape::Tuple(fields)))
            if let [key, argument] = fields.as_slice()
                && rep.shapes.alternatives(key).contains(&Type::Atom) =>
        {
            let key = typed_operand(&format!("{value}.0.clone()"), *key, Type::Atom, rep);
            let argument_value = format!("{value}.1.clone()");
            let alias = typed_operand(&argument_value, *argument, Type::Atom, rep);
            let tag_value = coerce(&argument_value, *argument, tag, rep.shapes);
            format!(
                "match {key} {{
                    Some(\"alias\") => settings.0 = Some(match {alias} {{
                        Some(\"explicit_unalias\") => actor_runtime::MonitorAliasMode::Explicit,
                        Some(\"demonitor\") => actor_runtime::MonitorAliasMode::Demonitor,
                        Some(\"reply_demonitor\") => actor_runtime::MonitorAliasMode::ReplyDemonitor,
                        _ => {INVALID_OPTION},
                    }}),
                    Some(\"tag\") => settings.2 = {tag_value},
                    _ => {INVALID_OPTION},
                }}"
            )
        }
        _ => INVALID_OPTION.into(),
    }
}
