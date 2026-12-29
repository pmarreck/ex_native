use super::app_env::EnvKey;
use super::dictionary::{DictOp, DictionaryKey};
use super::{Analyzer, ExprKind, Type, TypedExpr};
use crate::analysis::Capability;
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
    Messages,
    LastCalls,
    Dictionary,
    Status,
    CurrentFunction,
    InitialCall,
    ErrorHandler,
    Priority,
    TotalHeapSize,
    HeapSize,
    StackSize,
    Reductions,
    GarbageCollection,
    Suspending,
}

impl ProcessInfoItem {
    // OTP's default order. An unnamed process omits the first pair.
    const DEFAULTS: [Self; 17] = [
        Self::RegisteredName,
        Self::CurrentFunction,
        Self::InitialCall,
        Self::Status,
        Self::MessageQueueLen,
        Self::Links,
        Self::Dictionary,
        Self::TrapExit,
        Self::ErrorHandler,
        Self::Priority,
        Self::GroupLeader,
        Self::TotalHeapSize,
        Self::HeapSize,
        Self::StackSize,
        Self::Reductions,
        Self::GarbageCollection,
        Self::Suspending,
    ];

    /// What an item known only at run time can ask for. The messages are not
    /// among them: every such call would then return the type of all messages.
    fn all() -> impl Iterator<Item = Self> {
        Self::DEFAULTS
            .into_iter()
            .chain([Self::MonitoredBy, Self::Monitors, Self::LastCalls])
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::ErrorHandler => "error_handler",
            Self::Priority => "priority",
            Self::TotalHeapSize => "total_heap_size",
            Self::HeapSize => "heap_size",
            Self::StackSize => "stack_size",
            Self::Reductions => "reductions",
            Self::GarbageCollection => "garbage_collection",
            Self::Suspending => "suspending",
            Self::RegisteredName => "registered_name",
            Self::TrapExit => "trap_exit",
            Self::Links => "links",
            Self::MonitoredBy => "monitored_by",
            Self::Monitors => "monitors",
            Self::GroupLeader => "group_leader",
            Self::MessageQueueLen => "message_queue_len",
            Self::Messages => "messages",
            Self::LastCalls => "last_calls",
            Self::Dictionary => "dictionary",
            Self::Status => "status",
            Self::CurrentFunction => "current_function",
            Self::InitialCall => "initial_call",
        }
    }

    /// `messages` is supported where the program names it.
    pub const UNSUPPORTED: &[&str] = &[
        "async_dist",
        "backtrace",
        "binary",
        "catchlevel",
        "current_location",
        "current_stacktrace",
        "fullsweep_after",
        "garbage_collection_info",
        "label",
        "magic_ref",
        "max_heap_size",
        "memory",
        "message_queue_data",
        "messages",
        "min_bin_vheap_size",
        "min_heap_size",
        "parent",
        "priority_messages",
        "sequential_trace_token",
        "trace",
    ];
}

pub struct ProcessInfoCall {
    pub pid: Box<TypedExpr>,
    pub item: Option<Box<TypedExpr>>,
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
        item: Option<TypedExpr>,
        elixir: bool,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let Some(item) = item else {
            return self.process_fields(pid, None, elixir, true, ProcessInfoItem::DEFAULTS.into());
        };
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
        self.process_fields(pid, Some(item), elixir, list, items)
    }

    fn process_fields(
        &mut self,
        pid: TypedExpr,
        item: Option<TypedExpr>,
        elixir: bool,
        list: bool,
        items: Vec<ProcessInfoItem>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let pid_type = self.shapes.actor_pid();
        let mut results = vec![Type::ATOM];
        let mut fields = Vec::new();
        let mut unregistered = None;
        let mut snapshot = None;
        let span = item.as_ref().map_or(&pid.span, |item| &item.span);
        let adapter = if item.is_some() {
            "erlang.process_info/2"
        } else {
            "erlang.process_info/1"
        };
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
                ProcessInfoItem::ErrorHandler
                | ProcessInfoItem::Priority
                | ProcessInfoItem::TrapExit => Type::ATOM,
                ProcessInfoItem::HeapSize | ProcessInfoItem::TotalHeapSize => Type::Integer,
                ProcessInfoItem::StackSize | ProcessInfoItem::Reductions => {
                    self.record_capability(Capability::ACTOR_LOCATION, adapter);
                    Type::Integer
                }
                ProcessInfoItem::Suspending => self.shapes.list(None),
                ProcessInfoItem::GarbageCollection => {
                    let option = self.shapes.union([Type::ATOM, Type::Integer]);
                    let fields = crate::shapes::HEAP_LIMIT_KEYS
                        .into_iter()
                        .map(|key| {
                            let ty = if key == "size" {
                                Type::Integer
                            } else {
                                Type::ATOM
                            };
                            (key.to_owned(), ty)
                        })
                        .collect();
                    let limits =
                        self.shapes
                            .map_literal(Some((Type::ATOM, option)), Some(fields), false);
                    let value = self.shapes.union([limits, Type::Integer]);
                    let pair = self.shapes.tuple(vec![Type::ATOM, value]);
                    self.shapes.list(Some(pair))
                }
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
                    self.record_capability(Capability::PROCESS_GROUP_LEADER, adapter);
                    pid_type
                }
                ProcessInfoItem::MessageQueueLen => Type::Integer,
                ProcessInfoItem::Messages => self.shapes.list(self.actor_message),
                ProcessInfoItem::CurrentFunction | ProcessInfoItem::InitialCall => {
                    self.record_capability(Capability::ACTOR_LOCATION, adapter);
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
                    self.record_capability(Capability::ACTOR_STATUS, adapter);
                    Type::ATOM
                }
                ProcessInfoItem::LastCalls => {
                    self.record_capability(Capability::ACTOR_SAVED_CALLS, adapter);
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
                item: item.map(Box::new),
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
        self.record_capability(Capability::PROCESS_DICTIONARY, "erlang.process_info/2");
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
                item: Some(Box::new(item)),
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
            ExprKind::Atom(name) if name == ProcessInfoItem::Messages.label() => {
                Ok(vec![ProcessInfoItem::Messages])
            }
            ExprKind::Atom(name) if ProcessInfoItem::UNSUPPORTED.contains(&name.as_str()) => {
                Err(self.reject(
                    "EXN-ACTOR-UNSUPPORTED",
                    "unsupported process information item",
                    &value.span,
                ))
            }
            ExprKind::Atom(name) => Ok(ProcessInfoItem::all()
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
            _ => Ok(ProcessInfoItem::all().collect()),
        }
    }
}
