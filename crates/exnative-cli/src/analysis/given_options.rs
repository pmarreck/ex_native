//! The literal options that a call makes a socket with.
use super::tcp::IpFamily;
use super::{Analyzer, ExprKind, SocketOption, TypedExpr, Unary};
use crate::diagnostic::Diagnostic;

/// What OTP does without a :backlog option.
pub(super) const DEFAULT_BACKLOG: u16 = 5;

/// The options that OTP lets listen and connect calls take.
const TCP: &[SocketOption] = &[
    SocketOption::Buffer,
    SocketOption::ExitOnClose,
    SocketOption::KeepAlive,
    SocketOption::Linger,
    SocketOption::NoDelay,
    SocketOption::ReceiveBuffer,
    SocketOption::ReuseAddress,
    SocketOption::SendBuffer,
    SocketOption::SendTimeout,
    SocketOption::SendTimeoutClose,
];

/// A value, with the 32 bits that OTP keeps of a number.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OptionLiteral {
    Flag(bool),
    /// Milliseconds, with -1 for :infinity.
    Time(i32),
    /// A number of bytes.
    Size(i32),
    /// Whether to linger, and for how many seconds.
    Linger(bool, i32),
}

pub type GivenOption = (SocketOption, OptionLiteral);

/// The options that change a new socket, each of them once.
#[derive(Default)]
pub struct GivenOptions(pub Vec<GivenOption>);

/// What the options of a listen or connect call say.
pub(super) struct TcpOptions {
    /// The address to listen on, and its family.
    pub ip: Option<(TypedExpr, IpFamily)>,
    pub given: GivenOptions,
    /// How many connections wait for a listener.
    pub backlog: u16,
}

impl GivenOptions {
    /// Takes an option if it is one of those allowed and has a valid literal
    /// value. OTP takes the last of several.
    pub(super) fn set(
        &mut self,
        name: &str,
        value: &ExprKind,
        allowed: &[SocketOption],
    ) -> Option<()> {
        let option = SocketOption::named(name).filter(|option| allowed.contains(option))?;
        let value = OptionLiteral::of(option, value)?;
        self.0.retain(|&(other, _)| other != option);
        self.0.push((option, value));
        Some(())
    }
}

impl OptionLiteral {
    fn of(option: SocketOption, value: &ExprKind) -> Option<Self> {
        match option {
            // These have only one value yet.
            SocketOption::Active | SocketOption::Mode => None,
            SocketOption::NoDelay
            | SocketOption::KeepAlive
            | SocketOption::ReuseAddress
            | SocketOption::SendTimeoutClose
            | SocketOption::ExitOnClose => flag(value).map(Self::Flag),
            SocketOption::SendTimeout => match value {
                ExprKind::Atom(value) if value == "infinity" => Some(Self::Time(-1)),
                _ => match low_bits(value)? {
                    (_, true) => None,
                    (time, false) => Some(Self::Time(time)),
                },
            },
            SocketOption::SendBuffer | SocketOption::ReceiveBuffer | SocketOption::Buffer => {
                low_bits(value).map(|(size, _)| Self::Size(size))
            }
            SocketOption::Linger => match value {
                ExprKind::Tuple(fields) => match fields.as_slice() {
                    [lingers, seconds] => Some(Self::Linger(
                        flag(&lingers.kind)?,
                        low_bits(&seconds.kind)?.0,
                    )),
                    _ => None,
                },
                _ => None,
            },
        }
    }
}

fn flag(value: &ExprKind) -> Option<bool> {
    match value {
        ExprKind::Atom(value) if value == "true" => Some(true),
        ExprKind::Atom(value) if value == "false" => Some(false),
        _ => None,
    }
}

/// The low 32 bits of a literal integer, and whether it is negative.
fn low_bits(value: &ExprKind) -> Option<(i32, bool)> {
    match value {
        #[expect(clippy::cast_possible_truncation, reason = "OTP keeps 32 bits")]
        ExprKind::Integer(value) => Some((*value as i32, *value < 0)),
        ExprKind::LargeInteger(value) => {
            let digits = value.strip_prefix('-').unwrap_or(value);
            let bits = digits.chars().try_fold(0_u32, |bits, digit| {
                Some(bits.wrapping_mul(10).wrapping_add(digit.to_digit(10)?))
            })?;
            let bits = bits.cast_signed();
            Some(if digits == value {
                (bits, false)
            } else {
                (bits.wrapping_neg(), true)
            })
        }
        ExprKind::IntegerUnary(Unary::Negate, value) => {
            let (bits, is_negative) = low_bits(&value.kind)?;
            let is_zero = matches!(value.kind, ExprKind::Integer(0));
            Some((bits.wrapping_neg(), !is_negative && !is_zero))
        }
        _ => None,
    }
}

/// OTP keeps 16 bits of the number, and takes true and false for a backlog too.
fn backlog(value: &ExprKind) -> Option<u16> {
    match flag(value) {
        Some(true) => Some(DEFAULT_BACKLOG),
        Some(false) => Some(0),
        #[expect(clippy::cast_possible_truncation, reason = "OTP keeps 16 bits")]
        None => low_bits(value).map(|(bits, _)| bits.cast_unsigned() as u16),
    }
}

impl Analyzer<'_> {
    pub(super) fn tcp_options(
        &self,
        expression: TypedExpr,
        listen: bool,
    ) -> Result<TcpOptions, Diagnostic> {
        let named = IpFamily::named(&expression);
        let invalid = || {
            let family = match named {
                None | Some(IpFamily::Inet) => "IPv4",
                Some(IpFamily::Inet6) => "IPv6",
            };
            self.reject(
                "EXN-ACTOR-UNSUPPORTED",
                format!(
                    "TCP currently requires passive binary raw options. Listen accepts an {family} :ip option and a literal integer :backlog. Both calls accept a literal boolean :exit_on_close, :keepalive, :nodelay, :reuseaddr or :send_timeout_close, a literal integer :buffer, :recbuf or :sndbuf, a literal :linger with a boolean and seconds, and a literal :send_timeout in milliseconds or :infinity."
                ),
                &expression.span,
            )
        };
        let ExprKind::List { items, tail: None } = expression.kind else {
            return Err(invalid());
        };
        let mut binary = false;
        let mut passive = false;
        let mut options = GivenOptions::default();
        let mut given_backlog = DEFAULT_BACKLOG;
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
                        ("active", _) => return Err(self.active_socket(&value.span)),
                        ("mode", ExprKind::Atom(value)) if value == "binary" => binary = true,
                        ("packet", ExprKind::Atom(value)) if value == "raw" => {}
                        ("packet", ExprKind::Integer(0)) => {}
                        ("backlog", value) if listen => {
                            given_backlog = backlog(value).ok_or_else(invalid)?;
                        }
                        ("ip", _) if listen && ip.is_none() => {
                            let family = self.require_ip(&value, named)?;
                            ip = Some((value, family));
                        }
                        (key, value) => options.set(key, value, TCP).ok_or_else(invalid)?,
                    }
                }
                _ => return Err(invalid()),
            }
        }
        if !binary || !passive {
            return Err(invalid());
        }
        Ok(TcpOptions {
            ip,
            given: options,
            backlog: given_backlog,
        })
    }
}
