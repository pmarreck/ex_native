use super::{Adapter, Analyzer, ExprKind, Shape, Type, TypedExpr};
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

pub struct TcpCall {
    pub operation: TcpOperation,
    pub args: Vec<TypedExpr>,
    pub exit_on_close: bool,
    pub success: Type,
    pub error: Option<Type>,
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
        self.record_capability("actor-context", adapter.name);
        let operation = adapter.operation;
        let full_adapter = Adapter::Tcp(adapter);
        let mut exit_on_close = true;
        let socket = self.shapes.tcp_socket();
        if !operation.creates_socket() || operation == Accept {
            self.require_tcp_socket(&args[0])?;
        }
        match operation {
            Listen => {
                self.require_integer(full_adapter, &args[0])?;
                let (ip, flag) = self.tcp_options(args.remove(1), true)?;
                exit_on_close = flag;
                args.extend(ip);
            }
            Connect => {
                self.require_ipv4(&args[0])?;
                self.require_integer(full_adapter, &args[1])?;
                let (_, flag) = self.tcp_options(args.remove(2), false)?;
                exit_on_close = flag;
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
                if !args[1].ty.is_binary() {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "passive gen_tcp.send/2 requires a binary payload",
                        &args[1].span,
                    ));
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
        let success = match operation {
            Listen | Accept | Connect => self.shapes.tuple(vec![Type::ATOM, socket]),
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
                exit_on_close,
                success,
                error,
            }),
        ))
    }

    fn require_tcp_socket(&self, expression: &TypedExpr) -> Result<(), Diagnostic> {
        if matches!(self.shapes.get(expression.ty), Some(Shape::TcpSocket)) {
            return Ok(());
        }
        Err(self.reject("EXN-TYPE", "expected a local TCP socket", &expression.span))
    }

    pub(super) fn require_ipv4(&self, expression: &TypedExpr) -> Result<(), Diagnostic> {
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
    ) -> Result<(Option<TypedExpr>, bool), Diagnostic> {
        let invalid = || {
            self.reject(
                "EXN-ACTOR-UNSUPPORTED",
                "TCP currently requires passive binary raw options. Listen accepts an IPv4 :ip option, and both calls accept :exit_on_close.",
                &expression.span,
            )
        };
        let ExprKind::List { items, tail: None } = expression.kind else {
            return Err(invalid());
        };
        let mut binary = false;
        let mut passive = false;
        let mut exit = true;
        let mut ip = None;
        for item in items {
            match item.kind {
                ExprKind::Atom(value) if value == "binary" => binary = true,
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
                            exit = value == "true";
                        }
                        ("ip", _) if listen && ip.is_none() => {
                            self.require_ipv4(&value)?;
                            ip = Some(value);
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
        Ok((ip, exit))
    }
}
