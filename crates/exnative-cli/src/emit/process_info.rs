use super::{Representation, Shape, Type, coerce, references, typed_operand};
use crate::analysis::{ProcessInfoCall, ProcessInfoItem};
use std::fmt::Write;

const EMPTY_LIST: &str = "List::<()>::from_array([])";
const INVALID_ITEM: &str =
    r#"return Err(RuntimeError::BifArgument("  * 2nd argument: invalid item or item list\n"))"#;
const UNSUPPORTED_ITEM: &str =
    r#"return Err(RuntimeError::UnsupportedActorOption("unsupported process information item"))"#;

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
    let missing = if call.elixir {
        "\"nil\""
    } else {
        "\"undefined\""
    };
    let missing = coerce(missing, Type::ATOM, result, rep.shapes);
    // `{dictionary, Key}`: the cell of the process's dictionary, read
    // after the task table's lock is released.
    if let Some(dictionary) = &call.dictionary {
        let tuple = |value: &str| {
            let value = format!("crate::ExnShared::new((_item.clone(), {value}))");
            coerce(&value, dictionary.tuple, result, rep.shapes)
        };
        let present = tuple(&coerce(
            "_value",
            dictionary.layout,
            dictionary.value,
            rep.shapes,
        ));
        let absent = tuple(&coerce(
            "\"undefined\"",
            Type::ATOM,
            dictionary.value,
            rep.shapes,
        ));
        return format!(
            "let _process: actor_runtime::ActorId = {pid}; match _actor.process_dictionary(_process) {{ \
             Some(_dictionary) => {{ let _stored = _dictionary.cell_{}.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone(); \
             match _stored {{ Some(_value) => {present}, None => {absent} }} }}, None => {missing} }}",
            dictionary.cell
        );
    }
    let item = typed_operand("_item", call.item.ty, Type::ATOM, rep);
    if let Some(list) = call.list {
        let output = snapshot(call, list, result, &missing, rep);
        return format!("let _process: actor_runtime::ActorId = {pid}; {output}");
    }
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
                        tuple(&coerce("name", Type::ATOM, value_type, rep.shapes)),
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
            ProcessInfoItem::Monitors => format!(
                "match _actor.process_monitors(_process) {{
                Some(monitors) => {},
                None => {missing},
            }}",
                tuple(&monitor_list("monitors", tuple_type, rep))
            ),
            ProcessInfoItem::GroupLeader => format!(
                "match _actor.process_group_leader(_process) {{
                Some(leader) => {},
                None => {missing},
            }}",
                tuple("leader"),
            ),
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
    let unsupported = unsupported_items();
    format!(
        "let _process: actor_runtime::ActorId = {pid};
        match {item} {{ {branches}
            Some({unsupported}) => {UNSUPPORTED_ITEM},
            _ => {INVALID_ITEM},
        }}"
    )
}

fn snapshot(
    call: &ProcessInfoCall,
    list: Type,
    result: Type,
    missing: &str,
    rep: Representation<'_>,
) -> String {
    let unsupported = unsupported_items();
    let mut requested = String::new();
    for &(field, _) in &call.fields {
        write!(
            requested,
            "Some({:?}) => actor_runtime::ProcessInfoField::{field:?}, ",
            field.label()
        )
        .unwrap();
    }
    let selection = references::variants(
        "_item",
        call.item.ty,
        "_items",
        rep.shapes,
        |list, ty| match rep.shapes.list_element(ty) {
            Some(None) => "Vec::new()".into(),
            Some(Some(element)) => {
                let operand = typed_operand("_field", element, Type::ATOM, rep);
                format!(
                    "{{ let mut fields = Vec::with_capacity({list}.len());
                     for _field in {list}.iter().cloned() {{
                         fields.push(match {operand} {{
                            {requested}
                            Some({unsupported}) => {UNSUPPORTED_ITEM},
                            _ => {INVALID_ITEM},
                         }});
                     }}
                     fields }}"
                )
            }
            None => INVALID_ITEM.into(),
        },
    );
    let output = rep.shapes.list_element(list).flatten().map_or_else(
        || EMPTY_LIST.into(),
        |element| snapshot_values(call, element, rep),
    );
    let present = coerce(&output, list, result, rep.shapes);
    format!(
        "let fields: Vec<actor_runtime::ProcessInfoField> = {selection};
         match _actor.process_info_snapshot(_process, &fields) {{
             Some(_values) => {present},
             None => {missing},
         }}"
    )
}

