#![cfg(any(unix, windows))]
#![forbid(unsafe_code)]

use std::fmt;
use std::future::{Future, poll_fn};
use std::io::{self, ErrorKind};
use std::net::{IpAddr, SocketAddr, UdpSocket as StdUdpSocket};
use std::pin::pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll, ready};
use std::time::Duration;

use socket2::{Domain, Protocol, Socket as RawSocket, Type};
#[cfg(windows)]
use tokio::io::Interest;
#[cfg(unix)]
use tokio::io::unix::AsyncFd;
#[cfg(windows)]
use tokio::net::UdpSocket as TokioUdpSocket;
use tokio::sync::{Mutex as AsyncMutex, Notify};

const RECEIVE_BUFFER_SIZE: usize = 9 * 1024;
// The length in an IPv4 header counts the header, and the one in IPv6 does not.
const MAX_IPV4_PAYLOAD_SIZE: usize = u16::MAX as usize - 20 - 8;
const MAX_IPV6_PAYLOAD_SIZE: usize = u16::MAX as usize - 8;
const MAX_FINITE_TIMEOUT: Duration = Duration::from_millis(u32::MAX as u64 - 1);
#[cfg(unix)]
const MESSAGE_TOO_LARGE: i32 = libc::EMSGSIZE;
#[cfg(windows)]
const MESSAGE_TOO_LARGE: i32 = 10040; // WSAEMSGSIZE
// The standard library has no error kind for this one.
#[cfg(unix)]
const ADDRESS_FAMILY_UNSUPPORTED: i32 = libc::EAFNOSUPPORT;
#[cfg(windows)]
const ADDRESS_FAMILY_UNSUPPORTED: i32 = 10047; // WSAEAFNOSUPPORT

#[derive(Clone, Copy, Debug)]
pub struct UdpOptions {
    pub reuseaddr: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UdpError {
    Already,
    AddressFamilyUnsupported,
    AddressInUse,
    AddressNotAvailable,
    Closed,
    ConnectionRefused,
    #[cfg(windows)]
    ConnectionReset,
    HostUnreachable,
    Interrupted,
    Invalid,
    Io,
    MessageTooLarge,
    NetworkDown,
    NetworkUnreachable,
    NoMemory,
    NotConnected,
    Permission,
    TimedOut,
    Timeout,
    Unsupported,
}

impl UdpError {
    pub fn atom(self) -> &'static str {
        match self {
            Self::Already => "ealready",
            Self::AddressFamilyUnsupported => "eafnosupport",
            Self::AddressInUse => "eaddrinuse",
            Self::AddressNotAvailable => "eaddrnotavail",
            Self::Closed => "closed",
            Self::ConnectionRefused => "econnrefused",
            #[cfg(windows)]
            Self::ConnectionReset => "econnreset",
            Self::HostUnreachable => "ehostunreach",
            Self::Interrupted => "eintr",
            Self::Invalid => "einval",
            Self::Io => "eio",
            Self::MessageTooLarge => "emsgsize",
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

impl From<io::Error> for UdpError {
    fn from(error: io::Error) -> Self {
        if error.raw_os_error() == Some(MESSAGE_TOO_LARGE) {
            return Self::MessageTooLarge;
        }
        // The system refuses an IPv6 socket this way where it has no IPv6.
        if error.raw_os_error() == Some(ADDRESS_FAMILY_UNSUPPORTED) {
            return Self::AddressFamilyUnsupported;
        }
        match error.kind() {
            ErrorKind::AddrInUse => Self::AddressInUse,
            ErrorKind::AddrNotAvailable => Self::AddressNotAvailable,
            ErrorKind::ConnectionRefused => Self::ConnectionRefused,
            #[cfg(windows)]
            ErrorKind::ConnectionReset => Self::ConnectionReset,
            ErrorKind::HostUnreachable => Self::HostUnreachable,
            ErrorKind::Interrupted => Self::Interrupted,
            ErrorKind::InvalidInput | ErrorKind::InvalidData => Self::Invalid,
            ErrorKind::NetworkDown => Self::NetworkDown,
            ErrorKind::NetworkUnreachable => Self::NetworkUnreachable,
            ErrorKind::OutOfMemory => Self::NoMemory,
            ErrorKind::PermissionDenied => Self::Permission,
            ErrorKind::TimedOut => Self::TimedOut,
            ErrorKind::WouldBlock => Self::Timeout,
            ErrorKind::Unsupported => Self::Unsupported,
            _ => Self::Io,
        }
    }
}

#[derive(Clone)]
pub struct UdpSocket(Arc<Socket>);

impl fmt::Debug for UdpSocket {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("UdpSocket")
    }
}

impl PartialEq for UdpSocket {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for UdpSocket {}

#[derive(Debug)]
pub struct UdpOwner {
    sockets: Mutex<Option<Vec<UdpSocket>>>,
}

impl Default for UdpOwner {
    fn default() -> Self {
        Self {
            sockets: Mutex::new(Some(Vec::new())),
        }
    }
}

impl UdpOwner {
    pub fn retain(&self, socket: &UdpSocket) {
        let mut registry = lock(&self.sockets);
        let Some(sockets) = registry.as_mut() else {
            drop(registry);
            socket.close();
            return;
        };
        if sockets.len() == sockets.capacity() {
            sockets.retain(|socket| socket.is_open());
        }
        sockets.push(socket.clone());
    }

