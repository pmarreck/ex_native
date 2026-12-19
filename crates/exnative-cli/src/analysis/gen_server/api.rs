//! The two public APIs use the same message protocol. Keep the API
//! at the call site: exit reasons describe the original invocation.
use super::{Analyzer, Diagnostic, ExprKind, FunctionId, RequestKind, Span, Type, TypedExpr};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Api {
    Elixir,
    Erlang,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::analysis) enum Relation {
    Unlinked,
    Linked,
    Monitored,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Action {
    Start(Relation),
    Call,
    MultiCall,
    Cast,
    Reply,
    System(RequestKind),
    Stop,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Operation {
    pub label: &'static str,
    api: Api,
    action: Action,
}

impl Operation {
    /// Only startup accepts a callback module. Erlang's named variants
    /// put the registration tuple before it. Both the source role pass
    /// and lowering must agree on the position.
    pub(crate) fn callback_index(self, arity: usize) -> Option<usize> {
        match self.action {
            Action::Start(_) => Some(usize::from(self.api == Api::Erlang && arity == 4)),
            Action::MultiCall
            | Action::Call
            | Action::Cast
            | Action::Reply
            | Action::Stop
            | Action::System(_) => None,
        }
    }

    pub fn resolve(id: &FunctionId) -> Option<Self> {
        if !matches!(id.module.as_str(), "GenServer" | "gen_server" | "sys") {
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
            Erlang "sys" "terminate" 2 => System(RequestKind::Terminate),
            Erlang "sys" "terminate" 3 => System(RequestKind::Terminate),
            Erlang "sys" "replace_state" 2 => System(RequestKind::ReplaceState),
            Erlang "sys" "replace_state" 3 => System(RequestKind::ReplaceState),
            Erlang "sys" "get_state" 1 => System(RequestKind::GetState),
            Erlang "sys" "get_state" 2 => System(RequestKind::GetState),
            Erlang "sys" "suspend" 2 => System(RequestKind::Suspend),
            Erlang "sys" "resume" 2 => System(RequestKind::Resume),
            Elixir "GenServer" "start" 2 => Start(Relation::Unlinked),
            Elixir "GenServer" "start" 3 => Start(Relation::Unlinked),
            Elixir "GenServer" "start_link" 2 => Start(Relation::Linked),
            Elixir "GenServer" "start_link" 3 => Start(Relation::Linked),
            Elixir "GenServer" "call" 2 => Call,
            Elixir "GenServer" "call" 3 => Call,
            Elixir "GenServer" "multi_call" 2 => MultiCall,
            Elixir "GenServer" "multi_call" 3 => MultiCall,
            Elixir "GenServer" "multi_call" 4 => MultiCall,
            Elixir "GenServer" "cast" 2 => Cast,
            Elixir "GenServer" "reply" 2 => Reply,
            Elixir "GenServer" "stop" 1 => Stop,
            Elixir "GenServer" "stop" 2 => Stop,
            Elixir "GenServer" "stop" 3 => Stop,
            Erlang "gen_server" "start" 3 => Start(Relation::Unlinked),
            Erlang "gen_server" "start" 4 => Start(Relation::Unlinked),
            Erlang "gen_server" "start_link" 3 => Start(Relation::Linked),
            Erlang "gen_server" "start_link" 4 => Start(Relation::Linked),
            Erlang "gen_server" "start_monitor" 3 => Start(Relation::Monitored),
            Erlang "gen_server" "start_monitor" 4 => Start(Relation::Monitored),
            Erlang "gen_server" "call" 2 => Call,
            Erlang "gen_server" "call" 3 => Call,
            Erlang "gen_server" "multi_call" 2 => MultiCall,
            Erlang "gen_server" "multi_call" 3 => MultiCall,
            Erlang "gen_server" "multi_call" 4 => MultiCall,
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
            Action::Start(relation) => {
                let (registration, module) = if self.callback_index(args.len() + 1) == Some(1) {
                    (Some(first), args.next().expect("callback module"))
                } else {
                    (None, first)
                };
                let argument = args.next().expect("initializer argument");
                let mut options = analyzer.start_options(self.api, registration, args.next())?;
                analyzer.prepare_directory(&mut options)?;
                analyzer.gen_server_start(module, argument, options, self.api, relation, span)
            }
            Action::System(RequestKind::Terminate) => analyzer.server_request(
                self.api,
                RequestKind::Terminate,
                first,
                args.next().expect("reason"),
                args.next(),
                span,
            ),
            Action::System(RequestKind::ReplaceState) => analyzer.replace_state(
                first,
                args.next().expect("state function"),
                args.next(),
                span,
            ),
            Action::System(kind) => analyzer.system_request(kind, first, args.next(), span),
            Action::Reply => analyzer.server_reply(first, args.next().expect("reply"), self.label),
            Action::MultiCall => analyzer.multi_call(self.api, first, args, span),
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
    pub(in crate::analysis) fn system_request(
        &mut self,
        kind: RequestKind,
        destination: TypedExpr,
        timeout: Option<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let name = kind.system_command().expect("system operation");
        if self.target != crate::analysis::Target::Actor {
            return Err(self.reject(
                "EXN-TARGET",
                format!("sys.{name} requires the actor target; build with --actor"),
                span,
            ));
        }
        let command = TypedExpr {
            id: format!("{}.{name}", destination.id),
            span: span.clone(),
            ty: Type::ATOM,
            kind: ExprKind::Atom(name.into()),
        };
        self.server_request(Api::Erlang, kind, destination, command, timeout, span)
    }

    fn otp_registration(
        &self,
        registration: Option<TypedExpr>,
    ) -> Result<Option<TypedExpr>, Diagnostic> {
        let Some(registration) = registration else {
            return Ok(None);
        };
        if registration.first_tuple_atom() == Some("via") {
            return Ok(Some(registration));
        }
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

#[derive(Default)]
pub struct StartOptions {
    pub directory: Option<Box<super::Directory>>,
    pub name: Option<TypedExpr>,
    pub timeout: Option<TypedExpr>,
    pub timeout_first: bool,
}

impl Analyzer<'_> {
    fn start_options(
        &self,
        api: Api,
        registration: Option<TypedExpr>,
        options: Option<TypedExpr>,
    ) -> Result<StartOptions, Diagnostic> {
        let mut parsed = StartOptions {
            name: self.otp_registration(registration)?,
            ..StartOptions::default()
        };
        let Some(options) = options else {
            return Ok(parsed);
        };
        let unsupported = || {
            self.reject(
                "EXN-GENSERVER",
                match api {
                    Api::Elixir => {
                        "GenServer startup accepts an optional local atom name and timeout"
                    }
                    Api::Erlang => "gen_server startup accepts an optional timeout",
                },
                &options.span,
            )
        };
        let ExprKind::List { items, tail: None } = options.kind else {
            return Err(unsupported());
        };
        for option in items {
            let ExprKind::Tuple(fields) = option.kind else {
                return Err(unsupported());
            };
            let [key, value]: [_; 2] = fields.try_into().map_err(|_| unsupported())?;
            let ExprKind::Atom(key) = key.kind else {
                return Err(unsupported());
            };
            match key.as_str() {
                "name"
                    if api == Api::Elixir
                        && parsed.name.is_none()
                        && (value.ty.is_atom() || value.first_tuple_atom() == Some("via")) =>
                {
                    parsed.name = Some(value);
                }
                "timeout" if parsed.timeout.is_none() => {
                    self.server_timeout(&value)?;
                    parsed.timeout_first = parsed.name.is_none();
                    parsed.timeout = Some(value);
                }
                _ => return Err(unsupported()),
            }
        }
        Ok(parsed)
    }

    pub(super) fn server_timeout(&self, timeout: &TypedExpr) -> Result<(), Diagnostic> {
        if self
            .shapes
            .alternatives(&timeout.ty)
            .iter()
            .any(|kind| !matches!(kind, Type::Integer | Type::Atom(_)))
        {
            return Err(self.reject(
                "EXN-GENSERVER",
                "expected a timeout in milliseconds or :infinity",
                &timeout.span,
            ));
        }
        Ok(())
    }
}
