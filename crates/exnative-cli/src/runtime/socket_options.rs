use std::io;
use std::time::Duration;

use socket2::SockRef;

use super::decode_packet_runtime::{Framing, PacketRules};

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum OptionName {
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

/// Whether a socket sends what it receives to its owner, and how much of it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Active {
    /// The program reads.
    Passive,
    Always,
    Once,
    /// As a value to set, a number of messages to add to those that are left.
    Count(i16),
}

/// A value, with the 32 bits that OTP keeps of a number.
#[derive(Clone, Copy)]
pub enum OptionValue {
    Active(Active),
    Atom(&'static str),
    Flag(bool),
    /// Milliseconds, with -1 for :infinity.
    Time(i32),
    /// A number of bytes, or another number.
    Size(i32),
    /// A size without a sign, as only a program that reads options gets it.
    Unsigned(u32),
    Packet(Framing),
    /// Whether to linger, and for how many seconds.
    Linger(bool, i32),
}

impl OptionValue {
    /// The value as an atom, unless it is a number or a pair.
    pub fn option_atom(self) -> &'static str {
        match self {
            Self::Atom(name) => name,
            Self::Flag(true) => "true",
            Self::Flag(false) => "false",
            Self::Time(_) => "infinity",
            Self::Active(Active::Passive) => "false",
            Self::Active(Active::Always) => "true",
            Self::Active(Active::Once) => "once",
            Self::Active(Active::Count(_))
            | Self::Size(_)
            | Self::Unsigned(_)
            | Self::Packet(_)
            | Self::Linger(..) => {
                unreachable!("validated option value")
            }
        }
    }
}

impl OptionName {
    pub fn option_atom(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Mode => "mode",
            Self::NoDelay => "nodelay",
            Self::KeepAlive => "keepalive",
            Self::ReuseAddress => "reuseaddr",
            Self::SendTimeout => "send_timeout",
            Self::SendTimeoutClose => "send_timeout_close",
            Self::SendBuffer => "sndbuf",
            Self::ReceiveBuffer => "recbuf",
            Self::Buffer => "buffer",
            Self::Linger => "linger",
            Self::ExitOnClose => "exit_on_close",
            Self::ShowReset => "show_econnreset",
            Self::Packet => "packet",
            Self::PacketSize => "packet_size",
            Self::LineDelimiter => "line_delimiter",
        }
    }
}

/// The options to read in the order given. OTP leaves out one that the socket
/// does not have. Without names, it refuses one of them.
pub fn get(
    socket: &impl OwnedSocket,
    names: Option<&[OptionName]>,
) -> Result<Vec<(&'static str, OptionValue)>, &'static str> {
    let names = names.filter(|_| !socket.is_closed()).ok_or("einval")?;
    Ok(socket.with_options(|options, system| {
        let found = names
            .iter()
            .filter_map(|&name| Some((name.option_atom(), options.get(name, system)?)));
        found.collect()
    }))
}

/// OTP refuses all of the options for one that is invalid. It sets the last one
/// first, so the first of several values for an option stays. The call succeeds
/// even if the system refuses an option. Only a count of messages that is too
/// large fails, which leaves the options before it unset.
pub fn set<const N: usize>(
    socket: &impl OwnedSocket,
    values: [Option<(OptionName, OptionValue)>; N],
) -> Result<(), &'static str> {
    if socket.is_closed() || values.iter().any(Option::is_none) {
        return Err("einval");
    }
    socket.change_options(|options, system| {
        let mut values = values.into_iter().rev().flatten();
        values
            .all(|(name, value)| options.set(name, value, system))
            .then_some(())
            .ok_or("einval")
    })
}

// The size of the buffer that the pinned OTP drivers read into.
const DEFAULT_BUFFER: i32 = 9 * 1024;
// The largest one that OTP chooses by itself for packets.
const MAX_PACKET_BUFFER: i32 = 64 * 1024;

/// The options that OTP itself keeps for a socket. The system keeps the others.
#[derive(Clone, Copy, Debug)]
pub struct SocketOptions {
    pub active: Active,
    /// How often a count of messages reached zero without a message, which the
    /// owner is still to be told.
    pub spent: u32,
    /// Whether the program has made the socket active, even if it was already.
    pub was_activated: bool,
    pub exit_on_close: bool,
    /// Whether to tell a reset of the connection from its end.
    pub show_reset: bool,
    /// How the socket finds packets in what it receives.
    pub rules: PacketRules,
    /// In milliseconds, with -1 for :infinity.
    send_timeout: i32,
    send_timeout_close: bool,
    buffer: i32,
    /// Whether the program chose the size of the buffer itself.
    has_own_buffer: bool,
    /// The time that a socket reports while it does not linger. The system
    /// keeps it, but socket2 does not tell.
    unused_linger: i32,
    /// Whether this is a UDP socket.
    has_packets: bool,
}

