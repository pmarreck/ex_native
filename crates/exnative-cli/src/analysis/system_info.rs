use super::{Analyzer, ExprKind, Type, TypedExpr};
use crate::analysis::Capability;
use crate::diagnostic::Diagnostic;

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub enum SystemInfoItem {
    Endian,
    OtpRelease,
    Schedulers,
    SchedulersOnline,
    OperatingSystem,
    ProcessId(ProcessIdFormat),
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub enum ProcessIdFormat {
    Characters,
    System,
    LegacySystem,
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
            Self::OperatingSystem => "os_type",
            Self::ProcessId(_) => "os_pid",
        }
    }

    fn resolve(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|item| item.key() == key)
    }
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub enum SystemInfoQuery {
    Erlang,
    Fixed(SystemInfoItem),
}

impl SystemInfoQuery {
    pub(super) fn resolve(module: &str, name: &str, arity: usize) -> Option<Self> {
        let item = match (module, name, arity) {
            ("erlang", "system_info", 1) => return Some(Self::Erlang),
            ("os", "type", 0) => SystemInfoItem::OperatingSystem,
            ("os", "getpid", 0) => SystemInfoItem::ProcessId(ProcessIdFormat::Characters),
            ("System", "pid", 0) => SystemInfoItem::ProcessId(ProcessIdFormat::System),
            ("System", "get_pid", 0) => SystemInfoItem::ProcessId(ProcessIdFormat::LegacySystem),
            ("System", "endianness", 0) => SystemInfoItem::Endian,
            ("System", "otp_release", 0) => SystemInfoItem::OtpRelease,
            ("System", "schedulers", 0) => SystemInfoItem::Schedulers,
            ("System", "schedulers_online", 0) => SystemInfoItem::SchedulersOnline,
            _ => return None,
        };
        Some(Self::Fixed(item))
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Erlang => "erlang.system_info/1",
            Self::Fixed(SystemInfoItem::Endian) => "System.endianness/0",
            Self::Fixed(SystemInfoItem::OtpRelease) => "System.otp_release/0",
            Self::Fixed(SystemInfoItem::Schedulers) => "System.schedulers/0",
            Self::Fixed(SystemInfoItem::SchedulersOnline) => "System.schedulers_online/0",
            Self::Fixed(SystemInfoItem::OperatingSystem) => "os.type/0",
            Self::Fixed(SystemInfoItem::ProcessId(ProcessIdFormat::Characters)) => "os.getpid/0",
            Self::Fixed(SystemInfoItem::ProcessId(ProcessIdFormat::System)) => "System.pid/0",
            Self::Fixed(SystemInfoItem::ProcessId(ProcessIdFormat::LegacySystem)) => {
                "System.get_pid/0"
            }
        }
    }
}

pub struct SystemInfoCall {
    pub item: Option<Box<TypedExpr>>,
    pub values: Vec<(SystemInfoItem, Type)>,
}

pub struct WorkingDirectory {
    pub ok: Type,
    pub error: Type,
    pub warning: Option<Type>,
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub enum HomeDirectory {
    Startup,
    Optional,
    Required,
}

impl HomeDirectory {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Startup => "init.get_argument/1",
            Self::Optional => "System.user_home/0",
            Self::Required => "System.user_home!/0",
        }
    }
}

impl Analyzer<'_> {
    pub(super) fn home_directory(
        &mut self,
        query: HomeDirectory,
        argument: Option<TypedExpr>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let found = if query == HomeDirectory::Startup {
            let argument = argument.expect("resolved init.get_argument/1 arity");
            if !matches!(&argument.kind, ExprKind::Atom(option) if option == "home") {
                return Err(self.reject(
                    "EXN-ERTS-UNSUPPORTED",
                    "native init.get_argument/1 supports the literal :home argument",
                    &argument.span,
                ));
            }
            self.record_capability(Capability::OS_ENVIRONMENT, query.name());
            self.record_capability(Capability::TYPED_LIST, query.name());
            let characters = self.shapes.list(Some(Type::Integer));
            let arguments = self.shapes.list(Some(characters));
            let occurrences = self.shapes.list(Some(arguments));
            self.shapes
                .tagged_tuple(vec![Type::ATOM, occurrences], "ok")
        } else {
            self.record_capability(Capability::HOME_DIRECTORY_BINARY, query.name());
            Type::Binary
        };
        let ty = if query == HomeDirectory::Required {
            self.record_capability(Capability::RAISE, query.name());
            found
        } else {
            self.shapes.union([found, Type::ATOM])
        };
        Ok((ty, ExprKind::HomeDirectory { query, found }))
    }

    pub(super) fn working_directory(&mut self, binary: bool, adapter: &str) -> (Type, ExprKind) {
        let (path, warning) = if binary {
            self.record_capability(Capability::WORKING_DIRECTORY_BINARY, adapter);
            (Type::Binary, None)
        } else {
            self.record_capability(Capability::TYPED_LIST, adapter);
            let warning = self
                .shapes
                .tagged_tuple(vec![Type::ATOM, Type::ATOM], "error");
            let warning = self.shapes.tagged_tuple(vec![Type::ATOM, warning], "ok");
            (self.shapes.list(Some(Type::Integer)), Some(warning))
        };
        let ok = self.shapes.tagged_tuple(vec![Type::ATOM, path], "ok");
        let error = self
            .shapes
            .tagged_tuple(vec![Type::ATOM, Type::ATOM], "error");
        let ty = self.shapes.union([ok, error].into_iter().chain(warning));
        (
            ty,
            ExprKind::WorkingDirectory(WorkingDirectory { ok, error, warning }),
        )
    }

    pub(super) fn system_information(
        &mut self,
        query: SystemInfoQuery,
        item: Option<TypedExpr>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let fields = match (&query, &item) {
            (SystemInfoQuery::Fixed(field), None) => vec![*field],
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
                } else if self
                    .shapes
                    .alternatives(&item.ty)
                    .iter()
                    .any(|member| member.is_atom())
                {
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
                    SystemInfoItem::Endian => Type::ATOM,
                    SystemInfoItem::OtpRelease if query == SystemInfoQuery::Erlang => {
                        self.record_capability(Capability::TYPED_LIST, query.name());
                        self.shapes.list(Some(Type::Integer))
                    }
                    SystemInfoItem::OtpRelease => Type::Binary,
                    SystemInfoItem::Schedulers | SystemInfoItem::SchedulersOnline => Type::Integer,
                    SystemInfoItem::OperatingSystem => {
                        self.shapes.tuple(vec![Type::ATOM, Type::ATOM])
                    }
                    SystemInfoItem::ProcessId(ProcessIdFormat::Characters) => {
                        self.record_capability(Capability::TYPED_LIST, query.name());
                        self.shapes.list(Some(Type::Integer))
                    }
                    SystemInfoItem::ProcessId(_) => {
                        self.record_capability(Capability::OS_PROCESS_ID_BINARY, query.name());
                        Type::Binary
                    }
                };
                (field, ty)
            })
            .collect();
        let ty = if values.is_empty() {
            Type::ATOM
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
