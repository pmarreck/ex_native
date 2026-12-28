//! One owner drives Rustls over an established nonblocking Tokio stream.
//! A failed or canceled upgrade drops the underlying TCP connection.
use super::{ClientPolicy, ConfigError, ServerPolicy};
use rustls::{Connection, ProtocolVersion};
use socket2::SockRef;
use std::collections::VecDeque;
use std::io::{self, ErrorKind, Read, Write};
use std::net::{Shutdown, SocketAddr};
use std::sync::{
    Mutex, MutexGuard,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::sync::Mutex as AsyncMutex;
use tokio::task::coop::consume_budget;

const RECORD: usize = 16 * 1024;
const MAX_RECV: usize = 64 * 1024 * 1024;

#[derive(Debug)]
pub enum UpgradeError {
    Policy(ConfigError),
    Io(io::Error),
}

impl ClientPolicy {
    pub async fn upgrade(&self, tcp: TcpStream, name: &str) -> Result<TlsStream, UpgradeError> {
        let session = self.connect(name).map_err(UpgradeError::Policy)?;
        TlsStream::handshake(tcp, session.into())
            .await
            .map_err(UpgradeError::Io)
    }
}

impl ServerPolicy {
    pub async fn upgrade(&self, tcp: TcpStream) -> Result<TlsStream, UpgradeError> {
        let session = self.accept().map_err(UpgradeError::Policy)?;
        TlsStream::handshake(tcp, session.into())
            .await
            .map_err(UpgradeError::Io)
    }
}

/// Each direction has its own turn. Lock Rustls only during synchronous
/// state transitions, never while waiting for a peer or the other direction.
pub struct TlsStream {
    tcp: TcpStream,
    session: Mutex<Connection>,
    received: AsyncMutex<VecDeque<u8>>,
    writing: AsyncMutex<()>,
    closed: AtomicBool,
    write_failed: AtomicBool,
    failed: AtomicBool,
}

impl TlsStream {
    async fn handshake(tcp: TcpStream, session: Connection) -> io::Result<Self> {
        let stream = Self {
            tcp,
            session: Mutex::new(session),
            received: AsyncMutex::default(),
            writing: AsyncMutex::new(()),
            closed: AtomicBool::new(false),
            write_failed: AtomicBool::new(false),
            failed: AtomicBool::new(false),
        };
        while stream.session().is_handshaking() {
            stream.flush().await?;
            if stream.session().is_handshaking() {
                stream.read_records().await?;
            }
        }
        stream.flush().await?;
        Ok(stream)
    }

    fn session(&self) -> MutexGuard<'_, Connection> {
        self.session.lock().expect("poisoned TLS connection")
    }

    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.tcp.local_addr()
    }
    pub fn peer_addr(&self) -> io::Result<SocketAddr> {
        self.tcp.peer_addr()
    }
    pub fn version(&self) -> Option<ProtocolVersion> {
        self.session().protocol_version()
    }
    pub fn alpn(&self) -> Option<Vec<u8>> {
        self.session().alpn_protocol().map(<[u8]>::to_vec)
    }
    pub fn certificate(&self) -> Option<Vec<u8>> {
        self.session()
            .peer_certificates()?
            .first()
            .map(|der| der.to_vec())
    }
    pub fn server_name(&self) -> Option<String> {
        match &*self.session() {
            Connection::Server(server) => server.server_name().map(str::to_owned),
            Connection::Client(_) => None,
        }
    }

    fn ensure_live(&self) -> io::Result<()> {
        if self.failed.load(Ordering::Acquire) {
            return Err(ErrorKind::BrokenPipe.into());
        }
        Ok(())
    }

    fn abort(&self) {
        self.failed.store(true, Ordering::Release);
        // Wake the other direction even if it is waiting for socket readiness.
        let _ = SockRef::from(&self.tcp).shutdown(Shutdown::Both);
    }

    /// Never retry a partial upload. A server may have sent an early
    /// response, so a failed or canceled write leaves the reader intact.
    fn stop_writing(&self) {
        self.write_failed.store(true, Ordering::Release);
        let _ = SockRef::from(&self.tcp).shutdown(Shutdown::Write);
    }

    pub async fn send(&self, bytes: &[u8]) -> io::Result<()> {
        let _turn = self.writing.lock().await;
        self.ensure_live()?;
        if self.closed.load(Ordering::Acquire) || self.write_failed.load(Ordering::Acquire) {
            return Err(ErrorKind::BrokenPipe.into());
        }
        let mut pending = PendingSend(Some(self));
        for chunk in bytes.chunks(RECORD) {
            self.session().writer().write_all(chunk)?;
            self.flush().await?;
        }
        pending.0 = None;
        Ok(())
    }

    /// Receive exactly length bytes, or available bytes for length zero.
    /// Cancellation keeps partially collected bytes. Only an authenticated
    /// close_notify returns None. Truncation yields UnexpectedEof.
    pub async fn recv(&self, length: usize) -> io::Result<Option<Vec<u8>>> {
        if length > MAX_RECV {
            return Err(ErrorKind::InvalidInput.into());
        }
        let mut received = self.received.lock().await;
        loop {
            self.ensure_live()?;
            if self.closed.load(Ordering::Acquire) {
                return Ok(None);
            }
            if received.len() >= length.max(1) {
                let count = if length == 0 { received.len() } else { length };
                return Ok(Some(received.drain(..count).collect()));
            }
            let mut chunk = [0; RECORD];
            let result = self.session().reader().read(&mut chunk);
            match result {
                Ok(0) => {
                    received.clear();
                    self.closed.store(true, Ordering::Release);
                    return Ok(None);
                }
                Ok(n) => received.extend(&chunk[..n]),
                Err(err) if err.kind() == ErrorKind::WouldBlock => {
                    self.read_records().await?;
                }
                Err(err) => {
                    self.abort();
                    return Err(err);
                }
            }
        }
    }

    /// Flush the final records and half-close before discarding unread TCP
    /// input. Dropping a socket with pending input can reset the connection
    /// before the peer receives our response. Bound both time and bytes.
    pub async fn close(self) -> io::Result<()> {
        self.close_with_limit(super::owner::DEFAULT_GRACE).await
    }

    pub(super) async fn close_with_limit(self, limit: Duration) -> io::Result<()> {
        tokio::time::timeout(limit, self.finish())
            .await
            .map_err(|_| io::Error::from(ErrorKind::TimedOut))?
    }

    async fn finish(self) -> io::Result<()> {
        self.ensure_live()?;
        if !self.write_failed.load(Ordering::Acquire) {
            self.session().send_close_notify();
            self.flush().await?;
            SockRef::from(&self.tcp).shutdown(Shutdown::Write)?;
        }
        let mut remaining = MAX_RECV;
        let mut discard = [0; RECORD];
        while remaining > 0 {
            consume_budget().await;
            self.tcp.readable().await?;
            let room = remaining.min(discard.len());
            match self.tcp.try_read(&mut discard[..room]) {
                Ok(0) => return Ok(()),
                Ok(n) => remaining -= n,
                Err(err) if err.kind() == ErrorKind::WouldBlock => continue,
                Err(err) => return Err(err),
            }
        }
        Err(ErrorKind::FileTooLarge.into())
    }

    async fn read_records(&self) -> io::Result<()> {
        loop {
            consume_budget().await;
            // A protocol reply (for example KeyUpdate) may have been
            // queued by Rustls. It must not stall the next incoming record.
            let mut interest = tokio::io::Interest::READABLE;
            if !self.write_failed.load(Ordering::Acquire)
                && self.session().wants_write()
                && self.writing.try_lock().is_ok()
            {
                interest |= tokio::io::Interest::WRITABLE;
            }
            let ready = self.tcp.ready(interest).await?;
            if ready.is_writable()
                && let Ok(_turn) = self.writing.try_lock()
                && !self.write_failed.load(Ordering::Acquire)
                && self.write_once().is_err()
            {
                self.stop_writing();
            }
            if !ready.is_readable() {
                continue;
            }
            let result = self.session().read_tls(&mut Nonblocking(&self.tcp));
            match result {
                Ok(0) => {
                    self.abort();
                    return Err(ErrorKind::UnexpectedEof.into());
                }
                Ok(_) => break,
                Err(err) if err.kind() == ErrorKind::WouldBlock => continue,
                Err(err) => {
                    self.abort();
                    return Err(err);
                }
            }
        }
        let result = self.session().process_new_packets();
        if let Err(err) = result {
            self.failed.store(true, Ordering::Release);
            // Best effort, without waiting indefinitely on an unresponsive peer.
            if !self.write_failed.load(Ordering::Acquire) {
                let _ = tokio::time::timeout(Duration::from_secs(1), self.flush()).await;
            }
            self.abort();
            return Err(io::Error::new(ErrorKind::InvalidData, err));
        }
        Ok(())
    }

    async fn flush(&self) -> io::Result<()> {
        while self.session().wants_write() {
            consume_budget().await;
            self.tcp.writable().await?;
            self.write_once()?;
        }
        Ok(())
    }

    fn write_once(&self) -> io::Result<()> {
        let mut session = self.session();
        if !session.wants_write() {
            return Ok(());
        }
        match session.write_tls(&mut Nonblocking(&self.tcp)) {
            Ok(0) => Err(ErrorKind::WriteZero.into()),
            Ok(_) => Ok(()),
            Err(err) if err.kind() == ErrorKind::WouldBlock => Ok(()),
            Err(err) => Err(err),
        }
    }
}

struct PendingSend<'a>(Option<&'a TlsStream>);

impl Drop for PendingSend<'_> {
    fn drop(&mut self) {
        if let Some(stream) = self.0 {
            stream.stop_writing();
        }
    }
}

struct Nonblocking<'a>(&'a TcpStream);

impl Read for Nonblocking<'_> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        self.0.try_read(bytes)
    }
}

impl Write for Nonblocking<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.try_write(bytes)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
