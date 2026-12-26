use super::references;
use super::{Representation, Shape, Type};
use crate::analysis::{TimerCall, TimerOperation};
use crate::emit::owned;
use crate::shapes::Repr;
use std::fmt::Write;

pub(super) fn operation(call: &TimerCall, rep: Representation<'_>) -> String {
    match call.operation {
        TimerOperation::Create { wrapped, options } => {
            let time = timer_time("_timer_arg0", call.args[0].ty, rep);
            let recipient = recipient("_timer_arg1", call.args[1].ty, rep);
            let settings = if options {
                parse_options("_timer_arg3", call.args[3].ty, call.operation, rep)
            } else {
                "(false, false, true)".into()
            };
            let message = call.message.expect("timer creation contributes a message");
            let value = if wrapped {
                r#"crate::ExnShared::new(("timeout", reference, _timer_arg2))"#
            } else {
                "_timer_arg2"
            };
            let payload = actor_message(value, message, rep);
            let reference = super::unread::or_wildcard("reference", &payload);
            let range = argument(1, "out of range");
            let max = argument(1, "exceeds the maximum supported time value");
            format!(
                "let (absolute, _, _) = {settings};
                let milliseconds: i64 = {time};
                if !absolute && milliseconds < 0 {{ {range}; }}
                if (absolute && milliseconds.unsigned_abs() > (i64::MAX as u64 / 1_000_000))
                    || (!absolute && !exn_relative_timer_fits(milliseconds as u64, exn_monotonic_origin().elapsed())) {{
                    {max};
                }}
                let origin = if absolute {{
                    exn_monotonic_origin()
                }} else {{
                    std::time::Instant::now()
                }};
                let deadline = origin.checked_add(std::time::Duration::from_millis(milliseconds.max(0) as u64));
                let Some(deadline) = deadline else {{ {max}; }};
                let recipient = {recipient};
                _actor.start_process_timer(recipient, tokio::time::Instant::from_std(deadline),
                    move |{reference}| {payload})?"
            )
        }
        TimerOperation::Query { cancel, options } => {
            let query = references::variants(
                "_timer_arg0",
                call.args[0].ty,
                "_reference",
                rep.shapes,
                |value, ty| query_reference(value, ty, cancel, call, rep),
            );
            if options {
                let settings = parse_options("_timer_arg1", call.args[1].ty, call.operation, rep);
                format!("let (_, asynchronous, info) = {settings}; {query}")
            } else {
                query
            }
        }
    }
}

fn query_reference(
    value: &str,
    ty: Type,
    cancel: bool,
    call: &TimerCall,
    rep: Representation<'_>,
) -> String {
    if !rep.shapes.is_reference(ty) {
        return references::INVALID.into();
    }
    let actor_reference = matches!(rep.shapes.get(ty), Some(Shape::ActorReference));
    let status = query_result("remaining", call.result, rep);
    let remaining = if actor_reference {
        let query = if cancel {
            "cancel_process_timer"
        } else {
            "read_process_timer"
        };
        format!("_actor.{query}({value})")
    } else {
        "None::<u64>".into()
    };
    let Some(message) = call.message else {
        return format!("{{ let remaining = {remaining}; {status} }}");
    };
    let Some(Shape::Tuple(fields)) = rep.shapes.get(message) else {
        unreachable!("timer replies have tuple layouts");
    };
    let tag = if cancel { "cancel_timer" } else { "read_timer" };
    let reference = rep.shapes.convert("reference", ty, fields[1]);
    let payload = actor_message(
        &format!("crate::ExnShared::new(({tag:?}, {reference}, {status}))"),
        message,
        rep,
    );
    let ok = rep.shapes.convert("\"ok\"", Type::ATOM, call.result);
    let request = if actor_reference {
        format!(
            "_actor.request_process_timer({value}, {cancel}, info.then_some(|reference, remaining| {payload}));"
        )
    } else {
        format!(
            "if info {{ let reference = {value}; let remaining = None::<u64>; _actor.post(_actor.pid(), {payload}); }}"
        )
    };
    format!(
        "if asynchronous {{
            {request}
            {ok}
        }} else {{
            let remaining = {remaining};
            if info {{ {status} }} else {{ {ok} }}
        }}"
    )
}

fn actor_message(value: &str, ty: Type, rep: Representation<'_>) -> String {
    let value = rep
        .shapes
        .convert(value, ty, rep.actor_message.expect("timer message"));
    format!("ActorMessage({value})")
}

