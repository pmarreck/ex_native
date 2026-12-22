//! The options of open sockets.
use super::{Analyzer, ExprKind, SocketMessages, Type, TypedExpr};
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
    "line_delimiter",
    "low_msgq_watermark",
    "low_watermark",
    "multicast_if",
    "multicast_loop",
    "multicast_ttl",
    "netns",
    "non_block_send",
    "nopush",
    "packet",
    "packet_size",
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
    /// The options to set or read, or None if one has a name that OTP does not
    /// know.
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
            let list = if adapter.sets {
                "literal list of options"
            } else {
                "literal list of option names"
            };
            self.reject(
                "EXN-ACTOR-UNSUPPORTED",
                format!(
                    "{} requires a {list}, which may be :active, :buffer, :exit_on_close, :keepalive, :linger, :mode, :nodelay, :recbuf, :reuseaddr, :send_timeout, :send_timeout_close, :show_econnreset and :sndbuf",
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
                    _ => {}
                }
                args.push(value);
            }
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

    /// The type of a keyword list with these options, as if the program had
    /// written it.
    fn found_options(&mut self, names: Option<&[SocketOption]>) -> FoundOptions {
        use SocketOption::{Active, Buffer, Linger, ReceiveBuffer, SendBuffer, SendTimeout};
        let names = names.unwrap_or_default();
        let has = |kinds: &[SocketOption]| names.iter().any(|name| kinds.contains(name));
        let only_numbers = |name| matches!(name, Buffer | Linger | ReceiveBuffer | SendBuffer);
        let linger = has(&[Linger]);
        let integer = has(&[Active, Buffer, ReceiveBuffer, SendBuffer, SendTimeout]);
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
