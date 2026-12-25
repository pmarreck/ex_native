mod resources;
use super::{Representation, Shape, Type, references};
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
    let missing = rep.shapes.convert(missing, Type::ATOM, result);
    // `{dictionary, Key}`: the cell of the process's dictionary, read
    // after the task table's lock is released.
    if let Some(dictionary) = &call.dictionary {
        let tuple = |value: &str| {
            let value = format!("crate::ExnShared::new((_item.clone(), {value}))");
            rep.shapes.convert(&value, dictionary.tuple, result)
        };
        let present = tuple(
            &rep.shapes
                .convert("_value", dictionary.layout, dictionary.value),
        );
        let absent = tuple(
            &rep.shapes
                .convert("\"undefined\"", Type::ATOM, dictionary.value),
        );
        return format!(
            "let _process: actor_runtime::ActorId = {pid}; match _actor.process_dictionary(_process) {{ \
             Some(_dictionary) => {{ let _stored = _dictionary.cell_{}.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone(); \
             match _stored {{ Some(_value) => {present}, None => {absent} }} }}, None => {missing} }}",
            dictionary.cell
        );
    }
    if let Some(list) = call.list {
        let output = snapshot(call, list, result, &missing, rep);
        return format!("let _process: actor_runtime::ActorId = {pid}; {output}");
    }
    let item = rep.project_operand(
        "_item",
        call.item.as_ref().expect("single item").ty,
        Type::ATOM,
    );
    let mut branches = String::new();
    for &(field, tuple_type) in &call.fields {
        let label = field.label();
        let tuple = |value: &str| {
            let value = format!("crate::ExnShared::new(({label:?}, {value}))");
            rep.shapes.convert(&value, tuple_type, result)
        };
        let branch = match field {
            ProcessInfoItem::HeapSize
            | ProcessInfoItem::TotalHeapSize
            | ProcessInfoItem::StackSize
            | ProcessInfoItem::Reductions
            | ProcessInfoItem::ErrorHandler
            | ProcessInfoItem::Priority
            | ProcessInfoItem::GarbageCollection
            | ProcessInfoItem::Suspending => {
                let value = tuple(&resources::render(field, tuple_type, rep));
                let variant = resources::variant(field);
                format!("match _actor.process_info_snapshot(_process, &[actor_runtime::ProcessInfoField::{field:?}]) {{
                    Some(mut items) => match items.pop().unwrap() {{
                        actor_runtime::ProcessInfoValue::{variant} => {value},
                        _ => unreachable!(),
                    }},
                    None => {missing},
                }}")
            }
            ProcessInfoItem::RegisteredName => {
                let empty = call.unregistered.expect("unregistered empty list");
                let (name, empty) = if call.elixir {
                    let Some(Shape::Tuple(fields)) = rep.shapes.get(tuple_type) else {
                        unreachable!("registered name tuple")
                    };
                    let value_type = fields[1];
                    (
                        tuple(&rep.shapes.convert("name", Type::ATOM, value_type)),
                        tuple(&rep.shapes.convert(EMPTY_LIST, empty, value_type)),
                    )
                } else {
                    (tuple("name"), rep.shapes.convert(EMPTY_LIST, empty, result))
                };
                format!(
                    "match _actor.process_registered_name(_process) {{
                    Some(Some(name)) => {name},
                    Some(None) => {empty},
                    None => {missing},
                }}"
                )
            }
            ProcessInfoItem::Dictionary => format!(
                "match _actor.process_dictionary(_process) {{ Some(dict) => {}, None => {missing} }}",
                tuple("_read_dictionary(&dict)")
            ),
            ProcessInfoItem::InitialCall => format!(
                "match _actor.initial_call(_process) {{ Some(value) => {}, None => {missing} }}",
                tuple(&current_function(false, false, rep))
            ),
            ProcessInfoItem::CurrentFunction => format!(
                "match _actor.current_function(_process) {{ Some(value) => {}, None => {missing} }}",
                tuple(&current_function(call.elixir, false, rep))
            ),
            ProcessInfoItem::Status => format!(
                "match _actor.process_status(_process) {{ Some(status) => {}, None => {missing} }}",
                tuple("status")
            ),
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
            ProcessInfoItem::LastCalls => format!(
                "match _actor.process_last_calls(_process) {{ Some(value) => {}, None => {missing} }}",
                tuple(&saved_calls(tuple_type, rep))
            ),
            ProcessInfoItem::Messages => format!(
                "match _actor.process_messages(_process) {{ Some(value) => {}, None => {missing} }}",
                tuple(&waiting_messages(tuple_type, rep))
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
    let unsupported = unsupported_items(&call.fields);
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
    let unsupported = unsupported_items(&call.fields);
    let mut requested = String::new();
    for &(field, _) in &call.fields {
        write!(
            requested,
            "Some({:?}) => actor_runtime::ProcessInfoField::{field:?}, ",
            field.label()
        )
        .unwrap();
    }
    let selection = if let Some(item) = &call.item {
        references::variants("_item", item.ty, "_items", rep.shapes, |list, ty| match rep
            .shapes
            .list_element(ty)
        {
            Some(None) => "Vec::new()".into(),
            Some(Some(element)) => {
                let operand = rep.project_operand("_field", element, Type::ATOM);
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
        })
    } else {
        let mut fields = String::from("vec![");
        for (field, _) in &call.fields {
            write!(fields, "actor_runtime::ProcessInfoField::{field:?},").unwrap();
        }
        fields.push(']');
        fields
    };
    let output = rep.shapes.list_element(list).flatten().map_or_else(
        || EMPTY_LIST.into(),
        |element| snapshot_values(call, element, rep),
    );
    let present = rep.shapes.convert(&output, list, result);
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
                let name = rep.shapes.convert("name", Type::ATOM, fields[1]);
                let empty = rep.shapes.convert(EMPTY_LIST, empty, fields[1]);
                format!("match value {{ Some(name) => {name}, None => {empty} }}")
            }
            ProcessInfoItem::HeapSize | ProcessInfoItem::TotalHeapSize |
            ProcessInfoItem::StackSize | ProcessInfoItem::Reductions |
            ProcessInfoItem::ErrorHandler | ProcessInfoItem::Priority |
            ProcessInfoItem::GarbageCollection | ProcessInfoItem::Suspending => resources::render(field, tuple, rep),
            ProcessInfoItem::TrapExit => r#"if value { "true" } else { "false" }"#.into(),
            ProcessInfoItem::Links | ProcessInfoItem::MonitoredBy => {
                "List::from_values(value.into_iter())".into()
            }
            ProcessInfoItem::Monitors => monitor_list("value", tuple, rep),
            ProcessInfoItem::Dictionary => "_read_dictionary(value.downcast_ref::<ActorDictionary>().expect(\"program dictionary\"))".into(),
            ProcessInfoItem::CurrentFunction => current_function(call.elixir, call.item.is_none(), rep),
            ProcessInfoItem::InitialCall => current_function(false, false, rep),
            ProcessInfoItem::GroupLeader | ProcessInfoItem::Status => "value".into(),
            ProcessInfoItem::LastCalls => saved_calls(tuple, rep),
            ProcessInfoItem::Messages => format!(
                "{{ let value = value.downcast::<Vec<ActorMessage>>().expect(\"messages of the program\"); {} }}",
                waiting_messages(tuple, rep)
            ),
            ProcessInfoItem::MessageQueueLen if rep.bigint => "Integer::Small(value as i64)".into(),
            ProcessInfoItem::MessageQueueLen => "value as i64".into(),
        };
        let rendered = format!("crate::ExnShared::new(({label:?}, {value}))");
        let rendered = rep.shapes.convert(&rendered, tuple, element);
        let variant = resources::variant(field);
        write!(
            arms,
            "actor_runtime::ProcessInfoValue::{variant} => {rendered}, "
        )
        .unwrap();
    }
    let (prefix, filter) = if call.item.is_none() {
        (
            "let _unnamed = matches!(_values.first(), Some(actor_runtime::ProcessInfoValue::RegisteredName(None)));",
            ".skip(usize::from(_unnamed))",
        )
    } else {
        ("", "")
    };
    format!(
        "{{ {prefix} List::from_values(_values.into_iter(){filter}.map(|value| match value {{
            {arms}
            _ => unreachable!(\"snapshot returns requested fields\"),
        }})) }}"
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
    let pid = shapes.convert("pid", pid, subject);
    let name = shapes.convert(
        r#"crate::ExnShared::new((name, "nonode@nohost"))"#,
        name,
        subject,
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

fn unsupported_items(fields: &[(ProcessInfoItem, Type)]) -> String {
    ProcessInfoItem::UNSUPPORTED
        .iter()
        .filter(|name| fields.iter().all(|(field, _)| field.label() != **name))
        .map(|name| format!("{name:?}"))
        .collect::<Vec<_>>()
        .join(" | ")
}

/// The list that a program sees of the messages in `value`.
fn waiting_messages(tuple: Type, rep: Representation<'_>) -> String {
    let Some(Shape::Tuple(fields)) = rep.shapes.get(tuple) else {
        unreachable!("process information pair")
    };
    let (Some(Some(item)), Some(message)) = (rep.shapes.list_element(fields[1]), rep.actor_message)
    else {
        // Nothing in the program sends a message.
        return format!("{{ let _ = value; {EMPTY_LIST} }}");
    };
    let message = rep.shapes.convert("message.0", message, item);
    format!("List::from_values(value.into_iter().map(|message| {message}))")
}

fn saved_calls(tuple: Type, rep: Representation<'_>) -> String {
    let shapes = rep.shapes;
    let Some(Shape::Tuple(fields)) = shapes.get(tuple) else {
        unreachable!("process information pair")
    };
    let result = fields[1];
    let (list, item) = shapes
        .alternatives(&result)
        .iter()
        .find_map(|&ty| {
            shapes
                .list_element(ty)
                .flatten()
                .map(|element| (ty, element))
        })
        .expect("last_calls includes a list");
    let mfa = shapes
        .alternatives(&item)
        .iter()
        .copied()
        .find(|&ty| matches!(shapes.get(ty), Some(Shape::Tuple(_))))
        .expect("saved call includes an MFA");
    let atom = |name| shapes.convert(name, Type::ATOM, item);
    let arity = if rep.bigint {
        "Integer::Small(arity as i64)"
    } else {
        "arity as i64"
    };
    let mfa = shapes.convert(
        &format!("crate::ExnShared::new((module, function, {arity}))"),
        mfa,
        item,
    );
    let events = format!(
        "List::from_values(events.into_iter().map(|event| match event {{
        actor_runtime::SavedCall::Function(module, function, arity) => {mfa},
        actor_runtime::SavedCall::Send => {},
        actor_runtime::SavedCall::Receive => {},
        actor_runtime::SavedCall::Timeout => {},
    }}))",
        atom("\"send\""),
        atom("\"receive\""),
        atom("\"timeout\"")
    );
    let enabled = shapes.convert(&events, list, result);
    let disabled = shapes.convert("\"false\"", Type::ATOM, result);
    format!("match value {{Some(events) => {enabled}, None => {disabled}}}")
}

