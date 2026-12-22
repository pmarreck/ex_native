// EAFNOSUPPORT, for which the standard library has no error kind.
const ADDRESS_FAMILY_UNSUPPORTED: i32 = if cfg!(windows) {
    10047
} else if cfg!(target_vendor = "apple") {
    47
} else {
    97
};

// Nor for EBADF, which a file that is not open for reading gives.
const BAD_FILE_DESCRIPTOR: i32 = 9;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TcpError {
    Already,
    AddressFamilyUnsupported,
    AddressInUse,
    AddressNotAvailable,
    BadFileDescriptor,
    Closed,
    ConnectionAborted,
    ConnectionRefused,
    ConnectionReset,
    HostUnreachable,
    Interrupted,
    Invalid,
    Io,
    /// A packet that is longer than the program takes.
    MessageSize,
    NetworkDown,
    NetworkUnreachable,
    NoMemory,
    NotConnected,
    Permission,
    TimedOut,
    Timeout,
    Unsupported,
}

impl TcpError {
    pub fn atom(self) -> &'static str {
        match self {
            Self::Already => "ealready",
            Self::AddressFamilyUnsupported => "eafnosupport",
            Self::AddressInUse => "eaddrinuse",
            Self::AddressNotAvailable => "eaddrnotavail",
            Self::BadFileDescriptor => "ebadf",
            Self::Closed => "closed",
            Self::ConnectionAborted => "econnaborted",
            Self::ConnectionRefused => "econnrefused",
            Self::ConnectionReset => "econnreset",
            Self::HostUnreachable => "ehostunreach",
            Self::Interrupted => "eintr",
            Self::Invalid => "einval",
            Self::Io => "eio",
            Self::MessageSize => "emsgsize",
            Self::NetworkDown => "enetdown",
            Self::NetworkUnreachable => "enetunreach",
            Self::NoMemory => "enomem",
            Self::NotConnected => "enotconn",
            Self::Permission => "eacces",
            Self::TimedOut => "etimedout",
            Self::Timeout => "timeout",
            Self::Unsupported => "enotsup",
        }
    }
}

impl From<std::io::Error> for TcpError {
    fn from(error: std::io::Error) -> Self {
        use std::io::ErrorKind;
        // The system refuses an IPv6 socket this way where it has no IPv6.
        if error.raw_os_error() == Some(ADDRESS_FAMILY_UNSUPPORTED) {
            return Self::AddressFamilyUnsupported;
        }
        if cfg!(unix) && error.raw_os_error() == Some(BAD_FILE_DESCRIPTOR) {
            return Self::BadFileDescriptor;
        }
        match error.kind() {
            ErrorKind::AddrInUse => Self::AddressInUse,
            ErrorKind::AddrNotAvailable => Self::AddressNotAvailable,
            ErrorKind::BrokenPipe => Self::Closed,
            ErrorKind::ConnectionAborted => Self::ConnectionAborted,
            ErrorKind::ConnectionRefused => Self::ConnectionRefused,
            ErrorKind::ConnectionReset => Self::ConnectionReset,
            ErrorKind::HostUnreachable => Self::HostUnreachable,
            ErrorKind::Interrupted => Self::Interrupted,
            ErrorKind::InvalidInput | ErrorKind::InvalidData => Self::Invalid,
            ErrorKind::NetworkDown => Self::NetworkDown,
            ErrorKind::NetworkUnreachable => Self::NetworkUnreachable,
            ErrorKind::NotConnected => Self::NotConnected,
            ErrorKind::OutOfMemory => Self::NoMemory,
            ErrorKind::PermissionDenied => Self::Permission,
            ErrorKind::TimedOut => Self::TimedOut,
            ErrorKind::WouldBlock => Self::Timeout,
            ErrorKind::Unsupported => Self::Unsupported,
            _ => Self::Io,
        }
    }
}
