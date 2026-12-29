use super::TypedExpr;
use super::given_options::GivenOptions;
use super::tcp::{IpFamily, split_exit};
use super::{Adapter, Analyzer, ExprKind, MatchFailure, SocketMessages, SocketOption, Type};
use crate::analysis::Capability;
use crate::diagnostic::{Diagnostic, Span};
use crate::shapes::Shape;

/// The options that OTP lets gen_udp.open/2 take.
const UDP: &[SocketOption] = &[
    SocketOption::Active,
    SocketOption::Buffer,
    SocketOption::ReceiveBuffer,
    SocketOption::ReuseAddress,
    SocketOption::SendBuffer,
];

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub enum UdpOperation {
    Open,
    Port,
    Send,
    Receive,
    /// Makes another process the socket's owner.
    Give,
    Close,
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub struct UdpAdapter {
    pub operation: UdpOperation,
    pub name: &'static str,
}

impl UdpAdapter {
    pub fn resolve(name: &str, arity: usize) -> Option<Self> {
        use UdpOperation::*;
        let (operation, name) = match (name, arity) {
            ("open", 2) => (Open, "gen_udp.open/2"),
            ("send", 4) => (Send, "gen_udp.send/4"),
            ("recv", 2) => (Receive, "gen_udp.recv/2"),
            ("recv", 3) => (Receive, "gen_udp.recv/3"),
            ("controlling_process", 2) => (Give, "gen_udp.controlling_process/2"),
            ("close", 1) => (Close, "gen_udp.close/1"),
            _ => return None,
        };
        Some(Self { operation, name })
    }
}

impl UdpOperation {
    pub fn suspends(self) -> bool {
        matches!(self, Self::Send | Self::Receive)
    }
}

pub struct UdpCall {
    pub operation: UdpOperation,
    /// The call's arguments, and after them its exit if `exits` is set.
    pub args: Vec<TypedExpr>,
    /// Only open takes them.
    pub options: GivenOptions,
    /// Set when the socket or the address may be IPv6, or the host a name. As in
    /// OTP, open and send then exit with :badarg for an address out of range,
    /// open for a port out of range, and send for a term that is no host. An
    /// IPv4 call raises an ArgumentError for them instead. A new owner of a
    /// closed socket makes the call raise a MatchError.
    exits: bool,
    /// Set when the options to open name another family than the address has.
    pub mismatched: bool,
    /// Set when the host to send to may be a name.
    pub lookup: bool,
    /// What the new socket sends its owner.
    pub messages: Option<SocketMessages>,
    pub success: Type,
    pub error: Option<Type>,
}

impl UdpCall {
    /// The arguments to evaluate, and the exit for those that OTP refuses.
    pub fn arguments(&self) -> (&[TypedExpr], Option<&TypedExpr>) {
        split_exit(&self.args, self.exits)
    }
}

impl Analyzer<'_> {
    pub(super) fn lower_udp(
        &mut self,
        adapter: UdpAdapter,
        mut args: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        use UdpOperation::*;
        if self.target != super::Target::Actor || !cfg!(any(unix, windows)) {
            return Err(self.actor_error(adapter.name, span));
        }
        self.record_capability(Capability::ACTOR_CONTEXT, adapter.name);
        let operation = adapter.operation;
        let sockets = match operation {
            Open => Vec::new(),
            _ => self.udp_families(args[0].ty).ok_or_else(|| {
                self.reject("EXN-TYPE", "expected a local UDP socket", &args[0].span)
            })?,
        };
        let mut options = GivenOptions(Vec::new());
        let mut messages = None;
        let mut mismatched = false;
        let mut exits = false;
        let mut lookup = false;
        let payload = match operation {
            Open => {
                self.require_integer(Adapter::Udp(adapter), &args[0])?;
                let named = IpFamily::named(&args[1]);
                let ip;
                (ip, options) = self.udp_options(args.remove(1), named)?;
                let address = ip.map(|(ip, family)| {
                    args.push(ip);
                    family
                });
                let family;
                (family, mismatched) = IpFamily::settle(named, address);
                exits = mismatched || family == IpFamily::Inet6;
                let socket = self.shapes.udp_socket(family == IpFamily::Inet6);
                messages = self.messages_of_new(&options, socket, adapter.name);
                Some(socket)
            }
            Port => Some(Type::Integer),
            Send => {
                lookup = self.is_named_host(args[1].ty, true);
                let addresses = if lookup {
                    self.record_capability(Capability::HOST_LOOKUP, adapter.name);
                    Vec::new()
                } else {
                    self.require_destination(&args[1], &sockets)?
                };
                self.require_integer(Adapter::Udp(adapter), &args[2])?;
                // OTP takes any term here and answers :einval for one that is
                // not iodata, so no payload type is an error.
                if !args[3].ty.is_binary() {
                    self.record_capability(Capability::IODATA, adapter.name);
                }
                exits = lookup || sockets != [IpFamily::Inet] || addresses != [IpFamily::Inet];
                None
            }
            Receive => {
                self.require_integer(Adapter::Udp(adapter), &args[1])?;
                if let Some(timeout) = args.get(2) {
                    self.require_socket_timeout(timeout)?;
                }
                // As in OTP, an IPv6 socket reports an IPv4 sender's address
                // as an IPv6 one, so the socket alone decides its size.
                let peer = self.ip_tuple(&sockets);
                Some(self.shapes.tuple(vec![peer, Type::Integer, Type::Binary]))
            }
            Give => {
                self.require_local_pid(&args[1])?;
                exits = true;
                None
            }
            Close => None,
        };
        if exits {
            let exit = if operation == Give {
                self.failed_option(&args[0], span)
            } else {
                self.badarg_exit(&args[0], span)
            };
            args.push(exit);
        }
        let success = payload.map_or(Type::ATOM, |payload| {
            self.shapes.tuple(vec![Type::ATOM, payload])
        });
        let error = (operation != Close).then(|| self.shapes.tuple(vec![Type::ATOM, Type::ATOM]));
        let result = error.map_or(success, |error| {
            self.shapes
                .union_with_tags([(success, payload.map(|_| "ok")), (error, Some("error"))])
        });
        Ok((
            result,
            ExprKind::Udp(UdpCall {
                operation,
                args,
                options,
                exits,
                mismatched,
                lookup,
                messages,
                success,
                error,
            }),
        ))
    }

    /// What OTP raises for a new owner of a closed socket. It matches the
    /// answer for an option of the socket on success.
    fn failed_option(&mut self, argument: &TypedExpr, span: &Span) -> TypedExpr {
        let id = format!("{}.option", argument.id);
        let atom = |analyzer: &mut Self, name: &str| TypedExpr {
            id: format!("{id}.{name}"),
            span: span.clone(),
            ty: analyzer.shapes.atom(name),
            kind: ExprKind::Atom(name.into()),
        };
        let answer = ["error", "einval"].map(|name| atom(self, name));
        let answer = TypedExpr {
            id: format!("{id}.answer"),
            span: span.clone(),
            ty: self.shapes.tuple(vec![Type::ATOM, Type::ATOM]),
            kind: ExprKind::Tuple(answer.into()),
        };
        let failure = MatchFailure::Assignment(Some(span.clone()));
        let (ty, kind) = self.case_expression(vec![answer], Vec::new(), false, failure);
        TypedExpr {
            id,
            span: span.clone(),
            ty,
            kind,
        }
    }

    /// Lowers inet.port/1 for a socket whose family only the running program
    /// knows. The dispatcher has recorded that call as a TCP one. A program
    /// has a TCP socket only from a gen_tcp call, which would have recorded
    /// the capability first.
    pub(super) fn lower_either_udp_port(
        &mut self,
        name: &'static str,
        args: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let capabilities = &mut self.reachability.capabilities;
        if capabilities
            .get(&Capability::TCP)
            .is_some_and(|path| path.ends_with(&[name.to_owned(), "tcp".to_owned()]))
        {
            capabilities.remove(&Capability::TCP);
        }
        let adapter = UdpAdapter {
            operation: UdpOperation::Port,
            name,
        };
        self.record_capability(Capability::UDP, name);
        self.lower_udp(adapter, args, span)
    }

    /// The families that a UDP socket of this type may have, or None if it
    /// may be another term.
    pub(super) fn udp_families(&self, ty: Type) -> Option<Vec<IpFamily>> {
        let sockets = self.shapes.alternatives(&ty).iter();
        let family = |&socket| match self.shapes.get(socket) {
            Some(Shape::UdpSocket) if self.shapes.is_ipv6_socket(socket) => Some(IpFamily::Inet6),
            Some(Shape::UdpSocket) => Some(IpFamily::Inet),
            _ => None,
        };
        sockets.map(family).collect()
    }

    /// The families that the address to send to may have. The diagnostic for
    /// any other term describes the socket's own family.
    fn require_destination(
        &self,
        address: &TypedExpr,
        sockets: &[IpFamily],
    ) -> Result<Vec<IpFamily>, Diagnostic> {
        let family = |&ty| match self.shapes.get(ty) {
            Some(Shape::Tuple(parts)) if parts.iter().all(|ty| ty.is_integer()) => {
                match parts.len() {
                    4 => Some(IpFamily::Inet),
                    8 => Some(IpFamily::Inet6),
                    _ => None,
                }
            }
            _ => None,
        };
        let addresses = self.shapes.alternatives(&address.ty).iter();
        match addresses.map(family).collect() {
            Some(families) => Ok(families),
            None => Ok(vec![self.require_ip(address, sockets.first().copied())?]),
        }
    }

    /// The address to open a socket on with its family, and the options that
    /// change the socket.
    fn udp_options(
        &self,
        expression: TypedExpr,
        named: Option<IpFamily>,
    ) -> Result<(Option<(TypedExpr, IpFamily)>, GivenOptions), Diagnostic> {
        let invalid = || {
            let family = match named {
                None | Some(IpFamily::Inet) => "IPv4",
                Some(IpFamily::Inet6) => "IPv6",
            };
            self.reject(
                "EXN-ACTOR-UNSUPPORTED",
                format!(
                    "UDP currently requires a literal :binary option with an optional {family} :ip, an optional literal :active of true, false, :once or an integer from -32768 to 32767, an optional literal boolean :reuseaddr and optional literal integers :buffer, :recbuf and :sndbuf"
                ),
                &expression.span,
            )
        };
        let ExprKind::List { items, tail: None } = expression.kind else {
            return Err(invalid());
        };
        let mut binary = false;
        let mut options = GivenOptions::default();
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
                        ("mode", ExprKind::Atom(value)) if value == "binary" => binary = true,
                        ("ip", _) if ip.is_none() => {
                            let family = self.require_ip(&value, named)?;
                            ip = Some((value, family));
                        }
                        (key, value) => options.set(key, value, UDP).ok_or_else(invalid)?,
                    }
                }
                _ => return Err(invalid()),
            }
        }
        if !binary {
            return Err(invalid());
        }
        Ok((ip, options))
    }
}
