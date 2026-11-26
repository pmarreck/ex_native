use super::{Adapter, Analyzer, ExprKind, Type, TypedExpr};
use crate::diagnostic::{Diagnostic, Span};
use crate::shapes::Shape;

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub enum UdpOperation {
    Open,
    Port,
    Send,
    Receive,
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
    pub args: Vec<TypedExpr>,
    pub success: Type,
    pub error: Option<Type>,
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
        self.record_capability("actor-context", adapter.name);
        let operation = adapter.operation;
        if operation != Open && !matches!(self.shapes.get(args[0].ty), Some(Shape::UdpSocket)) {
            return Err(self.reject("EXN-TYPE", "expected a local UDP socket", &args[0].span));
        }
        match operation {
            Open => {
                self.require_integer(Adapter::Udp(adapter), &args[0])?;
                let ip = self.udp_options(args.remove(1))?;
                args.extend(ip);
            }
            Send => {
                self.require_ipv4(&args[1])?;
                self.require_integer(Adapter::Udp(adapter), &args[2])?;
                if args[3].ty != Type::Binary {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "passive gen_udp.send/4 requires a binary payload",
                        &args[3].span,
                    ));
                }
            }
            Receive => {
                self.require_integer(Adapter::Udp(adapter), &args[1])?;
                if let Some(timeout) = args.get(2) {
                    self.require_socket_timeout(timeout)?;
                }
            }
            Port | Close => {}
        }
        let payload = match operation {
            Open => Some(self.shapes.udp_socket()),
            Port => Some(Type::Integer),
            Receive => {
                let ip = self.shapes.tuple(vec![Type::Integer; 4]);
                Some(self.shapes.tuple(vec![ip, Type::Integer, Type::Binary]))
            }
            Send | Close => None,
        };
        let success = payload.map_or(Type::Atom, |payload| {
            self.shapes.tuple(vec![Type::Atom, payload])
        });
        let error = (operation != Close).then(|| self.shapes.tuple(vec![Type::Atom, Type::Atom]));
        let result = error.map_or(success, |error| {
            self.shapes
                .union_with_tags([(success, payload.map(|_| "ok")), (error, Some("error"))])
        });
        Ok((
            result,
            ExprKind::Udp(UdpCall {
                operation,
                args,
                success,
                error,
            }),
        ))
    }

    fn udp_options(&self, expression: TypedExpr) -> Result<Option<TypedExpr>, Diagnostic> {
        let invalid = || {
            self.reject(
                "EXN-ACTOR-UNSUPPORTED",
                "UDP currently requires literal :binary and active: false options with an optional IPv4 :ip",
                &expression.span,
            )
        };
        let ExprKind::List { items, tail: None } = expression.kind else {
            return Err(invalid());
        };
        let mut binary = false;
        let mut passive = false;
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
                        ("ip", _) if ip.is_none() => {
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
        Ok(ip)
    }
}
