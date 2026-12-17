#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum EnvOp {
    Get,
    GetDefault,
    GetAll,
    ErlangGet,
    ErlangGetDefault,
    ErlangGetAll,
    Fetch,
    FetchBang,
    Put { erlang: bool, options: bool },
    Batch { erlang: bool, options: bool },
    Delete { erlang: bool, options: bool },
    Load { erlang: bool },
    Unload { erlang: bool },
    Suspend,
    Resume,
}

impl EnvOp {
    #[cfg(feature = "independent")]
    pub(crate) fn uses_options(self) -> bool {
        match self {
            Self::Put { options, .. }
            | Self::Batch { options, .. }
            | Self::Delete { options, .. } => options,
            Self::Get
            | Self::GetDefault
            | Self::GetAll
            | Self::ErlangGet
            | Self::ErlangGetDefault
            | Self::ErlangGetAll
            | Self::Fetch
            | Self::FetchBang
            | Self::Load { .. }
            | Self::Unload { .. }
            | Self::Suspend
            | Self::Resume => false,
        }
    }
    pub fn resolve(name: &str, arity: usize) -> Option<Self> {
        Some(match (name, arity) {
            ("get_env", 2) => Self::Get,
            ("get_env", 3) => Self::GetDefault,
            ("get_all_env", 1) => Self::GetAll,
            ("fetch_env", 2) => Self::Fetch,
            ("fetch_env!", 2) => Self::FetchBang,
            ("put_env", 3 | 4) => Self::Put {
                erlang: false,
                options: arity == 4,
            },
            ("put_all_env", 1 | 2) => Self::Batch {
                erlang: false,
                options: arity == 2,
            },
            ("delete_env", 2 | 3) => Self::Delete {
                erlang: false,
                options: arity == 3,
            },
            ("load", 1) => Self::Load { erlang: false },
            ("unload", 1) => Self::Unload { erlang: false },
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Get => "Application.get_env/2",
            Self::GetDefault => "Application.get_env/3",
            Self::GetAll => "Application.get_all_env/1",
            Self::ErlangGet => "application.get_env/2",
            Self::ErlangGetDefault => "application.get_env/3",
            Self::ErlangGetAll => "application.get_all_env/1",
            Self::Fetch => "Application.fetch_env/2",
            Self::FetchBang => "Application.fetch_env!/2",
            Self::Put { erlang, options } => match (erlang, options) {
                (false, false) => "Application.put_env/3",
                (false, true) => "Application.put_env/4",
                (true, false) => "application.set_env/3",
                (true, true) => "application.set_env/4",
            },
            Self::Batch { erlang, options } => match (erlang, options) {
                (false, false) => "Application.put_all_env/1",
                (false, true) => "Application.put_all_env/2",
                (true, false) => "application.set_env/1",
                (true, true) => "application.set_env/2",
            },
            Self::Delete { erlang, options } => match (erlang, options) {
                (false, false) => "Application.delete_env/2",
                (false, true) => "Application.delete_env/3",
                (true, false) => "application.unset_env/2",
                (true, true) => "application.unset_env/3",
            },
            Self::Load { erlang: false } => "Application.load/1",
            Self::Load { erlang: true } => "application.load/1",
            Self::Unload { erlang: false } => "Application.unload/1",
            Self::Unload { erlang: true } => "application.unload/1",
            Self::Suspend => "sys.suspend/1",
            Self::Resume => "sys.resume/1",
        }
    }
}
