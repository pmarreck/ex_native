// OTP makes a sender wait once this many bytes are left for the system, until
// no more than the lower number are.
const BUSY_SIZE: usize = 8 * 1024;
const FREE_SIZE: usize = 4 * 1024;

/// How long OTP lets a close wait for the system to take what is left, and how
/// long if the peer takes none of it.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(180);
const STALLED_TIMEOUT: Duration = Duration::from_secs(5);

/// What sends have left for the system to take.
#[derive(Default)]
struct Outgoing {
    bytes: VecDeque<u8>,
    /// Whether other senders have to wait.
    is_busy: bool,
    /// How many times they had to no longer. It tells the one that made the
    /// connection busy that its own bytes count as sent.
    freed: u64,
    /// Whether a task writes the bytes.
    is_flushing: bool,
    /// Whether a file goes out. The bytes that come after it wait.
    has_file: bool,
    /// What to shut down after the bytes.
    shutdown: Option<Shutdown>,
    /// Why the connection ended, for a sender that waits.
    failure: Option<TcpError>,
    /// Set once the program has closed the socket. Its connection ends after the
    /// bytes, and the program does not end before.
    lingering: Option<Lingering>,
    /// Set once nothing may write any more.
    is_over: bool,
    /// Set if a write syscall consumed a peer reset before a concurrent read
    /// observed EOF, so readers with show_econnreset still report :econnreset.
    write_reset: bool,
}

/// How a send went on.
enum Queued {
    Done,
    /// Another sender has made the connection busy.
    Suspended,
    /// This one has, for as long as this many times free.
    Waits(u64),
    Failed(io::Error),
    /// The program has shut down what it sends to.
    ShutDown,
    TimedOut,
}

impl Outgoing {
    fn take_written(&mut self, count: usize, traffic: &Mutex<Traffic>) {
        self.bytes.drain(..count);
        if self.bytes.is_empty() {
            // It may have been much larger than what follows.
            self.bytes = VecDeque::new();
        }
        lock(traffic).set_unsent(self.bytes.len());
        if !self.has_file {
            self.free_if_low();
        }
    }

    fn free_if_low(&mut self) {
        if self.is_busy && self.bytes.len() <= FREE_SIZE {
            self.free();
        }
    }

    fn free(&mut self) {
        self.is_busy = false;
        self.freed += 1;
    }
}

impl TcpSocket {
    /// Sends the bytes, or leaves what the system does not take now for later.
    /// As in OTP, only a sender that adds much to what others have left waits
    /// for that, and only it has a timeout. What it has added goes out in any
    /// case, unless the program wants a timeout to end the connection.
    pub async fn send(&self, bytes: &[u8]) -> Result<(), TcpError> {
        // A program that repeats sends must let others run too.
        consume_budget().await;
        let connection = self.connection(Operation::Write)?;
        let (options, freed) = loop {
            let mut changed = pin!(connection.changed.notified());
            changed.as_mut().enable();
            // OTP looks at the options only once a sender may go on.
            let options = *lock(&self.0.options);
            match self.queue(&connection, bytes, &options) {
                Queued::Done => return Ok(()),
                Queued::TimedOut => return Err(TcpError::Timeout),
                Queued::Suspended => {
                    self.while_open(Operation::Write, async {
                        changed.await;
                        Ok(())
                    })
                    .await?;
                }
                Queued::Waits(freed) => break (options, freed),
                // As in OTP, any error ends the connection, and only a reset may
                // be told from its end.
                Queued::Failed(error) => {
                    let error = self.end_of(error);
                    return Err(self.end_writes(&connection, error, Told::Reader));
                }
                Queued::ShutDown => {
                    return Err(self.end_writes(&connection, TcpError::Closed, Told::Reader));
                }
            }
        };
        let (timeout, disconnects) = options.send_timeout();
        let is_free = |outgoing: &Outgoing| outgoing.freed != freed;
        let wait = self.while_open(Operation::Write, async {
            connection.until(is_free).await;
            Ok(())
        });
        match within(timeout, wait).await {
            Err(TcpError::Timeout) => {
                {
                    let mut outgoing = lock(&connection.outgoing);
                    // It may have become free just now.
                    if is_free(&outgoing) {
                        return Ok(());
                    }
                    outgoing.free();
                }
                connection.changed.notify_waiters();
                if disconnects {
                    self.end_writes(&connection, TcpError::Closed, Told::Nobody);
                }
                Err(TcpError::Timeout)
            }
            Err(error) => Err(lock(&connection.outgoing).failure.take().unwrap_or(error)),
            Ok(()) => Ok(()),
        }
    }

