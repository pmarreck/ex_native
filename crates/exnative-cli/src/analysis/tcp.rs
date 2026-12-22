use super::{Adapter, Analyzer, ExprKind, RaiseOrigin, Shape, TransferKind, Type, TypedExpr};
use crate::diagnostic::{Diagnostic, Span};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum TcpOperation {
    Listen,
    Accept,
    Connect,
    Receive,
    Send,
    Shutdown,
    Port,
    Close,
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub struct TcpAdapter {
    pub operation: TcpOperation,
    pub name: &'static str,
}

impl TcpAdapter {
    pub fn resolve(module: &str, name: &str, arity: usize) -> Option<Self> {
        use TcpOperation::*;
        let (operation, name) = match (module, name, arity) {
            ("gen_tcp", "listen", 2) => (Listen, "gen_tcp.listen/2"),
            ("gen_tcp", "accept", 1) => (Accept, "gen_tcp.accept/1"),
            ("gen_tcp", "accept", 2) => (Accept, "gen_tcp.accept/2"),
            ("gen_tcp", "connect", 3) => (Connect, "gen_tcp.connect/3"),
            ("gen_tcp", "connect", 4) => (Connect, "gen_tcp.connect/4"),
            ("gen_tcp", "recv", 2) => (Receive, "gen_tcp.recv/2"),
            ("gen_tcp", "recv", 3) => (Receive, "gen_tcp.recv/3"),
            ("gen_tcp", "send", 2) => (Send, "gen_tcp.send/2"),
            ("gen_tcp", "shutdown", 2) => (Shutdown, "gen_tcp.shutdown/2"),
            ("inet", "port", 1) => (Port, "inet.port/1"),
            ("gen_tcp", "close", 1) => (Close, "gen_tcp.close/1"),
            _ => return None,
        };
        Some(Self { operation, name })
    }
}

impl TcpOperation {
    pub fn suspends(self) -> bool {
        matches!(
            self,
            Self::Accept | Self::Connect | Self::Receive | Self::Send
        )
    }

    pub fn creates_socket(self) -> bool {
        matches!(self, Self::Listen | Self::Accept | Self::Connect)
    }
}

/// The literal options of a listen or connect call that change its socket.
#[derive(Clone, Copy)]
pub struct TcpOptions {
    pub exit_on_close: bool,
    /// Only listen takes it.
    pub reuseaddr: bool,
}

impl Default for TcpOptions {
    /// What OTP does without them.
    fn default() -> Self {
        Self {
            exit_on_close: true,
            reuseaddr: false,
        }
    }
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub enum IpFamily {
    Inet,
    Inet6,
}

impl IpFamily {
    /// The family that a call's options name. OTP takes the first of several.
    pub(super) fn named(options: &TypedExpr) -> Option<Self> {
        let ExprKind::List { items, .. } = &options.kind else {
            return None;
        };
        items.iter().find_map(|item| match &item.kind {
            ExprKind::Atom(name) if name == "inet" => Some(Self::Inet),
            ExprKind::Atom(name) if name == "inet6" => Some(Self::Inet6),
            _ => None,
        })
    }

    /// The family of a call's socket, and whether the address has the other
    /// one. The address decides the family that no option names.
    pub(super) fn settle(named: Option<Self>, address: Option<Self>) -> (Self, bool) {
        let family = named.or(address).unwrap_or(Self::Inet);
        (family, address.is_some_and(|address| address != family))
    }
}

pub struct TcpCall {
    pub operation: TcpOperation,
    /// The call's arguments, and after them its exit if `exits` is set.
    pub args: Vec<TypedExpr>,
    pub options: TcpOptions,
    /// Set when the socket or the address is IPv6, or the host may be a name. As
    /// in OTP, the call then exits with :badarg for an address or a listen port
    /// out of range, or for a term that is no host. An IPv4 call raises an
    /// ArgumentError for them instead.
    exits: bool,
    /// Set when the options name another family than the address has.
    pub mismatched: bool,
    /// The family of the addresses that a connect call looks up, when its host
    /// may be a name.
    pub lookup: Option<IpFamily>,
    pub success: Type,
    pub error: Option<Type>,
}

impl TcpCall {
    /// The arguments to evaluate, and the exit for those that OTP refuses.
    pub fn arguments(&self) -> (&[TypedExpr], Option<&TypedExpr>) {
        split_exit(&self.args, self.exits)
    }
}

/// Separates the arguments of a call from the exit that follows them.
pub(super) fn split_exit(args: &[TypedExpr], exits: bool) -> (&[TypedExpr], Option<&TypedExpr>) {
    match args.split_last() {
        Some((exit, args)) if exits => (args, Some(exit)),
        _ => (args, None),
    }
}

impl Analyzer<'_> {
    pub(super) fn lower_tcp(
        &mut self,
        adapter: TcpAdapter,
        mut args: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        use TcpOperation::*;
        if self.target != super::Target::Actor {
            return Err(self.actor_error(adapter.name, span));
        }
        if adapter.operation == Port && self.udp_families(args[0].ty).is_some() {
            return self.lower_either_udp_port(adapter.name, args, span);
        }
        self.record_capability("actor-context", adapter.name);
        let operation = adapter.operation;
        let full_adapter = Adapter::Tcp(adapter);
        let mut options = TcpOptions::default();
        let (mut named, mut address) = (None, None);
        let mut may_be_name = false;
        if !operation.creates_socket() || operation == Accept {
            self.require_tcp_socket(&args[0])?;
        }
        match operation {
            Listen => {
                self.require_integer(full_adapter, &args[0])?;
                named = IpFamily::named(&args[1]);
                let (ip, given) = self.tcp_options(args.remove(1), true)?;
                options = given;
                if let Some((ip, family)) = ip {
                    address = Some(family);
                    args.push(ip);
                }
            }
            Connect => {
                named = IpFamily::named(&args[2]);
                may_be_name = self.is_named_host(args[0].ty, named.is_some());
                if may_be_name {
                    self.record_capability("host-lookup", adapter.name);
                    self.record_capability("tcp-host-connect", adapter.name);
                } else {
                    address = Some(self.require_ip(&args[0], named)?);
                }
                self.require_integer(full_adapter, &args[1])?;
                (_, options) = self.tcp_options(args.remove(2), false)?;
                if let Some(timeout) = args.get(2) {
                    self.require_socket_timeout(timeout)?;
                }
            }
            Accept => {
                if let Some(timeout) = args.get(1) {
                    self.require_socket_timeout(timeout)?;
                }
            }
            Receive => {
                self.require_integer(full_adapter, &args[1])?;
                if let Some(timeout) = args.get(2) {
                    self.require_socket_timeout(timeout)?;
                }
            }
            Send => {
                // OTP takes any term here and answers :einval for one that is
                // not iodata, so no payload type is an error.
                if !args[1].ty.is_binary() {
                    self.record_capability("iodata", adapter.name);
                }
            }
            Shutdown => {
                if !matches!(&args[1].kind, ExprKind::Atom(mode)
                    if matches!(mode.as_str(), "read" | "write" | "read_write"))
                {
                    return Err(self.reject(
                        "EXN-ACTOR-UNSUPPORTED",
                        "gen_tcp.shutdown/2 requires :read, :write, or :read_write",
                        &args[1].span,
                    ));
                }
            }
            Port | Close => {}
        }
        let (family, mismatched) = IpFamily::settle(named, address);
        let exits = mismatched || may_be_name || family == IpFamily::Inet6;
        if exits {
            let exit = self.badarg_exit(&args[0], span);
            args.push(exit);
        }
        let success = match operation {
            Listen | Connect => {
                let socket = self.shapes.tcp_socket(family == IpFamily::Inet6);
                self.shapes.tuple(vec![Type::ATOM, socket])
            }
            // An accepted socket has the family of its listener.
            Accept => self.shapes.tuple(vec![Type::ATOM, args[0].ty]),
            Receive => self.shapes.tuple(vec![Type::ATOM, Type::Binary]),
            Port => self.shapes.tuple(vec![Type::ATOM, Type::Integer]),
            Send | Shutdown | Close => Type::ATOM,
        };
        let error = (operation != Close).then(|| self.shapes.tuple(vec![Type::ATOM, Type::ATOM]));
        let result = error.map_or(success, |error| {
            self.shapes.union_with_tags([
                (success, (!success.is_atom()).then_some("ok")),
                (error, Some("error")),
            ])
        });
        Ok((
            result,
            ExprKind::Tcp(TcpCall {
                operation,
                args,
                options,
                exits,
                mismatched,
                lookup: may_be_name.then_some(family),
                success,
                error,
            }),
        ))
    }

    fn require_tcp_socket(&self, expression: &TypedExpr) -> Result<(), Diagnostic> {
        let sockets = self.shapes.alternatives(&expression.ty);
        if sockets
            .iter()
            .all(|&ty| matches!(self.shapes.get(ty), Some(Shape::TcpSocket)))
        {
            return Ok(());
        }
        Err(self.reject("EXN-TYPE", "expected a local TCP socket", &expression.span))
    }

    /// The exit for an address or a port that OTP refuses. The call makes it
    /// once it has evaluated all of its arguments.
    pub(super) fn badarg_exit(&mut self, argument: &TypedExpr, span: &Span) -> TypedExpr {
        let id = format!("{}.badarg", argument.id);
        let reason = TypedExpr {
            id: format!("{id}.reason"),
            span: span.clone(),
            ty: self.shapes.atom("badarg"),
            kind: ExprKind::Atom("badarg".into()),
        };
        self.observed_exits.insert(reason.ty);
        let origin = self
            .caught_stack_layout
            .and_then(|_| self.source_origin())
            .map(RaiseOrigin::Call);
        TypedExpr {
            id,
            span: span.clone(),
            ty: Type::ATOM,
            kind: ExprKind::Transfer(TransferKind::Exit, Box::new(reason), origin),
        }
    }

    /// The family of an address, which its size decides. The diagnostic for
    /// any other term describes the family that the options name.
    pub(super) fn require_ip(
        &self,
        expression: &TypedExpr,
        named: Option<IpFamily>,
    ) -> Result<IpFamily, Diagnostic> {
        let parts = match self.shapes.get(expression.ty) {
            Some(Shape::Tuple(parts)) if parts.iter().all(|ty| ty.is_integer()) => parts.len(),
            _ => 0,
        };
        match (parts, named) {
            (8, _) => Ok(IpFamily::Inet6),
            (4, _) | (_, None | Some(IpFamily::Inet)) => {
                self.require_ipv4(expression)?;
                Ok(IpFamily::Inet)
            }
            (_, Some(IpFamily::Inet6)) => Err(self.reject(
                "EXN-TYPE",
                "expected an IPv6 address as an eight-integer tuple",
                &expression.span,
            )),
        }
    }

    fn require_ipv4(&self, expression: &TypedExpr) -> Result<(), Diagnostic> {
        if matches!(self.shapes.get(expression.ty), Some(Shape::Tuple(fields))
            if fields.len() == 4 && fields.iter().all(|ty| ty.is_integer()))
        {
            return Ok(());
        }
        Err(self.reject(
            "EXN-TYPE",
            "expected an IPv4 address as a four-integer tuple",
            &expression.span,
        ))
    }

    pub(super) fn require_socket_timeout(&self, expression: &TypedExpr) -> Result<(), Diagnostic> {
        if expression.ty.is_integer()
            || matches!(&expression.kind, ExprKind::Atom(value) if value == "infinity")
        {
            return Ok(());
        }
        Err(self.reject(
            "EXN-TYPE",
            "expected a socket timeout in milliseconds or :infinity",
            &expression.span,
        ))
    }

    fn tcp_options(
        &self,
        expression: TypedExpr,
        listen: bool,
    ) -> Result<(Option<(TypedExpr, IpFamily)>, TcpOptions), Diagnostic> {
        let named = IpFamily::named(&expression);
        let invalid = || {
            let family = match named {
                None | Some(IpFamily::Inet) => "IPv4",
                Some(IpFamily::Inet6) => "IPv6",
            };
            self.reject(
                "EXN-ACTOR-UNSUPPORTED",
                format!(
                    "TCP currently requires passive binary raw options. Listen accepts an {family} :ip option and a literal boolean :reuseaddr, and both calls accept a literal boolean :exit_on_close."
                ),
                &expression.span,
            )
        };
        let ExprKind::List { items, tail: None } = expression.kind else {
            return Err(invalid());
        };
        let mut binary = false;
        let mut passive = false;
        let mut options = TcpOptions::default();
        let mut ip = None;
        for item in items {
            match item.kind {
                ExprKind::Atom(value) if value == "binary" => binary = true,
                ExprKind::Atom(value) if matches!(value.as_str(), "inet" | "inet6") => {}
                ExprKind::Tuple(fields) => {
                    let [key, value] = <[_; 2]>::try_from(fields).map_err(|_| invalid())?;
                    let ExprKind::Atom(key) = key.kind else {
                        return Err(invalid());
                    };
                    match (key.as_str(), &value.kind) {
                        ("active", ExprKind::Atom(value)) if value == "false" => passive = true,
                        ("packet", ExprKind::Atom(value)) if value == "raw" => {}
                        ("packet", ExprKind::Integer(0)) => {}
                        ("exit_on_close", ExprKind::Atom(value))
                            if matches!(value.as_str(), "true" | "false") =>
                        {
                            options.exit_on_close = value == "true";
                        }
                        ("reuseaddr", ExprKind::Atom(value))
                            if listen && matches!(value.as_str(), "true" | "false") =>
                        {
                            options.reuseaddr = value == "true";
                        }
                        ("ip", _) if listen && ip.is_none() => {
                            let family = self.require_ip(&value, named)?;
                            ip = Some((value, family));
                        }
                        _ => return Err(invalid()),
                    }
                }
                _ => return Err(invalid()),
            }
        }
        if !binary || !passive {
            return Err(invalid());
        }
        Ok((ip, options))
    }
}
