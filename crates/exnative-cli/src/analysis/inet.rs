//! The :inet calls that report a socket's addresses and statistics, and those
//! that look up a host's addresses.
use super::tcp::IpFamily;
use super::{Analyzer, ExprKind, Shape, Type, TypedExpr};
use crate::analysis::Capability;
use crate::diagnostic::{Diagnostic, Span};

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub enum InetOperation {
    SocketName,
    PeerName,
    /// The first address of a host.
    Address,
    /// All of them.
    Addresses,
    /// How much a socket has sent and received.
    Statistics,
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub struct InetAdapter {
    pub operation: InetOperation,
    pub name: &'static str,
}

impl InetAdapter {
    pub fn resolve(name: &str, arity: usize) -> Option<Self> {
        use InetOperation::*;
        let (operation, name) = match (name, arity) {
            ("sockname", 1) => (SocketName, "inet.sockname/1"),
            ("peername", 1) => (PeerName, "inet.peername/1"),
            ("getstat", 1) => (Statistics, "inet.getstat/1"),
            ("getstat", 2) => (Statistics, "inet.getstat/2"),
            ("getaddr", 2) => (Address, "inet.getaddr/2"),
            ("getaddr", 3) => (Address, "inet.getaddr/3"),
            ("getaddrs", 2) => (Addresses, "inet.getaddrs/2"),
            ("getaddrs", 3) => (Addresses, "inet.getaddrs/3"),
            _ => return None,
        };
        Some(Self { operation, name })
    }
}

pub struct InetCall {
    pub operation: InetOperation,
    pub args: Vec<TypedExpr>,
    /// The tuple that stands for an address, or a union of both sizes. A call
    /// for statistics finds none.
    pub address: Option<Type>,
    pub success: Type,
    pub error: Type,
    /// Set when the host may be a name, which the system may have to look up.
    pub suspends: bool,
}

impl Analyzer<'_> {
    pub(super) fn lower_inet(
        &mut self,
        adapter: InetAdapter,
        args: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        use InetOperation::*;
        if self.target != super::Target::Actor {
            return Err(self.actor_error(adapter.name, span));
        }
        let operation = adapter.operation;
        let mut suspends = false;
        let families = match operation {
            SocketName | PeerName => self.socket_families(adapter.name, &args[0])?,
            Statistics => {
                self.socket_families(adapter.name, &args[0])?;
                self.record_capability(Capability::SOCKET_STATISTICS, adapter.name);
                Vec::new()
            }
            Address | Addresses => {
                self.record_capability(Capability::HOST_LOOKUP, adapter.name);
                if let Some(timeout) = args.get(2) {
                    self.require_socket_timeout(timeout)?;
                    self.record_capability(Capability::TIME, adapter.name);
                }
                suspends = self.may_be_name(args[0].ty);
                self.host_families(args[0].ty, args[1].ty)
            }
        };
        let address = (operation != Statistics).then(|| self.ip_tuple(&families));
        let found = match (operation, address) {
            (SocketName | PeerName, Some(address)) => {
                self.shapes.tuple(vec![address, Type::Integer])
            }
            (Address, Some(address)) => address,
            (Addresses, Some(address)) => self.shapes.list(Some(address)),
            (_, _) => {
                let statistic = self.shapes.tuple(vec![Type::ATOM, Type::Integer]);
                self.shapes.list(Some(statistic))
            }
        };
        let success = self.shapes.tuple(vec![Type::ATOM, found]);
        let error = self.shapes.tuple(vec![Type::ATOM, Type::ATOM]);
        let result = self
            .shapes
            .union_with_tags([(success, Some("ok")), (error, Some("error"))]);
        Ok((
            result,
            ExprKind::Inet(InetCall {
                operation,
                args,
                address,
                success,
                error,
                suspends,
            }),
        ))
    }

    /// The tuple of integers for an address of one of these families.
    pub(super) fn ip_tuple(&mut self, families: &[IpFamily]) -> Type {
        let tuples = families.iter().map(|family| match family {
            IpFamily::Inet => self.shapes.tuple(vec![Type::Integer; 4]),
            IpFamily::Inet6 => self.shapes.tuple(vec![Type::Integer; 8]),
        });
        let tuples = tuples.collect::<Vec<_>>();
        self.shapes.union(tuples)
    }

    /// The families that the socket may have. As in OTP, a socket reports
    /// every address in its own family.
    pub(super) fn socket_families(
        &mut self,
        name: &'static str,
        socket: &TypedExpr,
    ) -> Result<Vec<IpFamily>, Diagnostic> {
        let mut families = Vec::new();
        for &ty in self.shapes.alternatives(&socket.ty).to_vec().iter() {
            let capability = match self.shapes.get(ty) {
                Some(Shape::TcpSocket) => Capability::TCP,
                Some(Shape::UdpSocket) => Capability::UDP,
                _ => {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "expected a local TCP or UDP socket",
                        &socket.span,
                    ));
                }
            };
            self.record_capability(capability, name);
            families.push(if self.shapes.is_ipv6_socket(ty) {
                IpFamily::Inet6
            } else {
                IpFamily::Inet
            });
        }
        Ok(families)
    }

    /// The families of the addresses that a lookup may find. An address given
    /// as the host has its own, and the call names the family for a name. A
    /// call that always fails gets some family, because its callers may still
    /// match on success.
    fn host_families(&self, host: Type, family: Type) -> Vec<IpFamily> {
        let named = |name| {
            self.may_be_name(host)
                && self
                    .shapes
                    .alternatives(&family)
                    .iter()
                    .any(|&ty| ty.is_atom() && self.shapes.can_be_atom(ty, name))
        };
        let given = |size| {
            self.shapes.alternatives(&host).iter().any(
                |&ty| matches!(self.shapes.get(ty), Some(Shape::Tuple(parts)) if parts.len() == size),
            )
        };
        match (named("inet") || given(4), named("inet6") || given(8)) {
            (true, true) => vec![IpFamily::Inet, IpFamily::Inet6],
            (false, true) => vec![IpFamily::Inet6],
            (_, false) => vec![IpFamily::Inet],
        }
    }

    /// Whether the host of a call that makes or uses a socket may be a name, and
    /// is an address otherwise. An IPv6 address is one only if `ipv6` is set,
    /// because without an option it would decide the family of the socket.
    pub(super) fn is_named_host(&self, host: Type, ipv6: bool) -> bool {
        self.may_be_name(host)
            && self.shapes.alternatives(&host).iter().all(|&ty| {
                ty.is_atom()
                    || self.shapes.is_elixir_list(ty)
                    || matches!(self.shapes.get(ty), Some(Shape::Tuple(parts))
                        if (parts.len() == 4 || ipv6 && parts.len() == 8)
                            && parts.iter().all(|ty| ty.is_integer()))
            })
    }

    /// Whether a host may be a name, an atom or a charlist. OTP answers
    /// :einval for a string and for any other term but an address.
    fn may_be_name(&self, host: Type) -> bool {
        self.shapes
            .alternatives(&host)
            .iter()
            .any(|&ty| ty.is_atom() || self.shapes.is_elixir_list(ty))
    }
}
