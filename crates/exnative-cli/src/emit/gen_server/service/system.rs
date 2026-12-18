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
