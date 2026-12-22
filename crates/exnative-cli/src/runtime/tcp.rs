use std::collections::VecDeque;
use std::fmt;
use std::future::{Future, poll_fn};
use std::io::{self, ErrorKind, Read, Write};
use std::mem;
use std::net::{Shutdown, SocketAddr};
use std::pin::pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::Poll;
use std::time::Duration;

use socket2::{Domain, Protocol, SockRef, Socket as RawSocket, Type};
use tokio::io::Interest;
use tokio::net::{TcpListener, TcpSocket as TokioSocket, TcpStream};
use tokio::sync::{Mutex as AsyncMutex, Notify};
use tokio::task::coop::consume_budget;

use super::decode_packet_runtime::Framing;

const MAX_RECV_LEN: usize = 64 * 1024 * 1024;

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

struct Socket {
    is_ipv6: bool,
    options: Mutex<SocketOptions>,
    port: u16,
    state: Mutex<State>,
    traffic: Mutex<Traffic>,
    detached: Notify,
    #[cfg(feature = "active-sockets")]
    delivery: Mutex<TcpDelivery>,
}

struct Connection {
    stream: TcpStream,
    reader: Mutex<ReadState>,
    /// The turn of the one process that may read.
    reading: AsyncMutex<()>,
    writer: AsyncMutex<()>,
    /// Whether a read has found the end of what the peer sends.
    finished: AtomicBool,
}

impl TcpSocket {
    pub fn listen(
        address: SocketAddr,
        given: GivenOptions<'_>,
        backlog: u16,
    ) -> Result<Self, TcpError> {
        // As in OTP, the system decides whether an IPv6 wildcard address
        // takes IPv4 connections too. Linux reuses a port only if the
        // connections left on it were opened with SO_REUSEADDR too, and
        // accepted sockets inherit it from here.
        let (socket, options) = open(address, given)?;
        socket.bind(address)?;
        let listener = socket.listen(backlog.into())?;
        Ok(Self::new(
            listener.local_addr()?,
            options,
            State::Listening(Arc::new(listener)),
        ))
    }

    pub async fn connect(
        address: SocketAddr,
        given: GivenOptions<'_>,
        timeout: Option<Duration>,
    ) -> Result<Self, TcpError> {
        let (stream, options) = if immediate(timeout) {
            let domain = Domain::for_address(address);
            let socket = RawSocket::new(domain, Type::STREAM, Some(Protocol::TCP))?;
            let options = SocketOptions::new(false, given, &SockRef::from(&socket));
            // Attempt the nonblocking connect once. socket2 returns immediately
            // if it would need to wait, and the attempt still reaches the peer.
            match socket.connect_timeout(&address.into(), Duration::ZERO) {
                Ok(()) => {}
                Err(error) if error.kind() == ErrorKind::TimedOut => return Err(TcpError::Timeout),
                Err(error) => return Err(error.into()),
            }
            socket.set_nonblocking(true)?;
            (TcpStream::from_std(socket.into())?, options)
        } else {
            let (socket, options) = open(address, given)?;
            let connect = async { Ok(socket.connect(address).await?) };
            (within(timeout, connect).await?, options)
        };
        Self::connected(stream, options)
    }