    pub fn close_all(&self) {
        let sockets = lock(&self.sockets).take().unwrap_or_default();
        for socket in sockets {
            socket.close();
        }
    }
}

impl Drop for UdpOwner {
    fn drop(&mut self) {
        self.close_all();
    }
}

struct Socket {
    ipv6: bool,
    port: u16,
    fd: Mutex<Option<UdpIo>>,
    closed: Notify,
    // The reactor holds one poll waker per direction. Reject overlapping reads
    // as inet does, and serialize writes so all writers can make progress.
    reader: AsyncMutex<()>,
    writer: AsyncMutex<()>,
}

#[derive(Clone, Copy)]
enum Direction {
    Read,
    Write,
}

#[cfg(unix)]
struct UdpIo(AsyncFd<StdUdpSocket>);

#[cfg(unix)]
impl UdpIo {
    fn new(socket: StdUdpSocket) -> io::Result<Self> {
        Ok(Self(AsyncFd::new(socket)?))
    }

    fn socket(&self) -> &StdUdpSocket {
        self.0.get_ref()
    }

    fn poll_io<T>(
        &self,
        context: &mut Context<'_>,
        direction: Direction,
        operation: impl Fn(&StdUdpSocket) -> io::Result<T>,
    ) -> Poll<io::Result<T>> {
        loop {
            let mut guard = ready!(match direction {
                Direction::Read => self.0.poll_read_ready(context),
                Direction::Write => self.0.poll_write_ready(context),
            })?;
            if let Ok(result) = guard.try_io(|socket| operation(socket.get_ref())) {
                return Poll::Ready(result);
            }
        }
    }
}

#[cfg(windows)]
struct UdpIo {
    socket: StdUdpSocket,
    reactor: TokioUdpSocket,
}

#[cfg(windows)]
impl UdpIo {
    fn new(socket: StdUdpSocket) -> io::Result<Self> {
        // Keep a handle for the immediate OS read before the reactor observes readiness.
        let reactor = TokioUdpSocket::from_std(socket.try_clone()?)?;
        Ok(Self { socket, reactor })
    }

    fn socket(&self) -> &StdUdpSocket {
        &self.socket
    }

    fn poll_io<T>(
        &self,
        context: &mut Context<'_>,
        direction: Direction,
        operation: impl Fn(&StdUdpSocket) -> io::Result<T>,
    ) -> Poll<io::Result<T>> {
        loop {
            let interest = match direction {
                Direction::Read => {
                    ready!(self.reactor.poll_recv_ready(context))?;
                    Interest::READABLE
                }
                Direction::Write => {
                    ready!(self.reactor.poll_send_ready(context))?;
                    Interest::WRITABLE
                }
            };
            match self.reactor.try_io(interest, || operation(&self.socket)) {
                Err(error) if error.kind() == ErrorKind::WouldBlock => {}
                result => return Poll::Ready(result),
            }
        }
    }
}

impl UdpSocket {
    /// The current Tokio runtime must have its I/O driver enabled.
    pub fn open(address: SocketAddr, options: UdpOptions) -> Result<Self, UdpError> {
        // As in OTP, the system decides whether an IPv6 wildcard address
        // takes IPv4 packets too.
        let domain = Domain::for_address(address);
        let socket = RawSocket::new(domain, Type::DGRAM, Some(Protocol::UDP))?;
        socket.set_nonblocking(true)?;
        // OTP ignores the option on Windows unless reuseport is also set.
        if options.reuseaddr && cfg!(not(windows)) {
            socket.set_reuse_address(true)?;
        }
        socket.bind(&address.into())?;
        let socket = StdUdpSocket::from(socket);
        let port = socket.local_addr()?.port();
        let fd = UdpIo::new(socket)?;
        Ok(Self(Arc::new(Socket {
            ipv6: address.is_ipv6(),
            port,
            fd: Mutex::new(Some(fd)),
            closed: Notify::new(),
            reader: AsyncMutex::new(()),
            writer: AsyncMutex::new(()),
        })))
    }

