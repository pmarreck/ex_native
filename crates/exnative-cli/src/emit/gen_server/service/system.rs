use super::{GenServerStartPlan, Representation, Type, reply_message, variant_pattern};
use std::fmt::Write;

// Suspended servers continue to accept system commands and parent
// exits. A GenServer stop is ExNative's internal termination request.
pub(super) fn selector(plan: &GenServerStartPlan, repr: Representation<'_>) -> String {
    let Some(control) = plan.suspension else {
        return "|_| false".into();
    };
    let mut code = String::from("move |message| match &message.0 { ");
    let pattern = variant_pattern(control, "signal", repr);
    write!(
        code,
        r#"{pattern} if signal.0 == "system" && matches!(signal.2, "suspend" | "resume") => true, "#
    )
    .unwrap();
    if let Some((query, _)) = plan.state_query {
        let pattern = variant_pattern(query, "signal", repr);
        write!(
            code,
            r#"{pattern} if signal.0 == "system" && signal.2 == "get_state" => true, "#
        )
        .unwrap();
    }
    for callback in &plan.callbacks {
        if callback.request.kind == super::RequestKind::ReplaceState {
            let pattern = variant_pattern(callback.message, "signal", repr);
            write!(
                code,
                r#"{pattern} if signal.0 == "system" && signal.2.0 == "replace_state" => true, "#
            )
            .unwrap();
        }
    }
    for stop in &plan.stops {
        let pattern = variant_pattern(stop.message, "signal", repr);
        write!(code, r#"{pattern} if signal.0 == "$gen_stop" => true, "#).unwrap();
    }
    if let Some(exit) = plan.exit_message {
        let pattern = variant_pattern(exit, "signal", repr);
        write!(
            code,
            r#"{pattern} if signal.0 == "EXIT" && signal.1 == _server_parent => true, "#
        )
        .unwrap();
    }
    code.push_str("_ => false }");
    code
}

pub(super) fn suspension(plan: &GenServerStartPlan, rust: &mut String, repr: Representation<'_>) {
    if let Some(control) = plan.suspension {
        let pattern = variant_pattern(control, "signal", repr);
        let reply = reply_message(r#""ok""#, Type::ATOM, repr);
        write!(rust,r#"{pattern} if signal.0 == "system" && matches!(signal.2, "suspend" | "resume") => {{ gen_server::reply(_actor, signal.1.0, signal.1.1, ActorMessage({reply})); gen_server::Step::System(_state, Some(signal.2 == "suspend")) }}, "#).unwrap();
    }
}

// gen:call/4 checks the timeout's domain before sending. A nonnegative
// integer passes this guard even when a later receive cannot represent it.
pub(super) fn wait(value: &str, ty: Type, repr: Representation<'_>) -> String {
    use crate::shapes::{Repr, Shape};
    let error = crate::emit::builtin_function_clause(":gen.call/4");
    let invalid = format!("Err::<Option<u64>, _>({error})");
    match repr.shapes.layout(ty) {
        (Repr::Integer, _) if repr.bigint => format!(
            "match {value} {{ Integer::Small(n) if n >= 0 => Ok(Some(n as u64)), Integer::Big(n) if n.as_ref() >= &IBig::from(0) => Ok(Some(u64::MAX)), _ => {invalid} }}"
        ),
        (Repr::Integer, _) => format!("u64::try_from({value}).map(Some).map_err(|_| {error})"),
        (Repr::Atom, _) => {
            format!(r#"if {value} == "infinity" {{ Ok(None) }} else {{ {invalid} }}"#)
        }
        (Repr::Shape(id), Some(Shape::Union(members))) => {
            let mut code = format!("match {value} {{ ");
            for (index, &member) in members.iter().enumerate() {
                let check = wait("_member", member, repr);
                write!(code, "Shape{id}::V{index}(_member) => {check}, ").unwrap();
            }
            code.push('}');
            code
        }
        _ => invalid,
    }
}