fn query_result(value: &str, result: Type, rep: Representation<'_>) -> String {
    let integer = if rep.bigint {
        "Integer::Small(ms as i64)"
    } else {
        "ms as i64"
    };
    let pending = rep.shapes.convert(integer, Type::Integer, result);
    let missing = rep.shapes.convert("\"false\"", Type::ATOM, result);
    format!("match {value} {{ Some(ms) => {pending}, None => {missing} }}")
}

pub(super) fn argument(ordinal: usize, reason: &str) -> String {
    let suffix = match ordinal {
        1 => "st",
        2 => "nd",
        _ => "rd",
    };
    let details = format!("  * {ordinal}{suffix} argument: {reason}\n");
    format!("return Err(RuntimeError::BifArgument({details:?}))")
}

fn timer_time(value: &str, ty: Type, rep: Representation<'_>) -> String {
    dispatch(value, ty, rep, |value, ty| {
        if !ty.is_integer() {
            argument(1, "not an integer")
        } else if rep.bigint {
            let max = argument(1, "exceeds the maximum supported time value");
            let range = argument(1, "out of range");
            format!(
                "match {value} {{
                    Integer::Small(ms) => ms,
                    Integer::Big(number) if !absolute && number.as_ref() < &IBig::from(0) => {range},
                    Integer::Big(_) => {max},
                }}"
            )
        } else {
            value.into()
        }
    })
}

fn recipient(value: &str, ty: Type, rep: Representation<'_>) -> String {
    dispatch(value, ty, rep, |value, ty| match (ty, rep.shapes.get(ty)) {
        (Type::Atom(_), _) => format!("actor_runtime::TimerRecipient::Name({value})"),
        (_, Some(Shape::ActorPid)) => format!("actor_runtime::TimerRecipient::Process({value})"),
        _ => argument(2, "not a pid or an atom"),
    })
}

fn parse_options(
    value: &str,
    ty: Type,
    operation: TimerOperation,
    rep: Representation<'_>,
) -> String {
    let ordinal = if matches!(operation, TimerOperation::Create { .. }) {
        3
    } else {
        2
    };
    dispatch(value, ty, rep, |value, ty| {
        match rep.shapes.list_element(ty) {
            Some(None) => "(false, false, true)".into(),
            Some(Some(element)) => {
                let setting = dispatch("(*_option).clone()", element, rep, |value, ty| {
                    let invalid = argument(ordinal, "invalid option in list");
                    let Some(Shape::Tuple(fields)) = rep.shapes.get(ty) else {
                        return invalid;
                    };
                    let [key, flag] = fields.as_slice() else {
                        return invalid;
                    };
                    let key = rep.project_operand(
                        &owned(&format!("{value}.0"), *key, rep),
                        *key,
                        Type::ATOM,
                    );
                    let flag = rep.project_operand(
                        &owned(&format!("{value}.1"), *flag, rep),
                        *flag,
                        Type::ATOM,
                    );
                    let choices = match operation {
                        TimerOperation::Create { .. } => r#"Some("abs") => settings.0 = enabled,"#,
                        TimerOperation::Query { cancel: false, .. } => {
                            r#"Some("async") => settings.1 = enabled,"#
                        }
                        TimerOperation::Query { cancel: true, .. } => {
                            r#"Some("async") => settings.1 = enabled,
                           Some("info") => settings.2 = enabled,"#
                        }
                    };
                    format!(
                        "{{ let enabled = match {flag} {{
                        Some(\"true\") => true, Some(\"false\") => false,
                        _ => {invalid},
                    }};
                    match {key} {{ {choices} _ => {invalid} }}
                    }}"
                    )
                });
                format!(
                    "{{ let mut settings = (false, false, true);
                    for _option in {value}.iter() {{ {setting} }}
                    settings
                }}"
                )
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
                argument(ordinal, reason)
            }
        }
    })
}

fn dispatch(
    value: &str,
    ty: Type,
    rep: Representation<'_>,
    branch: impl Fn(&str, Type) -> String,
) -> String {
    if let (Repr::Shape(id), Some(Shape::Union(members))) = rep.shapes.layout(ty) {
        let mut code = format!("match {value} {{ ");
        for (index, &member) in members.iter().enumerate() {
            let action = branch("_member", member);
            write!(code, "Shape{id}::V{index}(_member) => {action}, ").unwrap();
        }
        code.push('}');
        code
    } else {
        branch(value, ty)
    }
}
