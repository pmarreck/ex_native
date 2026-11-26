use std::collections::VecDeque;
use std::fmt;
use std::future::{Future, poll_fn};
use std::io::{self, ErrorKind, Read};
use std::mem;
use std::net::{Ipv4Addr, Shutdown, SocketAddrV4};
use std::pin::pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::Poll;
use std::time::Duration;

use socket2::{Domain, Protocol, SockRef, Socket as RawSocket, Type};
use tokio::io::Interest;
use tokio::net::{TcpListener, TcpSocket as TokioSocket, TcpStream};
use tokio::sync::{Mutex as AsyncMutex, Notify};

const MAX_RECV_LEN: usize = 64 * 1024 * 1024;
// The default raw buffer size of the pinned OTP TCP driver.
const READ_CHUNK: usize = 9 * 1024;

#[derive(Clone, Copy, Debug)]
pub struct TcpOptions {
    pub exit_on_close: bool,
}

impl Default for TcpOptions {
    fn default() -> Self {
        Self {
            exit_on_close: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TcpError {
    Already,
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

impl From<io::Error> for TcpError {
    fn from(error: io::Error) -> Self {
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

#[derive(Clone)]
pub struct TcpSocket(Arc<Socket>);

impl fmt::Debug for TcpSocket {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("TcpSocket")
    }
}

impl PartialEq for TcpSocket {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for TcpSocket {}

#[derive(Debug)]
pub struct TcpOwner {
    sockets: Mutex<Option<Vec<TcpSocket>>>,
}

impl Default for TcpOwner {
    fn default() -> Self {
        Self {
            sockets: Mutex::new(Some(Vec::new())),
        }
    }
}

impl TcpOwner {
    pub fn retain(&self, socket: &TcpSocket) {
        let mut registry = lock(&self.sockets);
        let Some(sockets) = registry.as_mut() else {
            drop(registry);
            socket.close();
            return;
        };
        if sockets.len() == sockets.capacity() {
            sockets.retain(|socket| lock(&socket.0.state).is_live());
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

impl Drop for TcpOwner {
    fn drop(&mut self) {
        self.close_all();
    }
}

struct Socket {
    options: TcpOptions,
    port: u16,
    state: Mutex<State>,
    detached: Notify,
}

enum State {
    Listening(Arc<TcpListener>),
    Connected(Arc<Connection>),
    Disconnected {
        read_closed: bool,
        write_closed: bool,
    },
    Closed,
}

#[derive(Clone, Copy)]
enum Operation {
    Accept,
    Read,
    Write,
    Shutdown,
    Port,
}

impl State {
    fn is_live(&self) -> bool {
        matches!(self, Self::Listening(_) | Self::Connected(_))
    }

    fn error(&mut self, operation: Operation) -> Option<TcpError> {
        use Operation::{Accept, Port, Read, Shutdown, Write};
        match (self, operation) {
            (Self::Listening(_), Accept | Port)
            | (Self::Connected(_), Port | Read | Write | Shutdown) => None,
            (Self::Listening(_), Read | Write | Shutdown) => Some(TcpError::NotConnected),
            (Self::Connected(_), Accept) | (Self::Closed, Port) => Some(TcpError::Invalid),
            (Self::Disconnected { .. }, Port) => Some(TcpError::BadFileDescriptor),
            (Self::Disconnected { .. }, Accept) => Some(TcpError::Invalid),
            (
                Self::Disconnected {
                    read_closed,
                    write_closed,
                },
                Read,
            ) if *read_closed => {
                *read_closed = false;
                *write_closed = false;
                Some(TcpError::Closed)
            }
            (Self::Disconnected { write_closed, .. }, Write) if *write_closed => {
                *write_closed = false;
                Some(TcpError::Closed)
            }
            (Self::Disconnected { .. }, Read | Write | Shutdown) => Some(TcpError::NotConnected),
            (Self::Closed, Accept | Read | Write | Shutdown) => Some(TcpError::Closed),
        }
    }
}

struct Connection {
    stream: TcpStream,
    reader: AsyncMutex<ReadState>,
    writer: AsyncMutex<()>,
}

#[derive(Default)]
struct ReadState {
    buffered: VecDeque<u8>,
    eof: bool,
}

impl ReadState {
    fn take_ready(&mut self, length: usize) -> Option<Vec<u8>> {
        if self.buffered.len() < length || self.buffered.is_empty() {
            return None;
        }
        if length == 0 || length == self.buffered.len() {
            return Some(mem::take(&mut self.buffered).into());
        }
        // Smaller reads can drain a prefix retained by an earlier, longer
        // request without shifting or copying the unread remainder.
        Some(self.buffered.drain(..length).collect())
    }

    fn read(&mut self, stream: &TcpStream, length: usize) -> io::Result<usize> {
        let remaining = if length == 0 {
            READ_CHUNK
        } else {
            (length - self.buffered.len()).min(READ_CHUNK)
        };
        let mut chunk = [0; READ_CHUNK];
        // The socket remains nonblocking. Taking the direct read path makes a
        // zero timeout see bytes the kernel received before the reactor polls.
        let socket = SockRef::from(stream);
        let count = (&*socket).read(&mut chunk[..remaining])?;
        self.buffered
            .try_reserve(count)
            .map_err(|error| io::Error::new(ErrorKind::OutOfMemory, error))?;
        self.buffered.extend(&chunk[..count]);
        Ok(count)
    }
}

impl TcpSocket {
    pub fn listen(ip: Ipv4Addr, port: u16, options: TcpOptions) -> Result<Self, TcpError> {
        let socket = TokioSocket::new_v4()?;
        socket.bind(SocketAddrV4::new(ip, port).into())?;
        let listener = socket.listen(5)?;
        let port = listener.local_addr()?.port();
        Ok(Self::new(
            port,
            options,
            State::Listening(Arc::new(listener)),
        ))
    }

    pub async fn connect(
        ip: Ipv4Addr,
        port: u16,
        options: TcpOptions,
        timeout: Option<Duration>,
    ) -> Result<Self, TcpError> {
        let address = SocketAddrV4::new(ip, port);
        let stream = if immediate(timeout) {
            let socket = RawSocket::new(Domain::IPV4, Type::STREAM, Some(Protocol::TCP))?;
            // Attempt the nonblocking connect once. socket2 returns immediately
            // if it would need to wait, and the attempt still reaches the peer.
            match socket.connect_timeout(&address.into(), Duration::ZERO) {
                Ok(()) => {}
                Err(error) if error.kind() == ErrorKind::TimedOut => return Err(TcpError::Timeout),
                Err(error) => return Err(error.into()),
            }
            socket.set_nonblocking(true)?;
            TcpStream::from_std(socket.into())?
        } else {
            within(timeout, async { Ok(TcpStream::connect(address).await?) }).await?
        };
        Self::connected(stream, options)
    }

    pub async fn accept(&self, timeout: Option<Duration>) -> Result<Self, TcpError> {
        let listener = {
            let mut state = lock(&self.0.state);
            match &*state {
                State::Listening(listener) => listener.clone(),
                _ => return Err(state.error(Operation::Accept).unwrap_or(TcpError::Io)),
            }
        };
        self.while_open(Operation::Accept, async {
            let stream = if immediate(timeout) {
                let (socket, _) = SockRef::from(&*listener).accept()?;
                socket.set_nonblocking(true)?;
                TcpStream::from_std(socket.into())?
            } else {
                within(timeout, async { Ok(listener.accept().await?.0) }).await?
            };
            Self::connected(stream, self.0.options)
        })
        .await
    }

    pub async fn recv(
        &self,
        length: usize,
        timeout: Option<Duration>,
    ) -> Result<Vec<u8>, TcpError> {
        let connection = self.connection(Operation::Read)?;
        if length > MAX_RECV_LEN {
            return Err(TcpError::NoMemory);
        }
        let mut reader = connection
            .reader
            .try_lock()
            .map_err(|_| TcpError::Already)?;
        self.while_open(
            Operation::Read,
            within(timeout, async {
                if reader.eof {
                    return Err(TcpError::Closed);
                }
                loop {
                    if let Some(bytes) = reader.take_ready(length) {
                        return Ok(bytes);
                    }
                    let count = if immediate(timeout) {
                        reader.read(&connection.stream, length)
                    } else {
                        connection
                            .stream
                            .async_io(Interest::READABLE, || {
                                reader.read(&connection.stream, length)
                            })
                            .await
                    };
                    match count {
                        Ok(0) => return Err(self.read_eof(&mut reader)),
                        Ok(_) => {}
                        Err(error) if error.kind() == ErrorKind::Interrupted => {}
                        Err(error)
                            if matches!(
                                error.kind(),
                                ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted
                            ) =>
                        {
                            return Err(self.read_eof(&mut reader));
                        }
                        Err(error) => return Err(error.into()),
                    }
                }
            }),
        )
        .await
    }

    pub async fn send(&self, mut bytes: &[u8]) -> Result<(), TcpError> {
        let connection = self.connection(Operation::Write)?;
        self.while_open(Operation::Write, async {
            let _writer = connection.writer.lock().await;
            while !bytes.is_empty() {
                connection.stream.writable().await?;
                match connection.stream.try_write(bytes) {
                    Ok(0) => return Err(self.disconnect_after_write()),
                    Ok(sent) => bytes = &bytes[sent..],
                    Err(error)
                        if matches!(
                            error.kind(),
                            ErrorKind::Interrupted | ErrorKind::WouldBlock
                        ) => {}
                    Err(error)
                        if matches!(
                            error.kind(),
                            ErrorKind::BrokenPipe
                                | ErrorKind::NotConnected
                                | ErrorKind::ConnectionReset
                                | ErrorKind::ConnectionAborted
                        ) =>
                    {
                        return Err(self.disconnect_after_write());
                    }
                    Err(error) => return Err(error.into()),
                }
            }
            Ok(())
        })
        .await
    }

    pub fn shutdown(&self, mode: Shutdown) -> Result<(), TcpError> {
        let mut state = lock(&self.0.state);
        match &*state {
            State::Connected(connection) => Ok(SockRef::from(&connection.stream).shutdown(mode)?),
            _ => Err(state.error(Operation::Shutdown).unwrap_or(TcpError::Io)),
        }
    }

    pub fn port(&self) -> Result<u16, TcpError> {
        match lock(&self.0.state).error(Operation::Port) {
            Some(error) => Err(error),
            None => Ok(self.0.port),
        }
    }

    pub fn close(&self) {
        self.detach(State::Closed, Operation::Shutdown);
    }

    fn new(port: u16, options: TcpOptions, state: State) -> Self {
        Self(Arc::new(Socket {
            options,
            port,
            state: Mutex::new(state),
            detached: Notify::new(),
        }))
    }

    fn connected(stream: TcpStream, options: TcpOptions) -> Result<Self, TcpError> {
        let port = stream.local_addr()?.port();
        let connection = Connection {
            stream,
            reader: AsyncMutex::default(),
            writer: AsyncMutex::default(),
        };
        Ok(Self::new(
            port,
            options,
            State::Connected(Arc::new(connection)),
        ))
    }

    fn connection(&self, operation: Operation) -> Result<Arc<Connection>, TcpError> {
        let mut state = lock(&self.0.state);
        match &*state {
            State::Connected(connection) => Ok(connection.clone()),
            _ => Err(state.error(operation).unwrap_or(TcpError::Io)),
        }
    }

    fn read_eof(&self, reader: &mut ReadState) -> TcpError {
        reader.buffered = VecDeque::new();
        reader.eof = true;
        if self.0.options.exit_on_close {
            self.detach(
                State::Disconnected {
                    read_closed: false,
                    write_closed: true,
                },
                Operation::Read,
            )
        } else {
            TcpError::Closed
        }
    }

    fn disconnect_after_write(&self) -> TcpError {
        self.detach(
            State::Disconnected {
                read_closed: true,
                write_closed: false,
            },
            Operation::Write,
        )
    }

    fn detach(&self, next: State, operation: Operation) -> TcpError {
        let previous = {
            let mut state = lock(&self.0.state);
            if matches!(*state, State::Closed) {
                return TcpError::Closed;
            }
            if state.is_live() || matches!(next, State::Closed) {
                mem::replace(&mut *state, next)
            } else {
                return state.error(operation).unwrap_or(TcpError::Io);
            }
        };
        if let State::Connected(connection) = previous {
            let _ = SockRef::from(&connection.stream).shutdown(Shutdown::Both);
        }
        self.0.detached.notify_waiters();
        TcpError::Closed
    }

    async fn while_open<T>(
        &self,
        operation: Operation,
        work: impl Future<Output = Result<T, TcpError>>,
    ) -> Result<T, TcpError> {
        let mut detached = pin!(self.0.detached.notified());
        let mut work = pin!(work);
        poll_fn(|context| {
            // Register before checking the state so close cannot happen in
            // between an open-state check and registration of this waker.
            let _ = detached.as_mut().poll(context);
            if let Some(error) = lock(&self.0.state).error(operation) {
                return Poll::Ready(Err(error));
            }
            work.as_mut().poll(context)
        })
        .await
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poison| poison.into_inner())
}

fn immediate(timeout: Option<Duration>) -> bool {
    timeout.is_some_and(|duration| duration.is_zero())
}

async fn within<T>(
    timeout: Option<Duration>,
    work: impl Future<Output = Result<T, TcpError>>,
) -> Result<T, TcpError> {
    match timeout {
        Some(duration) if !duration.is_zero() => tokio::time::timeout(duration, work)
            .await
            .map_err(|_| TcpError::Timeout)?,
        _ => work.await,
    }
}