    pub fn port(&self) -> Result<u16, UdpError> {
        if self.is_open() {
            Ok(self.0.port)
        } else {
            Err(UdpError::Invalid)
        }
    }

    pub fn sockname(&self) -> Result<SocketAddr, UdpError> {
        let fd = lock(&self.0.fd);
        let fd = fd.as_ref().ok_or(UdpError::Invalid)?;
        Ok(fd.socket().local_addr()?)
    }

    /// No call connects a UDP socket, so an open one has no peer.
    pub fn peername(&self) -> Result<SocketAddr, UdpError> {
        Err(if self.is_open() {
            UdpError::NotConnected
        } else {
            UdpError::Invalid
        })
    }

    pub fn close(&self) {
        let mut socket = lock(&self.0.fd);
        let Some(fd) = socket.take() else {
            return;
        };
        drop(fd);
        drop(socket);
        self.0.closed.notify_waiters();
    }

    /// Whether the socket is open and can send to an address of this family.
    /// OTP checks this before the port.
    pub fn check_destination(&self, ip: IpAddr) -> Result<(), UdpError> {
        if !self.is_open() {
            Err(UdpError::Closed)
        } else if ip.is_ipv6() != self.0.ipv6 {
            Err(UdpError::AddressFamilyUnsupported)
        } else {
            Ok(())
        }
    }

    /// Without data, the payload was not iodata.
    pub async fn send(&self, ip: IpAddr, port: u16, data: Option<&[u8]>) -> Result<(), UdpError> {
        let _writer = self.0.writer.lock().await;
        self.check_destination(ip)?;
        let data = data.ok_or(UdpError::Invalid)?;
        let limit = if self.0.ipv6 {
            MAX_IPV6_PAYLOAD_SIZE
        } else {
            MAX_IPV4_PAYLOAD_SIZE
        };
        if data.len() > limit {
            return Err(UdpError::MessageTooLarge);
        }
        let destination = SocketAddr::new(ip, port);
        self.io(Direction::Write, None, |socket| {
            socket.send_to(data, destination)
        })
        .await?;
        Ok(())
    }

    pub async fn recv(
        &self,
        length: i64,
        timeout: Option<Duration>,
    ) -> Result<(SocketAddr, Vec<u8>), UdpError> {
        if !self.is_open() {
            return Err(UdpError::Closed);
        }
        if u32::try_from(length).is_err()
            || timeout.is_some_and(|duration| duration > MAX_FINITE_TIMEOUT)
        {
            return Err(UdpError::Invalid);
        }
        let _reader = self.0.reader.try_lock().map_err(|_| UdpError::Already)?;
        // The pinned inet driver ignores the requested length for UDP. The
        // system receive call determines what happens beyond its 9 KiB buffer.
        self.io(Direction::Read, timeout, |socket| {
            let mut buffer = [0; RECEIVE_BUFFER_SIZE];
            let (count, source) = socket.recv_from(&mut buffer)?;
            let mut data = Vec::new();
            data.try_reserve_exact(count)
                .map_err(|_| io::Error::from(ErrorKind::OutOfMemory))?;
            data.extend_from_slice(&buffer[..count]);
            Ok((source, data))
        })
        .await
    }

    pub fn is_open(&self) -> bool {
        lock(&self.0.fd).is_some()
    }

    async fn io<T>(
        &self,
        direction: Direction,
        timeout: Option<Duration>,
        operation: impl Fn(&StdUdpSocket) -> io::Result<T>,
    ) -> Result<T, UdpError> {
        {
            let fd = lock(&self.0.fd);
            let socket = fd.as_ref().ok_or(UdpError::Closed)?.socket();
            // A queued packet is readable before Tokio's reactor has observed
            // the readiness event. Check the OS socket even for zero timeout.
            match operation(socket) {
                Ok(value) => return Ok(value),
                Err(error) if error.kind() == ErrorKind::WouldBlock => {}
                Err(error) => return Err(error.into()),
            }
        }
        if timeout == Some(Duration::ZERO) {
            return Err(UdpError::Timeout);
        }

        let mut closed = pin!(self.0.closed.notified());
        let ready = poll_fn(|context| {
            if closed.as_mut().poll(context).is_ready() {
                return Poll::Ready(Err(UdpError::Closed));
            }
            let fd = lock(&self.0.fd);
            let fd = fd.as_ref().ok_or(UdpError::Closed)?;
            fd.poll_io(context, direction, &operation)
                .map(|result| result.map_err(UdpError::from))
        });
        match timeout {
            Some(duration) => tokio::time::timeout(duration, ready)
                .await
                .map_err(|_| UdpError::Timeout)?,
            None => ready.await,
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
