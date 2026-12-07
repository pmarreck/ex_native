use super::{Representation, Shape, Type, references, typed_operand};

pub(super) fn registration(name: Type, pid: Type, rep: Representation<'_>) -> String {
    let name = typed_operand("_name", name, Type::ATOM, rep);
    let pid = references::variants("_pid", pid, "_variant", rep.shapes, |value, ty| {
        if matches!(rep.shapes.get(ty), Some(Shape::ActorPid)) {
            format!("Some({value})")
        } else {
            "None".to_owned()
        }
    });
    format!(
        r#"let status = match ({name}, {pid}) {{
            (None, None) => "  * 1st argument: not an atom\n  * 2nd argument: not a pid or port\n",
            (None, Some(_)) => "  * 1st argument: not an atom\n",
            (Some("undefined"), None) => "  * 1st argument: 'undefined' is not a valid name\n  * 2nd argument: not a pid or port\n",
            (Some(_), None) => "  * 2nd argument: not a pid or port\n",
            (Some(name), Some(pid)) => match _actor.register_bif(pid, name) {{
                Ok(()) => "",
                Err(actor_runtime::RegisterError::Reserved) => "  * 1st argument: 'undefined' is not a valid name\n",
                Err(actor_runtime::RegisterError::Taken(_)) => "  * 1st argument: name is in use\n",
                Err(actor_runtime::RegisterError::AlreadyNamed) => "  * 2nd argument: this process or port already has a name\n",
                Err(actor_runtime::RegisterError::Unavailable) => "  * 2nd argument: the pid does not refer to an existing process\n",
            }},
        }};
        if status.is_empty() {{ "true" }} else {{ return Err(RuntimeError::BifArgument(status)); }}"#
    )
}
