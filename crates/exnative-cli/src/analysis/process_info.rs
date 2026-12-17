use super::app_env::EnvKey;
use super::dictionary::{DictOp, DictionaryKey};
use super::{Analyzer, ExprKind, Type, TypedExpr};
use crate::diagnostic::Diagnostic;
use crate::shapes::Shape;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProcessInfoItem {
    RegisteredName,
    TrapExit,
    Links,
    MonitoredBy,
    Monitors,
    GroupLeader,
    MessageQueueLen,
    LastCalls,
    Dictionary,
    Status,
    CurrentFunction,
    InitialCall,
}

impl ProcessInfoItem {
    const ALL: [Self; 12] = [
        Self::RegisteredName,
        Self::TrapExit,
        Self::Links,
        Self::MonitoredBy,
        Self::Monitors,
        Self::GroupLeader,
        Self::MessageQueueLen,
        Self::LastCalls,
        Self::Dictionary,
        Self::Status,
        Self::CurrentFunction,
        Self::InitialCall,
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
            Self::LastCalls => "last_calls",
            Self::Dictionary => "dictionary",
            Self::Status => "status",
            Self::CurrentFunction => "current_function",
            Self::InitialCall => "initial_call",
        }
    }

    pub const UNSUPPORTED: &[&str] = &[
        "async_dist",
        "backtrace",
        "binary",
        "catchlevel",
        "current_location",
        "current_stacktrace",
        "error_handler",
        "fullsweep_after",
        "garbage_collection",
        "garbage_collection_info",
        "heap_size",
        "label",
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
    /// The item `{dictionary, Key}` with a literal key: one entry of the
    /// process's dictionary, `{{dictionary, Key}, Value}`, with `undefined`
    /// for a key the process has not stored.
    pub dictionary: Option<DictionaryItem>,
    /// The same typed cell reads as get/0, evaluated on the requested actor.
    pub snapshot: Option<Box<TypedExpr>>,
}

pub struct DictionaryItem {
    pub cell: usize,
    /// The cell's layout, and the value the result holds: the layout, or
    /// `undefined`.
    pub layout: Type,
    pub value: Type,
    /// The result's `{{dictionary, Key}, Value}` tuple.
    pub tuple: Type,
}

impl Analyzer<'_> {
    pub(super) fn process_information(
        &mut self,
        pid: TypedExpr,
        item: TypedExpr,
        elixir: bool,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        if let ExprKind::Tuple(parts) = &item.kind
            && let [tag, key] = parts.as_slice()
            && matches!(&tag.kind, ExprKind::Atom(name) if name == "dictionary")
        {
            let key = DictionaryKey::from_literal(key).ok_or_else(|| {
                self.reject(
                    "EXN-ACTOR-UNSUPPORTED",
                    "process information item {:dictionary, key} needs a literal key: an atom, integer, binary, or tuple of those",
                    &key.span,
                )
            })?;
            return Ok(self.process_dictionary_information(pid, item, key, elixir));
        }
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
        let mut snapshot = None;
        let span = &item.span;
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
                ProcessInfoItem::CurrentFunction | ProcessInfoItem::InitialCall => {
                    self.record_capability("actor-location", "erlang.process_info/2");
                    self.shapes
                        .tuple(vec![Type::ATOM, Type::ATOM, Type::Integer])
                }
                ProcessInfoItem::Dictionary => {
                    let read = self.dictionary_snapshot(DictOp::ErlangGetAll, None, span);
                    let ty = read.ty;
                    snapshot = Some(Box::new(read));
                    ty
                }
                ProcessInfoItem::Status => {
                    self.record_capability("actor-status", "erlang.process_info/2");
                    Type::ATOM
                }
                ProcessInfoItem::LastCalls => {
                    self.record_capability("actor-saved-calls", "erlang.process_info/2");
                    let mfa = self
                        .shapes
                        .tuple(vec![Type::ATOM, Type::ATOM, Type::Integer]);
                    let event = self.shapes.union([Type::ATOM, mfa]);
                    let entries = self.shapes.list(Some(event));
                    self.shapes.union([Type::ATOM, entries])
                }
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
                dictionary: None,
                snapshot,
            }),
        ))
    }

    /// `process_info(Pid, {dictionary, Key})`: the key's cell, read from
    /// the process's dictionary at run time.
    fn process_dictionary_information(
        &mut self,
        pid: TypedExpr,
        item: TypedExpr,
        key: DictionaryKey,
        elixir: bool,
    ) -> (Type, ExprKind) {
        let env_key = EnvKey::Dictionary(key);
        let cell = self.dictionary_cell(env_key.clone());
        let stored = self
            .env
            .writes
            .get(&env_key)
            .is_some_and(|writes| !writes.is_empty())
            || self.env_layouts.contains_key(&env_key);
        self.record_capability("process-dictionary", "erlang.process_info/2");
        let layout = self.dictionary_layout(&env_key, cell);
        let value = if stored {
            self.shapes.union([layout, Type::ATOM])
        } else {
            Type::ATOM
        };
        let tuple = self.shapes.tuple(vec![item.ty, value]);
        let result = self.shapes.union([Type::ATOM, tuple]);
        (
            result,
            ExprKind::ProcessInfo(ProcessInfoCall {
                pid: Box::new(pid),
                item: Box::new(item),
                fields: Vec::new(),
                unregistered: None,
                list: None,
                elixir,
                snapshot: None,
                dictionary: Some(DictionaryItem {
                    cell,
                    layout,
                    value,
                    tuple,
                }),
            }),
        )
    }

    /// Whether a value of `ty`, or an element of it as an item list (which
    /// is flat), can be a two-element tuple led by an atom, such as
    /// `{dictionary, Key}`.
    fn may_hold_dictionary_item(&self, ty: Type) -> bool {
        let tuple = |ty: Type| {
            self.shapes.alternatives(&ty).iter().any(|&member| {
                matches!(self.shapes.get(member), Some(Shape::Tuple(fields)) if fields.len() == 2 && fields[0].is_atom())
            })
        };
        tuple(ty)
            || self.shapes.alternatives(&ty).iter().any(|&member| {
                matches!(self.shapes.get(member), Some(Shape::List(Some(element))) if tuple(*element))
            })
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
            // `{dictionary, Key}` is supported on its own, above.
            ExprKind::Tuple(_) => Err(self.reject(
                "EXN-ACTOR-UNSUPPORTED",
                "process information item {:dictionary, key} is supported alone, not in an item list",
                &value.span,
            )),
            // The run time checks an item computed at run time and rejects
            // an invalid one as BEAM does, but it does not read
            // `{dictionary, Key}`, which BEAM answers.
            _ if self.may_hold_dictionary_item(value.ty) => Err(self.reject(
                "EXN-ACTOR-UNSUPPORTED",
                "process information item {:dictionary, key} computed at run time is not supported; write the tuple with a literal key",
                &value.span,
            )),
            _ => Ok(ProcessInfoItem::ALL.into()),
        }
    }
}
