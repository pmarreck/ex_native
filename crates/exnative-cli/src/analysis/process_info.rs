use super::{Analyzer, ExprKind, Type, TypedExpr};
use crate::diagnostic::Diagnostic;

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum ProcessInfoItem {
    RegisteredName,
    TrapExit,
    Links,
    MonitoredBy,
    MessageQueueLen,
}

impl ProcessInfoItem {
    const ALL: [Self; 5] = [
        Self::RegisteredName,
        Self::TrapExit,
        Self::Links,
        Self::MonitoredBy,
        Self::MessageQueueLen,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::RegisteredName => "registered_name",
            Self::TrapExit => "trap_exit",
            Self::Links => "links",
            Self::MonitoredBy => "monitored_by",
            Self::MessageQueueLen => "message_queue_len",
        }
    }
}

pub struct ProcessInfoCall {
    pub pid: Box<TypedExpr>,
    pub item: Box<TypedExpr>,
    pub fields: Vec<(ProcessInfoItem, Type)>,
    pub unregistered: Option<Type>,
    pub elixir: bool,
}

impl Analyzer<'_> {
    pub(super) fn process_information(
        &mut self,
        pid: TypedExpr,
        item: TypedExpr,
        elixir: bool,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let items = if let ExprKind::Atom(name) = &item.kind {
            let Some(field) = ProcessInfoItem::ALL
                .into_iter()
                .find(|field| field.label() == name)
            else {
                return Err(self.reject(
                    "EXN-ACTOR-UNSUPPORTED",
                    "unsupported process information item",
                    &item.span,
                ));
            };
            vec![field]
        } else if self.shapes.is_list_domain(item.ty) {
            return Err(self.reject(
                "EXN-ACTOR-UNSUPPORTED",
                "process information lists need a native snapshot adapter",
                &item.span,
            ));
        } else {
            ProcessInfoItem::ALL.into()
        };
        let pid_type = self.shapes.actor_pid();
        let mut results = vec![Type::Atom];
        let mut fields = Vec::new();
        let mut unregistered = None;
        for item in items {
            let value = match item {
                ProcessInfoItem::RegisteredName => {
                    let empty = self.shapes.list(None);
                    unregistered = Some(empty);
                    if elixir {
                        self.shapes.union([Type::Atom, empty])
                    } else {
                        results.push(empty);
                        Type::Atom
                    }
                }
                ProcessInfoItem::TrapExit => Type::Atom,
                ProcessInfoItem::Links | ProcessInfoItem::MonitoredBy => {
                    self.shapes.list(Some(pid_type))
                }
                ProcessInfoItem::MessageQueueLen => Type::Integer,
            };
            let tuple = self.shapes.tuple(vec![Type::Atom, value]);
            results.push(tuple);
            fields.push((item, tuple));
        }
        let result = self.shapes.union(results);
        Ok((
            result,
            ExprKind::ProcessInfo(ProcessInfoCall {
                pid: Box::new(pid),
                item: Box::new(item),
                fields,
                unregistered,
                elixir,
            }),
        ))
    }
}