    fn queue(&self, connection: &Arc<Connection>, bytes: &[u8], options: &SocketOptions) -> Queued {
        let mut outgoing = lock(&connection.outgoing);
        if outgoing.is_busy {
            return Queued::Suspended;
        }
        if outgoing.shutdown.is_some() {
            return Queued::ShutDown;
        }
        // OTP has no error for bytes that are too many for the length before
        // them. It sends the low bytes of their number.
        let length = (bytes.len() as u64).to_be_bytes();
        let header = &length[length.len() - options.rules.framing.header_length()..];
        let packet;
        let bytes = if header.is_empty() {
            bytes
        } else {
            packet = [header, bytes].concat();
            &packet
        };
        // Even a send that fails counts, and so does an empty one.
        lock(&self.0.traffic).send(bytes.len());
        if outgoing.bytes.is_empty() && !outgoing.has_file {
            // The socket is nonblocking. This goes around the reactor, which may
            // not have seen yet that a new one is writable.
            let sent = match bytes {
                [] => 0,
                bytes => match (&*SockRef::from(&connection.stream)).write(bytes) {
                    Ok(sent) => sent,
                    Err(error) if is_temporary(&error) => 0,
                    Err(error) => {
                        if is_reset_error(&error) {
                            outgoing.write_reset = true;
                        }
                        return Queued::Failed(error);
                    }
                },
            };
            if sent < bytes.len() {
                outgoing.bytes = bytes[sent..].to_vec().into();
                lock(&self.0.traffic).set_unsent(outgoing.bytes.len());
                self.start_flushing(connection, &mut outgoing);
            }
            return Queued::Done;
        }
        outgoing.bytes.extend(bytes);
        lock(&self.0.traffic).set_unsent(outgoing.bytes.len());
        if outgoing.bytes.len() < BUSY_SIZE {
            return Queued::Done;
        }
        if options.send_timeout().0.is_some_and(|time| time.is_zero()) {
            return Queued::TimedOut;
        }
        outgoing.is_busy = true;
        Queued::Waits(outgoing.freed)
    }

    fn start_flushing(&self, connection: &Arc<Connection>, outgoing: &mut Outgoing) {
        if !mem::replace(&mut outgoing.is_flushing, true) {
            tokio::spawn(self.clone().flush(connection.clone()));
        }
    }

    /// Writes what sends have left, until that is all or a file is next.
    async fn flush(self, connection: Arc<Connection>) {
        loop {
            let ready = connection.writable().await;
            // Another task may start as soon as this one no longer has the lock.
            let (failure, is_done) = {
                let mut outgoing = lock(&connection.outgoing);
                if outgoing.is_over || outgoing.has_file {
                    outgoing.is_flushing = false;
                    return;
                }
                let written = match ready {
                    Err(error) => Err(error),
                    Ok(()) => connection.stream.try_write(outgoing.bytes.as_slices().0),
                };
                match written {
                    Ok(count) => {
                        outgoing.take_written(count, &self.0.traffic);
                        if outgoing.bytes.is_empty() {
                            outgoing.is_flushing = false;
                            connection.finish_output(&mut outgoing);
                        }
                        (None, !outgoing.is_flushing)
                    }
                    Err(error) if is_temporary(&error) => continue,
                    Err(error) => {
                        outgoing.is_flushing = false;
                        if is_reset_error(&error) {
                            outgoing.write_reset = true;
                        }
                        (Some(error), true)
                    }
                }
            };
            connection.changed.notify_waiters();
            if let Some(error) = failure {
                return self.fail_output(&connection, error);
            }
            if is_done {
                return;
            }
        }
    }

    /// Ends a connection that did not take what sends have left. A sender that
    /// waits hears of it, or else the next one.
    fn fail_output(&self, connection: &Connection, error: io::Error) {
        let error = self.end_of(error);
        let told = {
            let mut outgoing = lock(&connection.outgoing);
            if outgoing.lingering.is_some() {
                drop(outgoing);
                return connection.abandon();
            }
            if outgoing.is_busy {
                outgoing.failure = Some(error);
                Told::Reader
            } else {
                Told::ReaderAndSender
            }
        };
        self.end_writes(connection, error, told);
    }

    /// The end of a connection as a sender sees it.
    fn end_of(&self, error: io::Error) -> TcpError {
        match self.shown(error) {
            TcpError::ConnectionReset => TcpError::ConnectionReset,
            _ => TcpError::Closed,
        }
    }

    pub fn shutdown_socket(&self, mode: Shutdown) -> Result<(), TcpError> {
        let connection = self.connection(Operation::Shutdown)?;
        let mut outgoing = lock(&connection.outgoing);
        if mode != Shutdown::Read && !outgoing.bytes.is_empty() {
            outgoing.shutdown = Some(mode);
            return Ok(());
        }
        Ok(SockRef::from(&connection.stream).shutdown(mode)?)
    }

    /// Closes the socket for a call of the program, which waits as in OTP for
    /// the system to take what sends have left. It goes on without the caller
    /// if that takes too long.
    pub async fn close_after_output(&self) {
        if let Ok(connection) = self.connection(Operation::Port) {
            let linger = SockRef::from(&connection.stream).linger().ok().flatten();
            let unsent = lock(&connection.outgoing).bytes.len();
            if unsent > 0 && linger != Some(Duration::ZERO) {
                self.wait_for_output(&connection, linger, unsent).await;
            }
        }
        self.close();
    }