fn snapshot_values(call: &ProcessInfoCall, element: Type, rep: Representation<'_>) -> String {
    let mut arms = String::new();
    for &(field, tuple) in &call.fields {
        let label = field.label();
        let value = match field {
            ProcessInfoItem::RegisteredName => {
                let Some(Shape::Tuple(fields)) = rep.shapes.get(tuple) else {
                    unreachable!("registered name tuple")
                };
                let empty = call.unregistered.expect("registered name empty list");
                let name = coerce("name", Type::ATOM, fields[1], rep.shapes);
                let empty = coerce(EMPTY_LIST, empty, fields[1], rep.shapes);
                format!("match value {{ Some(name) => {name}, None => {empty} }}")
            }
            ProcessInfoItem::TrapExit => r#"if value { "true" } else { "false" }"#.into(),
            ProcessInfoItem::Links | ProcessInfoItem::MonitoredBy => {
                "List::from_values(value.into_iter())".into()
            }
            ProcessInfoItem::Monitors => monitor_list("value", tuple, rep),
            ProcessInfoItem::GroupLeader => "value".into(),
            ProcessInfoItem::MessageQueueLen if rep.bigint => "Integer::Small(value as i64)".into(),
            ProcessInfoItem::MessageQueueLen => "value as i64".into(),
        };
        let rendered = format!("crate::ExnShared::new(({label:?}, {value}))");
        let rendered = coerce(&rendered, tuple, element, rep.shapes);
        write!(
            arms,
            "actor_runtime::ProcessInfoValue::{field:?}(value) => {rendered}, "
        )
        .unwrap();
    }
    format!(
        "List::from_values(_values.into_iter().map(|value| match value {{
            {arms}
            _ => unreachable!(\"snapshot returns requested fields\"),
        }}))"
    )
}

fn monitor_list(value: &str, result_pair: Type, rep: Representation<'_>) -> String {
    let shapes = rep.shapes;
    let Some(Shape::Tuple(result_fields)) = shapes.get(result_pair) else {
        unreachable!("process information returns a field and its value");
    };
    let Some(Some(item)) = shapes.list_element(result_fields[1]) else {
        unreachable!("monitor information contains a typed list");
    };
    let Some(Shape::Tuple(fields)) = shapes.get(item) else {
        unreachable!("a monitor entry has a kind and a subject");
    };
    let subject = fields[1];
    let alternatives = shapes.alternatives(&subject);
    let pid = alternatives
        .iter()
        .copied()
        .find(|&ty| matches!(shapes.get(ty), Some(Shape::ActorPid)))
        .expect("monitor subjects include local pids");
    let name = alternatives
        .iter()
        .copied()
        .find(|&ty| matches!(shapes.get(ty), Some(Shape::Tuple(_))))
        .expect("monitor subjects include registered node names");
    let pid = coerce("pid", pid, subject, shapes);
    let name = coerce(
        r#"crate::ExnShared::new((name, "nonode@nohost"))"#,
        name,
        subject,
        shapes,
    );
    format!(
        "List::from_values({value}.into_iter().map(|monitor| {{
            let subject = match monitor {{
                actor_runtime::MonitoredProcess::Pid(pid) => {pid},
                actor_runtime::MonitoredProcess::Registered(name) => {name},
            }};
            crate::ExnShared::new((\"process\", subject))
        }}))"
    )
}

fn unsupported_items() -> String {
    ProcessInfoItem::UNSUPPORTED
        .iter()
        .map(|name| format!("{name:?}"))
        .collect::<Vec<_>>()
        .join(" | ")
}