pub(super) fn snapshot_reader<'a>(
    snapshot: &'a super::TypedExpr,
    indices: &std::collections::BTreeMap<&super::FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<super::Mapping<'a>>,
    rep: Representation<'_>,
) {
    // Read each cell under a shared lock order. A repeated field in a
    // single query must return the same value even if the target writes.
    let mut cells = std::collections::BTreeSet::new();
    snapshot.walk(&mut |expr| {
        if let super::ExprKind::Dictionary { cell, .. } = &expr.kind {
            cells.insert(*cell);
        }
    });
    rust.push_str("; let _snapshot = std::cell::OnceCell::new(); let _read_dictionary = |_dictionary: &ActorDictionary| _snapshot.get_or_init(|| { ");
    for cell in cells {
        write!(rust, "let _entry_{cell} = _dictionary.cell_{cell}.lock().unwrap_or_else(|poisoned| poisoned.into_inner()); ").unwrap();
    }
    super::expression(
        snapshot,
        indices,
        rust,
        line,
        mappings,
        Representation {
            reading_process_dictionary: true,
            ..rep
        },
    );
    rust.push_str(" }).clone()");
}

pub(super) fn enter_function(
    rust: &mut String,
    origin: &super::FunctionId,
    rep: Representation<'_>,
) {
    if rep.track_function {
        write!(
            rust,
            "let _active = _actor.enter_function(({:?}, {:?}, {})); ",
            origin.module, origin.name, origin.arity
        )
        .unwrap();
    }
}

fn current_function(elixir: bool, defaults: bool, rep: Representation<'_>) -> String {
    let location = if elixir && defaults {
        r#"if _actor.pid() == _process { ("Elixir.Process", "info", 1) } else { value }"#
    } else if elixir {
        r#"if _actor.pid() == _process { ("Elixir.Process", "info", 2) } else { value }"#
    } else {
        "value"
    };
    let arity = if rep.bigint {
        "Integer::Small(arity as i64)"
    } else {
        "arity as i64"
    };
    format!(
        "{{ let (module, name, arity) = {location}; crate::ExnShared::new((module, name, {arity})) }}"
    )
}