    async fn wait_for_output(
        &self,
        connection: &Connection,
        linger: Option<Duration>,
        unsent: usize,
    ) {
        let taken = connection.until(|outgoing| outgoing.bytes.is_empty() || outgoing.is_over);
        let mut taken = pin!(taken);
        let started = tokio::time::Instant::now();
        let timeout = linger.unwrap_or(CLOSE_TIMEOUT);
        while let Some(left) = timeout.checked_sub(started.elapsed()) {
            let step = left.min(STALLED_TIMEOUT);
            if tokio::time::timeout(step, taken.as_mut()).await.is_ok() {
                return;
            }
            if step == STALLED_TIMEOUT && lock(&connection.outgoing).bytes.len() == unsent {
                return;
            }
        }
    }
}

impl Connection {
    /// Waits until the system takes more, or until nothing may write any more.
    async fn writable(&self) -> io::Result<()> {
        let mut over = pin!(self.until(|outgoing| outgoing.is_over));
        let mut writable = pin!(self.stream.writable());
        poll_fn(|context| match over.as_mut().poll(context) {
            Poll::Ready(()) => Poll::Ready(Ok(())),
            Poll::Pending => writable.as_mut().poll(context),
        })
        .await
    }

    /// Waits until something is true of what is left to send.
    async fn until(&self, is_done: impl Fn(&Outgoing) -> bool) {
        loop {
            let mut changed = pin!(self.changed.notified());
            changed.as_mut().enable();
            if is_done(&lock(&self.outgoing)) {
                return;
            }
            changed.await;
        }
    }

    /// Does what had to wait for the system to take everything.
    fn finish_output(&self, outgoing: &mut Outgoing) {
        if let Some(mode) = outgoing.shutdown {
            let _ = SockRef::from(&self.stream).shutdown(mode);
        }
        if outgoing.lingering.take().is_some() {
            outgoing.is_over = true;
            self.disconnect();
        }
    }

    /// Ends the connection once the system has all that sends have left, or at
    /// once if there is nothing or the program does not want that.
    fn release(&self) {
        {
            let mut outgoing = lock(&self.outgoing);
            let drops = SockRef::from(&self.stream)
                .linger()
                .is_ok_and(|time| time == Some(Duration::ZERO));
            if !outgoing.bytes.is_empty() && !outgoing.has_file && !drops {
                if outgoing.is_busy {
                    outgoing.failure = Some(TcpError::Closed);
                }
                outgoing.lingering = Some(Lingering::new());
                return;
            }
        }
        self.abandon();
    }

    /// Ends the connection and drops what sends have left.
    fn abandon(&self) {
        {
            let mut outgoing = lock(&self.outgoing);
            outgoing.bytes = VecDeque::new();
            outgoing.lingering = None;
            outgoing.is_over = true;
        }
        self.changed.notify_waiters();
        self.disconnect();
    }
}

fn is_temporary(error: &io::Error) -> bool {
    matches!(error.kind(), ErrorKind::Interrupted | ErrorKind::WouldBlock)
}

fn is_reset_error(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        ErrorKind::ConnectionReset
            | ErrorKind::ConnectionAborted
            | ErrorKind::NotConnected
            | ErrorKind::BrokenPipe
    )
}

/// How many connections still have something to send that the program has closed.
static LINGERING: Mutex<usize> = Mutex::new(0);
static LINGERED: Notify = Notify::const_new();

struct Lingering;

impl Lingering {
    fn new() -> Self {
        *lock(&LINGERING) += 1;
        Self
    }
}

impl Drop for Lingering {
    fn drop(&mut self) {
        *lock(&LINGERING) -= 1;
        LINGERED.notify_waiters();
    }
}

/// The limit that the environment sets for the wait at the end of the program.
pub fn exit_timeout_from_environment() -> io::Result<Option<Duration>> {
    exit_timeout(std::env::var_os(EXIT_TIMEOUT_NAME).as_deref())
}

/// Waits at the end of the program for the system to take what its sends have
/// left, and tells the user if that takes too long.
pub async fn finish_output(limit: Option<Duration>) {
    let finished = async {
        loop {
            let mut lingered = pin!(LINGERED.notified());
            lingered.as_mut().enable();
            if *lock(&LINGERING) == 0 {
                return;
            }
            lingered.await;
        }
    };
    let Some(limit) = limit else {
        return finished.await;
    };
    if tokio::time::timeout(limit, finished).await.is_err() {
        let _ = writeln!(
            io::stderr(),
            "warning: {} connection(s) did not take all that the program had sent within {} ms \
             ({EXIT_TIMEOUT_NAME})",
            *lock(&LINGERING),
            limit.as_millis()
        );
    }
}