impl SocketOptions {
    /// Sets the options that a call makes its socket with. It gives each of
    /// them once.
    pub fn new(
        has_packets: bool,
        given: &[(OptionName, OptionValue)],
        system: &SockRef<'_>,
    ) -> Self {
        let mut options = Self {
            active: Active::Passive,
            spent: 0,
            was_activated: false,
            exit_on_close: true,
            show_reset: false,
            rules: PacketRules::new(Framing::Raw),
            send_timeout: -1,
            send_timeout_close: false,
            buffer: DEFAULT_BUFFER,
            has_own_buffer: false,
            unused_linger: 0,
            has_packets,
        };
        for &(name, value) in given {
            options.set(name, value, Some(system));
        }
        options
    }

    /// What a listener gives to a socket that it accepts. OTP takes the size
    /// of the buffer along, but not that the program chose it. It also takes the
    /// packet type along, but not the end of a line.
    pub fn inherited(self) -> Self {
        Self {
            has_own_buffer: false,
            rules: PacketRules {
                delimiter: b'\n',
                ..self.rules
            },
            ..self
        }
    }

    pub fn is_active(&self) -> bool {
        self.active != Active::Passive
    }

    pub fn buffer(&self) -> usize {
        usize::try_from(self.buffer).unwrap_or(1)
    }

    /// The timeout of a send, and whether running into it disconnects the
    /// socket. The driver of OTP does not do that for a timeout of zero.
    pub fn send_timeout(&self) -> (Option<Duration>, bool) {
        let milliseconds = u64::from(self.send_timeout.cast_unsigned());
        let timeout = (self.send_timeout != -1).then(|| Duration::from_millis(milliseconds));
        (timeout, self.send_timeout_close && self.send_timeout != 0)
    }

    /// The value of an option, unless the socket does not have it. One without
    /// a connection has only those that OTP keeps, and the system refuses the
    /// TCP options of a UDP socket.
    pub fn get(&self, name: OptionName, system: Option<&SockRef<'_>>) -> Option<OptionValue> {
        let flag = |value: io::Result<bool>| value.ok().map(OptionValue::Flag);
        let size = |value: io::Result<usize>| value.ok().map(|size| OptionValue::Size(size as i32));
        match name {
            OptionName::Active => Some(OptionValue::Active(self.active)),
            OptionName::Mode => Some(OptionValue::Atom("binary")),
            OptionName::ExitOnClose => Some(OptionValue::Flag(self.exit_on_close)),
            OptionName::Buffer => Some(OptionValue::Size(self.buffer)),
            OptionName::Packet => Some(match self.rules.framing {
                Framing::Length(width) => OptionValue::Unsigned(width.into()),
                Framing::Line => OptionValue::Atom("line"),
                _ => OptionValue::Unsigned(0),
            }),
            OptionName::PacketSize => Some(OptionValue::Unsigned(self.rules.packet_size)),
            // OTP refuses to tell it.
            OptionName::LineDelimiter => None,
            OptionName::SendTimeout | OptionName::SendTimeoutClose | OptionName::ShowReset
                if self.has_packets =>
            {
                None
            }
            OptionName::ShowReset => Some(OptionValue::Flag(self.show_reset)),
            OptionName::SendTimeout => Some(OptionValue::Time(self.send_timeout)),
            OptionName::SendTimeoutClose => Some(OptionValue::Flag(self.send_timeout_close)),
            OptionName::NoDelay => flag(system?.tcp_nodelay()),
            OptionName::KeepAlive => flag(system?.keepalive()),
            OptionName::ReuseAddress => flag(system?.reuse_address()),
            OptionName::SendBuffer => size(system?.send_buffer_size()),
            OptionName::ReceiveBuffer => size(system?.recv_buffer_size()),
            OptionName::Linger => Some(match system?.linger().ok()? {
                Some(time) => OptionValue::Linger(true, time.as_secs() as i32),
                None => OptionValue::Linger(false, self.unused_linger),
            }),
        }
    }

