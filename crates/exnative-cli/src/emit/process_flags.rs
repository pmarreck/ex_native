use super::{Representation, Shape, references};
use crate::analysis::TypedExpr;

pub(super) fn save_calls([pid, flag, value]: &[TypedExpr; 3], rep: Representation<'_>) -> String {
    let process = references::variants("_flag0", pid.ty, "v", rep.shapes, |v, ty| {
        if matches!(rep.shapes.get(ty), Some(Shape::ActorPid)) {
            format!("Some({v})")
        } else {
            "None".into()
        }
    });
    let valid = references::variants("_flag1", flag.ty, "v", rep.shapes, |v, ty| {
        if ty.is_atom() {
            format!("{v} == \"save_calls\"")
        } else {
            "false".into()
        }
    });
    let count = references::variants("_flag2", value.ty, "v", rep.shapes, |v, ty| {
        if !ty.is_integer() {
            "None".into()
        } else if rep.bigint {
            format!(
                "match {v} {{ Integer::Small(n) => usize::try_from(n).ok(), Integer::Big(_) => None }}"
            )
        } else {
            format!("usize::try_from({v}).ok()")
        }
    });
    let old = if rep.bigint {
        "Integer::Small(old as i64)"
    } else {
        "old as i64"
    };
    format!(
        r#"let _target: Option<actor_runtime::ActorId> = {process};
        let valid = {valid};
        let invalid_pid = "  * 1st argument: not a pid\n";
        let missing = "  * 1st argument: the pid does not refer to an existing process\n";
        let bad_flag = "  * 2nd argument: invalid process flag\n";
        match _target {{
            None => return Err(RuntimeError::BifArgument(if valid {{invalid_pid}} else {{
                "  * 1st argument: not a pid\n  * 2nd argument: invalid process flag\n"
            }})),
            Some(pid) if !valid => return Err(RuntimeError::BifArgument(if _actor.is_alive(pid) {{bad_flag}} else {{
                "  * 1st argument: the pid does not refer to an existing process\n  * 2nd argument: invalid process flag\n"
            }})),
            Some(pid) => match _actor.set_saved_calls(pid, {count}) {{
                Ok(old) => {old},
                Err(actor_runtime::SaveCallsError::Missing) => return Err(RuntimeError::BifArgument(missing)),
                Err(actor_runtime::SaveCallsError::InvalidLimit) => return Err(RuntimeError::BifArgument(
                    "  * 3rd argument: invalid value for process flag 'save_calls'\n")),
            }},
        }}"#
    )
}

impl Representation<'_> {
    /// Emit a call after evaluating its operands. Some Process functions
    /// call a BIF through a visible Elixir wrapper, others expand directly.
    pub(super) fn record_call(self, rust: &mut String, module: &str, function: &str, arity: usize) {
        if self.record_calls {
            use std::fmt::Write;
            write!(rust, "; _actor.record_call(actor_runtime::SavedCall::Function({module:?}, {function:?}, {arity}))").unwrap();
        }
    }
}
