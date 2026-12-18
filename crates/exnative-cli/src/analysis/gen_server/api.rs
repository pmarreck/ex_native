//! The two public APIs use the same message protocol. Keep the API
//! at the call site: exit reasons describe the original invocation.
use super::{Analyzer, Diagnostic, ExprKind, FunctionId, RequestKind, Span, Type, TypedExpr};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Api {
    Elixir,
    Erlang,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Action {
    Start { linked: bool },
    Call,
    Cast,
    Reply,
    Stop,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Operation {
    pub label: &'static str,
    api: Api,
    action: Action,
}

impl Operation {
    pub fn resolve(id: &FunctionId) -> Option<Self> {
        if !matches!(id.module.as_str(), "GenServer" | "gen_server") {
            return None;
        }
        use Action::*;
        use Api::*;
        macro_rules! signatures {
            ($($api:ident $module:literal $name:literal $arity:literal => $action:expr),+ $(,)?) => {
                match (id.module.as_str(), id.name.as_str(), id.arity) {
                    $(($module, $name, $arity) => Some(Self {
                        label: concat!($module, ".", $name, "/", $arity),
                        api: $api,
                        action: $action,
                    }),)+
                    _ => None,
                }
            };
        }
        signatures! {
            Elixir "GenServer" "start" 2 => Start { linked: false },
            Elixir "GenServer" "start" 3 => Start { linked: false },
            Elixir "GenServer" "start_link" 2 => Start { linked: true },
            Elixir "GenServer" "start_link" 3 => Start { linked: true },
            Elixir "GenServer" "call" 2 => Call,
            Elixir "GenServer" "call" 3 => Call,
            Elixir "GenServer" "cast" 2 => Cast,
            Elixir "GenServer" "reply" 2 => Reply,
            Elixir "GenServer" "stop" 1 => Stop,
            Elixir "GenServer" "stop" 2 => Stop,
            Elixir "GenServer" "stop" 3 => Stop,
            Erlang "gen_server" "start" 3 => Start { linked: false },
            Erlang "gen_server" "start" 4 => Start { linked: false },
            Erlang "gen_server" "start_link" 3 => Start { linked: true },
            Erlang "gen_server" "start_link" 4 => Start { linked: true },
            Erlang "gen_server" "call" 2 => Call,
            Erlang "gen_server" "call" 3 => Call,
            Erlang "gen_server" "cast" 2 => Cast,
            Erlang "gen_server" "reply" 2 => Reply,
            Erlang "gen_server" "stop" 1 => Stop,
            Erlang "gen_server" "stop" 3 => Stop,
        }
    }

    pub(in crate::analysis) fn lower(
        self,
        analyzer: &mut Analyzer<'_>,
        mut args: std::vec::IntoIter<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let first = args.next().expect("resolved server operation");
        match self.action {
            Action::Start { linked } => {
                let (registration, module) = if self.api == Api::Erlang && args.len() == 3 {
                    (Some(first), args.next().expect("callback module"))
                } else {
                    (None, first)
                };
                let argument = args.next().expect("initializer argument");
                let name = match self.api {
                    Api::Elixir => analyzer.gen_server_name(args.next())?,
                    Api::Erlang => {
                        analyzer.otp_registration(registration, args.next().expect("options"))?
                    }
                };
                analyzer.gen_server_start(module, argument, name, self.api, linked, span)
            }
            Action::Reply => analyzer.server_reply(first, args.next().expect("reply"), self.label),
            Action::Stop => analyzer.server_stop(self.api, first, args.next(), args.next(), span),
            Action::Call | Action::Cast => {
                let kind = if self.action == Action::Call {
                    RequestKind::Call
                } else {
                    RequestKind::Cast
                };
                analyzer.server_request(
                    self.api,
                    kind,
                    first,
                    args.next().expect("request"),
                    args.next(),
                    span,
                )
            }
        }
    }
}

impl Analyzer<'_> {
    fn otp_registration(
        &self,
        registration: Option<TypedExpr>,
        options: TypedExpr,
    ) -> Result<Option<TypedExpr>, Diagnostic> {
        if !matches!(&options.kind, ExprKind::List { items, tail: None } if items.is_empty()) {
            return Err(self.reject(
                "EXN-GENSERVER",
                "gen_server startup requires an empty OTP options list",
                &options.span,
            ));
        }
        let Some(registration) = registration else {
            return Ok(None);
        };
        let invalid = || {
            self.reject(
                "EXN-GENSERVER",
                "expected a local gen_server registration {:local, atom}",
                &registration.span,
            )
        };
        let ExprKind::Tuple(fields) = registration.kind else {
            return Err(invalid());
        };
        let [local, name]: [_; 2] = fields.try_into().map_err(|_| invalid())?;
        if !matches!(local.kind, ExprKind::Atom(tag) if tag == "local") || !name.ty.is_atom() {
            return Err(invalid());
        }
        Ok(Some(name))
    }
}