    /// OTP ignores a refusal of the system. Returns false for a count of
    /// messages that is too large.
    pub fn set(
        &mut self,
        name: OptionName,
        value: OptionValue,
        system: Option<&SockRef<'_>>,
    ) -> bool {
        match value {
            OptionValue::Active(active) => return self.set_active(active),
            OptionValue::Atom(_) | OptionValue::Unsigned(_) => {}
            OptionValue::Packet(framing) => self.rules.framing = framing,
            OptionValue::Time(timeout) => self.send_timeout = timeout,
            OptionValue::Flag(flag) => self.set_flag(name, flag, system),
            OptionValue::Size(size) => self.set_size(name, size, system),
            OptionValue::Linger(lingers, seconds) => {
                if let Some(system) = system {
                    self.set_linger(lingers, seconds, system);
                }
            }
        }
        true
    }

    fn set_active(&mut self, active: Active) -> bool {
        self.active = match (active, self.active) {
            (Active::Count(more), Active::Count(left)) => match left.checked_add(more) {
                Some(count) => Active::Count(count),
                None => return false,
            },
            (active, _) => active,
        };
        if matches!(self.active, Active::Count(..=0)) {
            self.active = Active::Passive;
            self.spent += 1;
        }
        self.was_activated |= self.is_active();
        true
    }

    /// Counts a message to the owner. Returns whether the socket stays active,
    /// and whether the owner must be told that a count has reached zero.
    pub fn count_message(&mut self) -> (bool, bool) {
        let (active, is_spent) = match self.active {
            Active::Count(..=1) => (Active::Passive, true),
            Active::Count(left) => (Active::Count(left - 1), false),
            Active::Always => (Active::Always, false),
            Active::Once | Active::Passive => (Active::Passive, false),
        };
        self.active = active;
        (self.is_active(), is_spent)
    }

    fn set_flag(&mut self, name: OptionName, flag: bool, system: Option<&SockRef<'_>>) {
        match (name, system) {
            (OptionName::ExitOnClose, _) => self.exit_on_close = flag,
            (OptionName::ShowReset, _) => self.show_reset = flag,
            (OptionName::SendTimeoutClose, _) => self.send_timeout_close = flag,
            (OptionName::NoDelay, Some(system)) => drop(system.set_tcp_nodelay(flag)),
            (OptionName::KeepAlive, Some(system)) => drop(system.set_keepalive(flag)),
            // OTP ignores the option on Windows unless reuseport is also set,
            // because SO_REUSEADDR would let another socket take a port in use
            // there.
            (OptionName::ReuseAddress, Some(system)) if cfg!(not(windows)) => {
                drop(system.set_reuse_address(flag));
            }
            _ => {}
        }
    }

    fn set_size(&mut self, name: OptionName, size: i32, system: Option<&SockRef<'_>>) {
        // The system takes 32 bits too, and gives a negative size a meaning.
        let bits = i64::from(size) as usize;
        match name {
            OptionName::Buffer => {
                self.buffer = size.max(1);
                self.has_own_buffer = true;
            }
            OptionName::PacketSize => self.rules.packet_size = size.cast_unsigned(),
            OptionName::LineDelimiter => self.rules.delimiter = size as u8,
            OptionName::SendBuffer => {
                system.map(|system| system.set_send_buffer_size(bits));
            }
            OptionName::ReceiveBuffer => {
                // Unless the program chose a buffer, OTP makes it as large.
                if !self.has_own_buffer {
                    self.buffer = if self.has_packets && size > MAX_PACKET_BUFFER {
                        MAX_PACKET_BUFFER
                    } else {
                        self.buffer.max(size)
                    };
                }
                system.map(|system| system.set_recv_buffer_size(bits));
            }
            _ => {}
        }
    }

    fn set_linger(&mut self, lingers: bool, seconds: i32, system: &SockRef<'_>) {
        let time = Duration::from_secs(i64::from(seconds).cast_unsigned());
        if system.set_linger(lingers.then_some(time)).is_err() {
            return;
        }
        // Linux ignores the time of a socket that is not to linger, and reports
        // the one it had. It also has a longest time.
        if let Ok(Some(time)) = system.linger() {
            self.unused_linger = time.as_secs() as i32;
        } else if cfg!(not(target_os = "linux")) {
            self.unused_linger = seconds;
        }
    }
}
