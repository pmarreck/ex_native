use super::{Representation, Shape, Type, coerce, references, typed_operand};
use crate::analysis::{ProcessInfoCall, ProcessInfoItem};
use std::fmt::Write;

const EMPTY_LIST: &str = "List::<()>::from_array([])";

pub(super) fn process_info(
    call: &ProcessInfoCall,
    result: Type,
    rep: Representation<'_>,
) -> String {
    let pid = references::variants("_pid", call.pid.ty, "_process", rep.shapes, |value, ty| {
        if matches!(rep.shapes.get(ty), Some(Shape::ActorPid)) {
            value.into()
        } else {
            r#"return Err(RuntimeError::BifArgument("  * 1st argument: not a pid\n"))"#.into()
        }
    });
    let item = typed_operand("_item", call.item.ty, Type::Atom, rep);
    let missing = if call.elixir {
        "\"nil\""
    } else {
        "\"undefined\""
    };
    let missing = coerce(missing, Type::Atom, result, rep.shapes);
    let mut branches = String::new();
    for &(field, tuple_type) in &call.fields {
        let label = field.label();
        let tuple = |value: &str| {
            let value = format!("crate::ExnShared::new(({label:?}, {value}))");
            coerce(&value, tuple_type, result, rep.shapes)
        };
        let branch = match field {
            ProcessInfoItem::RegisteredName => {
                let empty = call.unregistered.expect("unregistered empty list");
                let (name, empty) = if call.elixir {
                    let Some(Shape::Tuple(fields)) = rep.shapes.get(tuple_type) else {
                        unreachable!("registered name tuple")
                    };
                    let value_type = fields[1];
                    (
                        tuple(&coerce("name", Type::Atom, value_type, rep.shapes)),
                        tuple(&coerce(EMPTY_LIST, empty, value_type, rep.shapes)),
                    )
                } else {
                    (tuple("name"), coerce(EMPTY_LIST, empty, result, rep.shapes))
                };
                format!(
                    "match _actor.process_registered_name(_process) {{
                    Some(Some(name)) => {name},
                    Some(None) => {empty},
                    None => {missing},
                }}"
                )
            }
            ProcessInfoItem::TrapExit => format!(
                "match _actor.process_trap_exit(_process) {{
                Some(traps) => {},
                None => {missing},
            }}",
                tuple(r#"if traps { "true" } else { "false" }"#)
            ),
            ProcessInfoItem::Links | ProcessInfoItem::MonitoredBy => {
                let getter = if field == ProcessInfoItem::Links {
                    "process_links"
                } else {
                    "process_monitored_by"
                };
                format!(
                    "match _actor.{getter}(_process) {{
                    Some(pids) => {},
                    None => {missing},
                }}",
                    tuple("List::from_values(pids.into_iter())")
                )
            }
            ProcessInfoItem::MessageQueueLen => {
                let count = if rep.bigint {
                    "Integer::Small(count as i64)"
                } else {
                    "count as i64"
                };
                format!(
                    "match _actor.process_message_count(_process) {{
                    Some(count) => {},
                    None => {missing},
                }}",
                    tuple(count)
                )
            }
        };
        write!(branches, "Some({label:?}) => {branch}, ").unwrap();
    }
    format!("let _process: actor_runtime::ActorId = {pid};
        match {item} {{ {branches}
            Some(_) => return Err(RuntimeError::UnsupportedActorOption(\"unsupported process information item\")),
            None => return Err(RuntimeError::BifArgument(\"  * 2nd argument: invalid item or item list\\n\")),
        }}")
}
