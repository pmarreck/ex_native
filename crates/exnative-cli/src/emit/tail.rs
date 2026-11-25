use super::{Mapping, Representation, expression, type_name};
use crate::analysis::{FunctionId, Program, TailMechanism, TypedExpr};
use std::collections::BTreeMap;
use std::fmt::Write as _;

pub(super) fn dispatchers<'a>(
    program: &'a Program,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
    runtime_errors: bool,
) {
    let error = if runtime_errors {
        "RuntimeError"
    } else {
        "std::io::Error"
    };
    for (dispatch, group) in program.dispatchers.iter().enumerate() {
        writeln!(rust, "enum ExnDispatch{dispatch} {{").unwrap();
        for member in &group.members {
            write!(rust, "    F{}(", indices[member]).unwrap();
            for (_, ty) in &program.functions[member].params {
                write!(rust, "{}, ", type_name(*ty, representation)).unwrap();
            }
            rust.push_str("),\n");
        }
        let result = type_name(group.result, representation);
        let asynchronous = if program.suspending.contains(&group.members[0]) {
            "async "
        } else {
            ""
        };
        let context = if representation.actor_context {
            ", _actor: &actor_runtime::Actor<ActorMessage>"
        } else {
            ""
        };
        writeln!(rust, "}}\n\n{asynchronous}fn exn_dispatch_{dispatch}(mut state: ExnDispatch{dispatch}{context}) -> Result<{result}, {error}> {{\n    'exn_dispatch: loop {{\n        match state {{").unwrap();
        for member in &group.members {
            let function = &program.functions[member];
            let line = rust.lines().count() + 1;
            write!(
                rust,
                "            ExnDispatch{dispatch}::F{}(",
                indices[member]
            )
            .unwrap();
            for (version, _) in &function.params {
                write!(rust, "v{version}, ").unwrap();
            }
            rust.push_str(") => return Ok(");
            expression(
                &function.body,
                indices,
                rust,
                line,
                mappings,
                representation,
            );
            rust.push_str("),\n");
        }
        rust.push_str("        }\n    }\n}\n\n");
    }
}

pub(super) fn transfer<'a>(
    target: &FunctionId,
    args: &'a [TypedExpr],
    mechanism: &TailMechanism,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let index = indices[target];
    match mechanism {
        TailMechanism::Become => write!(rust, "become exn_{index}(").unwrap(),
        TailMechanism::Dispatch(dispatch) => {
            write!(rust, "{{ state = ExnDispatch{dispatch}::F{index}(").unwrap()
        }
        TailMechanism::Loop(params) => {
            rust.push_str("{ (");
            for version in params {
                write!(rust, "v{version}, ").unwrap();
            }
            rust.push_str(") = (");
        }
    }
    for arg in args {
        expression(arg, indices, rust, line, mappings, representation);
        rust.push_str(", ");
    }
    if representation.actor_context && matches!(mechanism, TailMechanism::Become) {
        rust.push_str("_actor");
    }
    rust.push_str(match mechanism {
        TailMechanism::Become => ")",
        TailMechanism::Loop(_) => "); continue 'exn_self; }",
        TailMechanism::Dispatch(_) => "); continue 'exn_dispatch; }",
    });
}
