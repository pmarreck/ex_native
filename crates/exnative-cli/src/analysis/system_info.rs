use super::{Analyzer, ExprKind, Type, TypedExpr};
use crate::diagnostic::Diagnostic;

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub enum SystemInfoItem {
    Endian,
    OtpRelease,
    Schedulers,
    SchedulersOnline,
}

impl SystemInfoItem {
    const ALL: [Self; 4] = [
        Self::Endian,
        Self::OtpRelease,
        Self::Schedulers,
        Self::SchedulersOnline,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Endian => "endian",
            Self::OtpRelease => "otp_release",
            Self::Schedulers => "schedulers",
            Self::SchedulersOnline => "schedulers_online",
        }
    }

    fn resolve(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|item| item.key() == key)
    }
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub enum SystemInfoQuery {
    Erlang,
    Elixir(SystemInfoItem),
}

impl SystemInfoQuery {
    pub(super) fn resolve(module: &str, name: &str, arity: usize) -> Option<Self> {
        let item = match (module, name, arity) {
            ("erlang", "system_info", 1) => return Some(Self::Erlang),
            ("System", "endianness", 0) => SystemInfoItem::Endian,
            ("System", "otp_release", 0) => SystemInfoItem::OtpRelease,
            ("System", "schedulers", 0) => SystemInfoItem::Schedulers,
            ("System", "schedulers_online", 0) => SystemInfoItem::SchedulersOnline,
            _ => return None,
        };
        Some(Self::Elixir(item))
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Erlang => "erlang.system_info/1",
            Self::Elixir(SystemInfoItem::Endian) => "System.endianness/0",
            Self::Elixir(SystemInfoItem::OtpRelease) => "System.otp_release/0",
            Self::Elixir(SystemInfoItem::Schedulers) => "System.schedulers/0",
            Self::Elixir(SystemInfoItem::SchedulersOnline) => "System.schedulers_online/0",
        }
    }
}

pub struct SystemInfoCall {
    pub item: Option<Box<TypedExpr>>,
    pub values: Vec<(SystemInfoItem, Type)>,
}

impl Analyzer<'_> {
    pub(super) fn system_information(
        &mut self,
        query: SystemInfoQuery,
        item: Option<TypedExpr>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let fields = match (&query, &item) {
            (SystemInfoQuery::Elixir(field), None) => vec![*field],
            (SystemInfoQuery::Erlang, Some(item)) => {
                if let ExprKind::Atom(key) = &item.kind {
                    let Some(field) = SystemInfoItem::resolve(key) else {
                        return Err(self.reject(
                            "EXN-ERTS-UNSUPPORTED",
                            "system information item has no native adapter",
                            &item.span,
                        ));
                    };
                    vec![field]
                } else if self.shapes.alternatives(&item.ty).contains(&Type::Atom) {
                    SystemInfoItem::ALL.into()
                } else {
                    Vec::new()
                }
            }
            _ => unreachable!("resolved system information arity"),
        };
        let values: Vec<_> = fields
            .into_iter()
            .map(|field| {
                let ty = match field {
                    SystemInfoItem::Endian => Type::Atom,
                    SystemInfoItem::OtpRelease if query == SystemInfoQuery::Erlang => {
                        self.record_capability("typed-list", query.name());
                        self.shapes.list(Some(Type::Integer))
                    }
                    SystemInfoItem::OtpRelease => Type::Binary,
                    SystemInfoItem::Schedulers | SystemInfoItem::SchedulersOnline => Type::Integer,
                };
                (field, ty)
            })
            .collect();
        let ty = if values.is_empty() {
            Type::Atom
        } else {
            self.shapes.union(values.iter().map(|&(_, ty)| ty))
        };
        Ok((
            ty,
            ExprKind::SystemInfo(SystemInfoCall {
                item: item.map(Box::new),
                values,
            }),
        ))
    }
}
