//! The messages of active sockets. A program that makes no socket active has
//! none of them in its mailbox, nor the code that sends them.
use super::{Analyzer, ExprKind, IpFamily, Program, Shape, SocketOption, Type, TypedExpr};
use super::{OptionLiteral, given_options::GivenOptions};
use crate::analysis::Capability;

/// What a socket sends what it receives as, if it does.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Active {
    Passive,
    Always,
    Once,
    /// A number of messages, which OTP adds to those that are left.
    Count(i16),
}

/// The types of the messages that the sockets of one type send their owners.
#[derive(Clone, Copy)]
pub struct SocketMessages {
    pub socket: Type,
    /// {:tcp, socket, data} or {:udp, socket, address, port, data}
    pub data: Type,
    /// A tag and the socket.
    pub notice: Type,
    /// A tag, the socket and the reason.
    pub error: Type,
    pub is_tcp: bool,
}

impl SocketMessages {
    /// Each type with a tag that its messages have.
    pub(super) fn tagged(self) -> impl Iterator<Item = (Type, Option<String>)> {
        let tags: &[_] = if self.is_tcp {
            &[
                (self.data, "tcp"),
                (self.notice, "tcp_closed"),
                (self.notice, "tcp_passive"),
                (self.error, "tcp_error"),
            ]
        } else {
            &[
                (self.data, "udp"),
                (self.notice, "udp_passive"),
                (self.error, "udp_error"),
            ]
        };
        let tags = tags.iter().map(|&(ty, tag)| (ty, Some(tag.to_owned())));
        tags.collect::<Vec<_>>().into_iter()
    }
}

/// A literal :active value that OTP takes.
pub(super) fn literal(value: &ExprKind) -> Option<Active> {
    match value {
        ExprKind::Atom(name) => match name.as_str() {
            "false" => Some(Active::Passive),
            "true" => Some(Active::Always),
            "once" => Some(Active::Once),
            _ => None,
        },
        ExprKind::Integer(count) => i16::try_from(*count).ok().map(Active::Count),
        ExprKind::IntegerUnary(super::Unary::Negate, value) => match value.kind {
            ExprKind::Integer(count) => i16::try_from(-i128::from(count)).ok().map(Active::Count),
            _ => None,
        },
        _ => None,
    }
}

impl Analyzer<'_> {
    /// The messages of the sockets that a call makes with these options. As in
    /// OTP, they are active unless the program says otherwise.
    pub(super) fn messages_of_new(
        &mut self,
        options: &GivenOptions,
        socket: Type,
        name: &str,
    ) -> Option<SocketMessages> {
        let is_active = options.0.iter().any(|&(option, value)| {
            option == SocketOption::Active && value != OptionLiteral::Active(Active::Passive)
        });
        is_active.then(|| self.socket_messages(socket, name))
    }

    /// Whether a socket whose :active option gets this value may be active.
    pub(super) fn may_activate(&self, value: &TypedExpr) -> bool {
        let types = self.shapes.alternatives(&value.ty);
        literal(&value.kind) != Some(Active::Passive)
            && types.iter().any(|ty| ty.is_atom() || ty.is_integer())
    }

    /// The messages of the sockets that a call may make active.
    pub(super) fn messages_of_changed(&mut self, socket: Type, name: &str) -> Vec<SocketMessages> {
        let sockets = self.shapes.alternatives(&socket).to_vec();
        let messages = sockets.into_iter().map(|ty| self.socket_messages(ty, name));
        messages.collect()
    }

    fn socket_messages(&mut self, socket: Type, name: &str) -> SocketMessages {
        self.record_capability(Capability::ACTIVE_SOCKETS, name);
        let is_tcp = matches!(self.shapes.get(socket), Some(Shape::TcpSocket));
        let data = if is_tcp {
            self.shapes.tuple(vec![Type::ATOM, socket, Type::Binary])
        } else {
            let family = if self.shapes.is_ipv6_socket(socket) {
                IpFamily::Inet6
            } else {
                IpFamily::Inet
            };
            let address = self.ip_tuple(&[family]);
            let fields = vec![Type::ATOM, socket, address, Type::Integer, Type::Binary];
            self.shapes.tuple(fields)
        };
        let messages = SocketMessages {
            socket,
            data,
            notice: self.shapes.tuple(vec![Type::ATOM, socket]),
            error: self.shapes.tuple(vec![Type::ATOM, socket, Type::ATOM]),
            is_tcp,
        };
        self.observed_messages.extend(messages.tagged());
        messages
    }
}

/// The messages that evaluating this expression alone can lead to.
pub(super) fn sent_by(expression: &ExprKind) -> &[SocketMessages] {
    match expression {
        ExprKind::Tcp(call) => call.messages.as_slice(),
        ExprKind::Udp(call) => call.messages.as_slice(),
        ExprKind::SocketOptions(call) => &call.messages,
        _ => &[],
    }
}

impl Program {
    /// The messages of each type of socket that may be active.
    pub fn socket_messages(&self) -> Vec<SocketMessages> {
        let mut found = Vec::<SocketMessages>::new();
        for function in self.functions.values() {
            function.body.walk(&mut |expression| {
                for messages in sent_by(&expression.kind) {
                    let key = messages.socket.canonical_key();
                    if found
                        .iter()
                        .all(|known| known.socket.canonical_key() != key)
                    {
                        found.push(*messages);
                    }
                }
            });
        }
        found
    }
}
