use super::{Analyzer, ExprKind, Type, TypedExpr};
use crate::diagnostic::Diagnostic;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProcessInfoItem {
    RegisteredName,
    TrapExit,
    Links,
    MonitoredBy,
    Monitors,
    GroupLeader,
    MessageQueueLen,
}

impl ProcessInfoItem {
    const ALL: [Self; 7] = [
        Self::RegisteredName,
        Self::TrapExit,
        Self::Links,
        Self::MonitoredBy,
        Self::Monitors,
        Self::GroupLeader,
        Self::MessageQueueLen,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::RegisteredName => "registered_name",
            Self::TrapExit => "trap_exit",
            Self::Links => "links",
            Self::MonitoredBy => "monitored_by",
            Self::Monitors => "monitors",
            Self::GroupLeader => "group_leader",
            Self::MessageQueueLen => "message_queue_len",
        }
    }

    pub const UNSUPPORTED: &[&str] = &[
        "async_dist",
        "backtrace",
        "binary",
        "catchlevel",
        "current_function",
        "current_location",
        "current_stacktrace",
        "dictionary",
        "error_handler",
        "fullsweep_after",
        "garbage_collection",
        "garbage_collection_info",
        "heap_size",
        "initial_call",
        "label",
        "last_calls",
        "magic_ref",
        "max_heap_size",
        "memory",
        "message_queue_data",
        "messages",
        "min_bin_vheap_size",
        "min_heap_size",
        "parent",
        "priority",
        "priority_messages",
        "reductions",
        "sequential_trace_token",
        "stack_size",
        "status",
        "suspending",
        "total_heap_size",
        "trace",
    ];
}

pub struct ProcessInfoCall {
    pub pid: Box<TypedExpr>,
    pub item: Box<TypedExpr>,
    pub fields: Vec<(ProcessInfoItem, Type)>,
    pub unregistered: Option<Type>,
    pub list: Option<Type>,
    pub elixir: bool,
}

impl Analyzer<'_> {
    pub(super) fn process_information(
        &mut self,
        pid: TypedExpr,
        item: TypedExpr,
        elixir: bool,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let list = self.shapes.is_list_domain(item.ty);
        let items = match &item.kind {
            ExprKind::List { items, tail: None } if list => {
                let mut fields = Vec::new();
                for item in items {
                    for field in self.process_information_items(item)? {
                        if !fields.contains(&field) {
                            fields.push(field);
                        }
                    }
                }
                fields
            }
            _ => self.process_information_items(&item)?,
        };
        let pid_type = self.shapes.actor_pid();
        let mut results = vec![Type::ATOM];
        let mut fields = Vec::new();
        let mut unregistered = None;
        for item in items {
            let value = match item {
                ProcessInfoItem::RegisteredName => {
                    let empty = self.shapes.list(None);
                    unregistered = Some(empty);
                    if elixir || list {
                        self.shapes.union([Type::ATOM, empty])
                    } else {
                        results.push(empty);
                        Type::ATOM
                    }
                }
                ProcessInfoItem::TrapExit => Type::ATOM,
                ProcessInfoItem::Links | ProcessInfoItem::MonitoredBy => {
                    self.shapes.list(Some(pid_type))
                }
                ProcessInfoItem::Monitors => {
                    let name = self.shapes.tuple(vec![Type::ATOM, Type::ATOM]);
                    let subject = self.shapes.union([pid_type, name]);
                    let monitor = self
                        .shapes
                        .tagged_tuple(vec![Type::ATOM, subject], "process");
                    self.shapes.list(Some(monitor))
                }
                ProcessInfoItem::GroupLeader => {
                    self.record_capability("process-group-leader", "erlang.process_info/2");
                    pid_type
                }
                ProcessInfoItem::MessageQueueLen => Type::Integer,
            };
            let tuple = self.shapes.tuple(vec![Type::ATOM, value]);
            fields.push((item, tuple));
        }
        let list = list.then(|| {
            let element =
                (!fields.is_empty()).then(|| self.shapes.union(fields.iter().map(|&(_, ty)| ty)));
            self.shapes.list(element)
        });
        match list {
            Some(list) => results.push(list),
            None => results.extend(fields.iter().map(|&(_, ty)| ty)),
        }
        let result = self.shapes.union(results);
        Ok((
            result,
            ExprKind::ProcessInfo(ProcessInfoCall {
                pid: Box::new(pid),
                item: Box::new(item),
                fields,
                unregistered,
                list,
                elixir,
            }),
        ))
    }

    fn process_information_items(
        &self,
        value: &TypedExpr,
    ) -> Result<Vec<ProcessInfoItem>, Diagnostic> {
        match &value.kind {
            ExprKind::Atom(name) if ProcessInfoItem::UNSUPPORTED.contains(&name.as_str()) => {
                Err(self.reject(
                    "EXN-ACTOR-UNSUPPORTED",
                    "unsupported process information item",
                    &value.span,
                ))
            }
            ExprKind::Atom(name) => Ok(ProcessInfoItem::ALL
                .into_iter()
                .filter(|field| field.label() == name)
                .collect()),
            _ => Ok(ProcessInfoItem::ALL.into()),
        }
    }
}
