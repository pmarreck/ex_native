//! The options of open sockets.
use super::{Analyzer, ExprKind, PacketType, SocketMessages, Type, TypedExpr};
use crate::diagnostic::{Diagnostic, Span};

/// An option that a program can set and read.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SocketOption {
    Active,
    Mode,
    NoDelay,
    KeepAlive,
    ReuseAddress,
    SendTimeout,
    SendTimeoutClose,
    SendBuffer,
    ReceiveBuffer,
    Buffer,
    Linger,
    ExitOnClose,
    ShowReset,
    Packet,
    PacketSize,
    LineDelimiter,
}

impl SocketOption {
    pub(super) fn named(name: &str) -> Option<Self> {
        Some(match name {
            "active" => Self::Active,
            "mode" => Self::Mode,
            "nodelay" => Self::NoDelay,
            "keepalive" => Self::KeepAlive,
            "reuseaddr" => Self::ReuseAddress,
            "send_timeout" => Self::SendTimeout,
            "send_timeout_close" => Self::SendTimeoutClose,
            "sndbuf" => Self::SendBuffer,
            "recbuf" => Self::ReceiveBuffer,
            "buffer" => Self::Buffer,
            "linger" => Self::Linger,
            "exit_on_close" => Self::ExitOnClose,
            "show_econnreset" => Self::ShowReset,
            "packet" => Self::Packet,
            "packet_size" => Self::PacketSize,
            "line_delimiter" => Self::LineDelimiter,
            _ => return None,
        })
    }
}

/// The options that OTP has for a TCP or UDP socket and native code does not.
/// OTP answers :einval for any other name.
const UNSUPPORTED: &[&str] = &[
    "add_membership",
    "bind_to_device",
    "broadcast",
    "debug",
    "delay_send",
    "deliver",
    "dontroute",
    "drop_membership",
    "exclusiveaddruse",
    "header",
    "high_msgq_watermark",
    "high_watermark",
    "ipv6_v6only",
    "keepcnt",
    "keepidle",
    "keepintvl",
    "low_msgq_watermark",
    "low_watermark",
    "multicast_if",
    "multicast_loop",
    "multicast_ttl",
    "netns",
    "non_block_send",
    "nopush",
    "pktoptions",
    "priority",
    "raw",
    "read_ahead",
    "read_packets",
    "recvtclass",
    "recvtos",
    "recvttl",
    "reuseport",
    "reuseport_lb",
    "tclass",
    "tos",
    "ttl",
    "user_timeout",
];

/// The packet types that OTP has and native sockets do not, with what to say of
/// each.
pub const UNSUPPORTED_PACKET_TYPES: &[(&[&str], &str)] = &[
    (
        &["http", "http_bin", "httph", "httph_bin"],
        "native sockets do not decode HTTP; receive raw bytes with packet: :raw and take them apart with :erlang.decode_packet/3",
    ),
    (
        &["asn1", "cdr", "fcgi", "ssl", "ssl_tls", "sunrm", "tpkt"],
        "the :packet option of a native socket may be :raw, :line, 0, 1, 2 or 4",
    ),
];