    pub async fn accept(&self, timeout: Option<Duration>) -> Result<Self, TcpError> {
        consume_budget().await;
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
            // As in OTP, the options that the listener has by now.
            let accepted = Self::connected(stream, lock(&self.0.options).inherited())?;
            accepted.copy_system_options(self);
            Ok(accepted)
        })
        .await
    }

    pub async fn recv(
        &self,
        length: usize,
        timeout: Option<Duration>,
    ) -> Result<Vec<u8>, TcpError> {
        // A read need not wait, as when it finds bytes, has no time or is not the
        // only one. A program that repeats such reads must let others run too.
        consume_budget().await;
        let connection = self.connection(Operation::Read)?;
        let options = *lock(&self.0.options);
        // The packet type decides how long a packet is, unless there is none.
        if options.is_active() || length > 0 && options.rules.framing != Framing::Raw {
            return Err(TcpError::Invalid);
        }
        if length > MAX_RECV_LEN {
            return Err(TcpError::NoMemory);
        }
        let _turn = connection
            .reading
            .try_lock()
            .map_err(|_| TcpError::Already)?;
        let mut ready = {
            let mut reader = lock(&connection.reader);
            reader.want(length, options.buffer());
            reader.take_ready(&options.rules)
        };
        let read = || self.read_once(&connection, false, Refusal::AtOnce);
        let result = self
            .while_open(
                Operation::Read,
                within(timeout, async {
                    loop {
                        let found = match ready.take() {
                            Some(found) => Ok(Some(found)),
                            None if immediate(timeout) => read(),
                            None => connection.stream.async_io(Interest::READABLE, read).await,
                        };
                        let end = match found {
                            Ok(Some(Found::Packet(packet))) => return Ok(self.receive(packet)),
                            // OTP does not look for more than it got then.
                            Ok(Some(Found::Short)) if immediate(timeout) => {
                                return Err(TcpError::Timeout);
                            }
                            Ok(Some(Found::More | Found::Short)) => continue,
                            Ok(Some(Found::TooLong)) => ReadEnd::TooLong,
                            Ok(Some(Found::End)) => ReadEnd::Closed,
                            // Another process has made the socket active. As in
                            // OTP, the owner gets the bytes, and this read waits.
                            Ok(None) if immediate(timeout) => return Err(TcpError::Invalid),
                            Ok(None) => std::future::pending().await,
                            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                                return Err(TcpError::Timeout);
                            }
                            Err(error) => ReadEnd::Failed(error),
                        };
                        return Err(self.end_reads(&connection, end));
                    }
                }),
            )
            .await;
        // OTP forgets the length when a timer runs out, but not if there is none.
        if result == Err(TcpError::Timeout) && !immediate(timeout) {
            lock(&connection.reader).wanted = 0;
        }
        result
    }

    /// With a timeout, the bytes of a send that takes longer still go out ahead
    /// of the next send's, as in OTP. OTP disconnects instead if the program
    /// asked it to and gave the send any time at all.
    pub async fn send(&self, bytes: &[u8]) -> Result<(), TcpError> {
        let connection = self.connection(Operation::Write)?;
        let options = *lock(&self.0.options);
        let packet;
        let bytes = match options.rules.framing.header_length() {
            0 => bytes,
            width => {
                // OTP has no error for bytes that are too many for the length
                // before them. It sends the low bytes of their number.
                let length = (bytes.len() as u64).to_be_bytes();
                packet = [&length[length.len() - width..], bytes].concat();
                &packet
            }
        };
        let (timeout, disconnects) = options.send_timeout();
        let Some(timeout) = timeout else {
            return self.write(&connection, bytes).await;
        };
        let (socket, bytes) = (self.clone(), bytes.to_vec());
        let writing = connection.clone();
        let mut write = Box::pin(async move { socket.write(&writing, &bytes).await });
        if let Ok(result) = tokio::time::timeout(timeout, &mut write).await {
            return result;
        }
        if disconnects {
            self.end_writes(&connection, TcpError::Closed, false);
        } else {
            // It keeps its turn among the writers.
            tokio::spawn(write);
        }
        Err(TcpError::Timeout)
    }

    async fn write(&self, connection: &Connection, mut bytes: &[u8]) -> Result<(), TcpError> {
        self.while_open(Operation::Write, async {
            // A program that repeats sends must let others run too.
            consume_budget().await;
            let mut unsent = Unsent::new(&self.0.traffic);
            let (_writer, is_counted) = match connection.writer.try_lock() {
                Ok(turn) => (turn, false),
                Err(_) => {
                    let is_counted = unsent.queue(bytes.len());
                    (connection.writer.lock().await, is_counted)
                }
            };
            // Even a send that fails counts, and so does an empty one.
            if !is_counted {
                lock(&self.0.traffic).send(bytes.len());
            }
            // The socket is nonblocking. The first attempt goes around the
            // reactor, which may not have seen yet that a new one is writable.
            let mut is_first = true;
            while !bytes.is_empty() {
                let sent = if mem::take(&mut is_first) {
                    (&*SockRef::from(&connection.stream)).write(bytes)
                } else {
                    connection.stream.writable().await?;
                    connection.stream.try_write(bytes)
                };
                match sent {
                    Ok(0) => return Err(self.end_writes(connection, TcpError::Closed, true)),
                    Ok(sent) => {
                        bytes = &bytes[sent..];
                        unsent.set(bytes.len());
                    }
                    Err(error)
                        if matches!(
                            error.kind(),
                            ErrorKind::Interrupted | ErrorKind::WouldBlock
                        ) =>
                    {
                        unsent.set(bytes.len());
                    }
                    // As in OTP, any error ends the connection, and only a
                    // reset may be told from its end.
                    Err(error) => {
                        let error = match self.shown(error) {
                            TcpError::ConnectionReset => TcpError::ConnectionReset,
                            _ => TcpError::Closed,
                        };
                        return Err(self.end_writes(connection, error, true));
                    }
                }
            }
            Ok(())
        })
        .await
    }

    /// Counts a packet that the program gets.
    fn receive(&self, packet: Packet) -> Vec<u8> {
        lock(&self.0.traffic).receive(packet.length);
        packet.data
    }

    /// The error for a payload that is not iodata. OTP looks the port up
    /// first, so a closed one reports `closed`. Otherwise the VM refuses the
    /// payload before the driver sees it, so the `closed` that the first send
    /// after EOF reports is still due to the next one.
    pub fn refuse_payload(&self) -> TcpError {
        match *lock(&self.0.state) {
            State::Closed => TcpError::Closed,
            _ => TcpError::Invalid,
        }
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

    #[cfg(feature = "active-sockets")]
    pub fn is_ipv6(&self) -> bool {
        self.0.is_ipv6
    }

    pub fn sockname(&self) -> Result<SocketAddr, TcpError> {
        let mut state = lock(&self.0.state);
        match &*state {
            State::Listening(listener) => Ok(listener.local_addr()?),
            State::Connected(connection) => Ok(connection.stream.local_addr()?),
            _ => Err(state.error(Operation::Port).unwrap_or(TcpError::Io)),
        }
    }

    /// As in OTP, a connection that both ends have finished has no peer.
    pub fn peername(&self) -> Result<SocketAddr, TcpError> {
        match &*lock(&self.0.state) {
            State::Connected(connection) => Ok(connection.stream.peer_addr()?),
            State::Listening(_) | State::Disconnected { .. } => Err(TcpError::NotConnected),
            State::Closed => Err(TcpError::Invalid),
        }
    }

    pub fn close(&self) {
        #[cfg(feature = "active-sockets")]
        let mut delivery = lock(&self.0.delivery);
        #[cfg(feature = "active-sockets")]
        delivery.close();
        let _ = self.detach(State::Closed, Operation::Shutdown);
    }

    fn new(address: SocketAddr, options: SocketOptions, state: State) -> Self {
        Self(Arc::new(Socket {
            is_ipv6: address.is_ipv6(),
            options: Mutex::new(options),
            port: address.port(),
            state: Mutex::new(state),
            traffic: Mutex::default(),
            detached: Notify::new(),
            #[cfg(feature = "active-sockets")]
            delivery: Mutex::default(),
        }))
    }

    fn connected(stream: TcpStream, options: SocketOptions) -> Result<Self, TcpError> {
        let address = stream.local_addr()?;
        let connection = Connection {
            stream,
            reader: Mutex::default(),
            reading: AsyncMutex::default(),
            writer: AsyncMutex::default(),
            finished: AtomicBool::new(false),
        };
        Ok(Self::new(
            address,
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
