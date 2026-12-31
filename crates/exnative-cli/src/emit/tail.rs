use super::{Mapping, Representation, expression};
use crate::analysis::{ExprKind, FunctionId, Program, TailMechanism, Type, TypedExpr};
use crate::shapes::Repr;
use crate::shapes::{Shape, Shapes};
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
                write!(rust, "{}, ", representation.rust_type(*ty)).unwrap();
            }
            rust.push_str("),\n");
        }
        let result = representation.rust_type(group.result);
        let asynchronous = if program.suspending.contains(&group.members[0]) {
            "async "
        } else {
            ""
        };
        let context = if representation.actor_context {
            ", _actor: &ActorContext"
        } else {
            ""
        };
        let warning = if representation.warning_callers.is_some() {
            ", _warning_parent: &'static str"
        } else {
            ""
        };
        // A boxed recursive call breaks the size cycle, but a spawned child
        // can still require Send for the very dispatcher being checked.
        // Give that cycle a checked Send boundary outside the tail loop.
        let erase_future = representation.actor_context
            && program.boxed_futures.contains(&group.members[0])
            && group.members.iter().any(|id| {
                let mut spawns = false;
                program.functions[id].body.walk(&mut |expr| {
                    spawns |= matches!(expr.kind, ExprKind::ActorSpawn { .. });
                });
                spawns
            });
        let output = format!("Result<{result}, {error}>");
        let path = if representation.tracks_callers(&group.members[0]) {
            if erase_future {
                ", _callers: &'actor CallerPath<'actor>"
            } else {
                ", _callers: &CallerPath<'_>"
            }
        } else {
            ""
        };
        if erase_future {
            writeln!(rust, "}}\n\nfn exn_dispatch_{dispatch}<'actor>(mut state: ExnDispatch{dispatch}, _actor: &'actor ActorContext{warning}{path}) -> std::pin::Pin<Box<dyn std::future::Future<Output={output}> + Send + 'actor>> {{ Box::pin(async move {{").unwrap();
        } else {
            writeln!(rust, "}}\n\n{asynchronous}fn exn_dispatch_{dispatch}(mut state: ExnDispatch{dispatch}{context}{warning}{path}) -> {output} {{").unwrap();
        }
        rust.push_str("    'exn_dispatch: loop {\n        match state {\n");
        for member in &group.members {
            let function = &program.functions[member];
            let line = rust.lines().count() + 1;
            write!(
                rust,
                "            ExnDispatch{dispatch}::F{}(",
                indices[member]
            )
            .unwrap();
            let _moves = super::moves::FunctionScope::enter(
                representation.shapes,
                &function.body,
                &function.params,
            );
            for (version, _) in &function.params {
                if super::moves::is_unread_parameter(*version) {
                    rust.push_str("_, ");
                    continue;
                }
                let mutability = super::moves::mutability(*version);
                write!(rust, "{mutability}v{version}, ").unwrap();
            }
            let leaves = function.body.diverges();
            rust.push_str(if leaves { ") => " } else { ") => return Ok(" });
            if representation.track_function {
                rust.push_str("{ ");
                super::process_info::enter_function(rust, &function.origin, representation);
            }
            let widen = !representation
                .shapes
                .same_repr(function.body.ty, group.result)
                && !function.body.diverges();
            if widen {
                rust.push_str("{ let _result = ");
            }
            expression(
                &function.body,
                indices,
                rust,
                line,
                mappings,
                representation,
            );
            if widen {
                let result =
                    representation
                        .shapes
                        .convert("_result", function.body.ty, group.result);
                write!(rust, "; {result} }}").unwrap();
            }
            if representation.track_function {
                rust.push_str(" }");
            }
            rust.push_str(if leaves { ",\n" } else { "),\n" });
        }
        rust.push_str("        }\n    }\n");
        if erase_future {
            rust.push_str("}) ");
        }
        rust.push_str("}\n\n");
    }
}

pub(super) fn narrow_result(source: Type, destination: Type, shapes: &Shapes) -> String {
    let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(source) else {
        unreachable!("widened dispatcher result has a union layout");
    };
    let allowed = shapes.alternatives(&destination);
    let mut code = String::from("match _result { ");
    for (index, &ty) in members
        .iter()
        .enumerate()
        .filter(|(_, ty)| shapes.contains_repr(allowed, **ty))
    {
        let member = shapes.convert("member", ty, destination);
        code.push_str(&super::layout::variant_arm(id, index, &member));
    }
    code.push_str("_ => unreachable!(\"dispatcher returned outside its entry result domain\"), }");
    code
}

pub(super) fn transfer<'a>(
    expr: &'a TypedExpr,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let ExprKind::TailCall {
        target,
        args,
        mechanism,
    } = &expr.kind
    else {
        unreachable!("tail transfers emit tail calls");
    };
    let index = indices[target];
    let traced = representation.tracks_callers(target);
    match mechanism {
        TailMechanism::Become => {
            let prefix = if representation.warning_callers.is_some() || traced {
                "exn_with_caller"
            } else {
                "exn"
            };
            write!(rust, "become {prefix}_{index}(").unwrap();
        }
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
    for (position, arg) in args.iter().enumerate() {
        super::call_argument(
            arg,
            target,
            position,
            indices,
            rust,
            line,
            mappings,
            representation,
        );
        rust.push_str(", ");
    }
    if representation.actor_context && matches!(mechanism, TailMechanism::Become) {
        rust.push_str("_actor");
        if representation.warning_callers.is_some() || traced {
            rust.push_str(", ");
        }
    }
    if representation.warning_callers.is_some() && matches!(mechanism, TailMechanism::Become) {
        rust.push_str("_warning_parent");
        if traced {
            rust.push_str(", ");
        }
    }
    if traced && matches!(mechanism, TailMechanism::Become) {
        rust.push_str("_callers");
    }
    rust.push_str(match mechanism {
        TailMechanism::Become => ")",
        TailMechanism::Loop(_) => "); continue 'exn_self; }",
        TailMechanism::Dispatch(_) => "); continue 'exn_dispatch; }",
    });
}