impl PacketType {
    /// The literal packet type of a socket.
    pub(super) fn of_socket(value: &ExprKind) -> Option<Self> {
        match value {
            ExprKind::Atom(name) if name == "raw" => Some(Self::Raw),
            ExprKind::Atom(name) if name == "line" => Some(Self::Line),
            ExprKind::Integer(0) => Some(Self::Raw),
            ExprKind::Integer(1) => Some(Self::Length(1)),
            ExprKind::Integer(2) => Some(Self::Length(2)),
            ExprKind::Integer(4) => Some(Self::Length(4)),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub struct SocketOptionsAdapter {
    sets: bool,
    pub name: &'static str,
}

impl SocketOptionsAdapter {
    pub fn resolve(name: &str, arity: usize) -> Option<Self> {
        let (sets, name) = match (name, arity) {
            ("setopts", 2) => (true, "inet.setopts/2"),
            ("getopts", 2) => (false, "inet.getopts/2"),
            _ => return None,
        };
        Some(Self { sets, name })
    }
}

/// The type of what a getopts call finds.
pub struct FoundOptions {
    pub success: Type,
    /// One option in the list.
    pub item: Type,
    /// The pairs of a name with an atom, an integer and the value of :linger,
    /// if the call asks for an option that has them.
    pub atom: Option<Type>,
    pub integer: Option<Type>,
    pub linger: Option<Type>,
}

pub struct SocketOptionsCall {
    /// The socket, and after it the value of each option to set.
    pub args: Vec<TypedExpr>,
    /// The options to set or read, or None if OTP does not know the name of one
    /// or refuses to read it.
    pub options: Option<Vec<SocketOption>>,
    /// What a socket that the call makes active sends its owner.
    pub messages: Vec<SocketMessages>,
    /// Set by a call that reads them.
    pub found: Option<FoundOptions>,
    pub error: Type,
}

impl Analyzer<'_> {
    pub(super) fn lower_socket_options(
        &mut self,
        adapter: SocketOptionsAdapter,
        args: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        if self.target != super::Target::Actor {
            return Err(self.actor_error(adapter.name, span));
        }
        let [socket, options] = <[_; 2]>::try_from(args)
            .unwrap_or_else(|_| unreachable!("{} takes two arguments", adapter.name));
        self.socket_families(adapter.name, &socket)?;
        let invalid = |span: &Span| {
            let (list, delimiter) = if adapter.sets {
                ("literal list of options", " :line_delimiter,")
            } else {
                ("literal list of option names", "")
            };
            self.reject(
                "EXN-ACTOR-UNSUPPORTED",
                format!(
                    "{} requires a {list}, which may be :active, :buffer, :exit_on_close, :keepalive,{delimiter} :linger, :mode, :nodelay, :packet, :packet_size, :recbuf, :reuseaddr, :send_timeout, :send_timeout_close, :show_econnreset and :sndbuf",
                    adapter.name
                ),
                span,
            )
        };
        let ExprKind::List { items, tail: None } = options.kind else {
            return Err(invalid(&options.span));
        };
        let socket_type = socket.ty;
        let mut activates = false;
        let mut args = vec![socket];
        let mut names = Some(Vec::new());
        for item in items {
            let span = item.span.clone();
            let (name, value) = match item.kind {
                ExprKind::Atom(name) if !adapter.sets => (name, None),
                ExprKind::Atom(name) if name == "binary" => continue,
                ExprKind::Tuple(fields) if adapter.sets => match <[_; 2]>::try_from(fields) {
                    Ok([key, value]) => match key.kind {
                        ExprKind::Atom(name) => (name, Some(value)),
                        _ => return Err(invalid(&span)),
                    },
                    Err(_) => return Err(invalid(&span)),
                },
                _ => return Err(invalid(&span)),
            };
            let option = SocketOption::named(&name);
            if option.is_none() && UNSUPPORTED.contains(&name.as_str()) {
                return Err(invalid(&span));
            }
            if let Some(value) = value {
                match (option, &value.kind) {
                    (Some(SocketOption::Active), _) => {
                        activates |= self.may_activate(&value);
                    }
                    (Some(SocketOption::Mode), ExprKind::Atom(value)) if value == "binary" => {}
                    (Some(SocketOption::Mode), _) => return Err(invalid(&span)),
                    (Some(SocketOption::Packet), _) => self.check_packet_type(&value)?,
                    _ => {}
                }
                args.push(value);
            }
            // OTP sets it, but has no answer for a program that asks for it.
            let option =
                option.filter(|&option| adapter.sets || option != SocketOption::LineDelimiter);
            names = names.zip(option).map(|(mut names, option)| {
                names.push(option);
                names
            });
        }
        let messages = if activates {
            self.messages_of_changed(socket_type, adapter.name)
        } else {
            Vec::new()
        };
        let error = self.shapes.tuple(vec![Type::ATOM, Type::ATOM]);
        let found = (!adapter.sets).then(|| self.found_options(names.as_deref()));
        let (success, tag) = match &found {
            Some(found) => (found.success, Some("ok")),
            None => (Type::ATOM, None),
        };
        let result = self
            .shapes
            .union_with_tags([(success, tag), (error, Some("error"))]);
        let call = SocketOptionsCall {
            args,
            options: names,
            messages,
            found,
            error,
        };
        Ok((result, ExprKind::SocketOptions(call)))
    }

    /// Refuses a literal value of :packet that OTP takes and native code does
    /// not. The program itself refuses one that only it knows.
    pub(super) fn check_packet_type(&self, value: &TypedExpr) -> Result<(), Diagnostic> {
        let ExprKind::Atom(name) = &value.kind else {
            return Ok(());
        };
        let refused = UNSUPPORTED_PACKET_TYPES
            .iter()
            .find(|(names, _)| names.contains(&name.as_str()));
        refused.map_or(Ok(()), |(_, message)| {
            Err(self.reject("EXN-ACTOR-UNSUPPORTED", *message, &value.span))
        })
    }

    /// The type of a keyword list with these options, as if the program had
    /// written it.
    fn found_options(&mut self, names: Option<&[SocketOption]>) -> FoundOptions {
        use SocketOption::{Active, Buffer, Linger, Packet, PacketSize, ReceiveBuffer};
        use SocketOption::{SendBuffer, SendTimeout};
        let names = names.unwrap_or_default();
        let has = |kinds: &[SocketOption]| names.iter().any(|name| kinds.contains(name));
        let only_numbers = |name| {
            matches!(
                name,
                Buffer | Linger | PacketSize | ReceiveBuffer | SendBuffer
            )
        };
        let linger = has(&[Linger]);
        let integer = has(&[
            Active,
            Buffer,
            Packet,
            PacketSize,
            ReceiveBuffer,
            SendBuffer,
            SendTimeout,
        ]);
        let atom = names.is_empty() || !names.iter().copied().all(only_numbers);
        let atom = atom.then(|| self.shapes.tuple(vec![Type::ATOM, Type::ATOM]));
        let integer = integer.then(|| self.shapes.tuple(vec![Type::ATOM, Type::Integer]));
        let linger = linger.then(|| {
            let value = self.shapes.tuple(vec![Type::ATOM, Type::Integer]);
            self.shapes.tuple(vec![Type::ATOM, value])
        });
        let pairs = [atom, integer, linger];
        let item = self.shapes.union(pairs.into_iter().flatten());
        let list = self.shapes.list(Some(item));
        FoundOptions {
            success: self.shapes.tuple(vec![Type::ATOM, list]),
            item,
            atom,
            integer,
            linger,
        }
    }
}
