use super::{filesystem_error, filesystem_path};

/// How much of a file goes out before other processes get their turn.
const FILE_CHUNK: u64 = 1024 * 1024;

/// The part of a file to send.
#[derive(Clone, Copy)]
pub struct FilePart {
    offset: u64,
    length: u64,
}

impl FilePart {
    // As in OTP, all of a file is as much as its length can tell.
    pub const ALL: Self = Self {
        offset: 0,
        length: i64::MAX.unsigned_abs(),
    };

    /// The part that a program asks for, unless a number is negative or has more
    /// than 64 bits. A length of zero stands for the rest of the file.
    pub fn new(offset: Option<i64>, length: Option<i64>) -> Option<Self> {
        let length = match u64::try_from(length?).ok()? {
            0 => Self::ALL.length,
            length => length,
        };
        let offset = u64::try_from(offset?).ok()?;
        Some(Self { offset, length })
    }
}

/// Opens a file that a program sends by its name.
pub fn open_file(path: &[u8]) -> Result<File, &'static str> {
    let path = filesystem_path(path)?;
    let path: &std::ffi::OsStr = path.as_ref();
    let is_directory = |path| std::fs::metadata(path).is_ok_and(|found| found.is_dir());
    match File::open(path) {
        Ok(file) if file.metadata().is_ok_and(|found| found.is_dir()) => Err("eisdir"),
        Ok(file) => Ok(file),
        Err(_) if cfg!(windows) && is_directory(path) => Err("eisdir"),
        Err(error) => Err(filesystem_error(error)),
    }
}

/// The turn of a file among what the sends of a connection have left.
struct FileTurn<'a> {
    socket: &'a TcpSocket,
    connection: &'a Arc<Connection>,
    /// How many bytes were there before the file.
    earlier: usize,
}

impl<'a> FileTurn<'a> {
    /// Fails if a file of an earlier owner still goes out.
    fn take(socket: &'a TcpSocket, connection: &'a Arc<Connection>) -> Result<Self, TcpError> {
        let mut outgoing = lock(&connection.outgoing);
        if mem::replace(&mut outgoing.has_file, true) {
            return Err(TcpError::Invalid);
        }
        let earlier = outgoing.bytes.len();
        Ok(Self {
            socket,
            connection,
            earlier,
        })
    }

    async fn write_earlier(&mut self) -> io::Result<()> {
        while self.earlier > 0 {
            self.connection.writable().await?;
            let mut outgoing = lock(&self.connection.outgoing);
            if outgoing.is_over {
                return Err(ErrorKind::BrokenPipe.into());
            }
            let bytes = outgoing.bytes.as_slices().0;
            let bytes = &bytes[..bytes.len().min(self.earlier)];
            match self.connection.stream.try_write(bytes) {
                Ok(count) => {
                    outgoing.take_written(count, &self.socket.0.traffic);
                    self.earlier -= count;
                }
                Err(error) if is_temporary(&error) => {}
                Err(error) => {
                    if is_reset_error(&error) {
                        outgoing.write_reset = true;
                    }
                    return Err(error);
                }
            }
        }
        Ok(())
    }
}

impl Drop for FileTurn<'_> {
    /// What others have sent meanwhile goes on.
    fn drop(&mut self) {
        {
            let mut outgoing = lock(&self.connection.outgoing);
            outgoing.has_file = false;
            if outgoing.is_over {
                return;
            }
            outgoing.free_if_low();
            if outgoing.bytes.is_empty() {
                self.connection.finish_output(&mut outgoing);
            } else {
                self.socket.start_flushing(self.connection, &mut outgoing);
            }
        }
        self.connection.changed.notify_waiters();
    }
}

/// Moves up to `size` bytes from an offset of the file to the socket, and returns
/// how many it took, or zero at the end of the file. The position of the file
/// stays. The program's memory sees none of it.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn move_part(socket: &SockRef<'_>, file: &File, offset: u64, size: usize) -> io::Result<usize> {
    let offset = usize::try_from(offset).map_err(|_| ErrorKind::InvalidInput)?;
    socket.sendfile(file, offset, std::num::NonZeroUsize::new(size))
}

/// Other systems have such a call too, but the socket2 crate does not tell how
/// much of a part it has moved if that was not all.
#[cfg(not(any(target_os = "linux", target_os = "android")))]
fn move_part(socket: &SockRef<'_>, file: &File, offset: u64, size: usize) -> io::Result<usize> {
    copy_part(&mut &**socket, file, offset, size)
}

impl TcpSocket {
    /// Sends a part of a file, or as much of it as there is, and returns how
    /// much that was. As in OTP, that is no packet, whatever the packet type is.
    /// It does not count as a send, and it has no timeout.
    pub async fn send_file(&self, file: &File, part: FilePart) -> Result<u64, TcpError> {
        // The end that the next send still has to report stays for it.
        let connection = self.connection(Operation::Shutdown)?;
        let mut turn = FileTurn::take(self, &connection)?;
        let sending = self.while_open(Operation::Write, async {
            consume_budget().await;
            if let Err(error) = turn.write_earlier().await {
                return Err(self.end_file(&connection, error));
            }
            let mut sent = 0;
            // The first attempt goes around the reactor, as that of a send does.
            let mut is_first = true;
            while sent < part.length {
                let size = (part.length - sent).min(FILE_CHUNK) as usize;
                let offset = part.offset + sent;
                let socket = SockRef::from(&connection.stream);
                let send = || {
                    let mut outgoing = lock(&connection.outgoing);
                    let result = move_part(&socket, file, offset, size);
                    if let Err(ref error) = result
                        && is_reset_error(error)
                    {
                        outgoing.write_reset = true;
                    }
                    result
                };
                let moved = if mem::take(&mut is_first) {
                    send()
                } else {
                    connection.stream.async_io(Interest::WRITABLE, send).await
                };
                match moved {
                    Ok(0) => break,
                    Ok(count) => sent += count as u64,
                    Err(error)
                        if matches!(
                            error.kind(),
                            ErrorKind::Interrupted | ErrorKind::WouldBlock
                        ) => {}
                    Err(error) => return Err(self.end_file(&connection, error)),
                }
            }
            Ok(sent)
        });
        // Something else has ended the connection meanwhile.
        sending.await.map_err(|error| match error {
            TcpError::NotConnected | TcpError::ConnectionReset => TcpError::Closed,
            error => error,
        })
    }

    /// Ends a connection that did not take a part of a file, and returns why.
    /// As in OTP, a file that cannot be read ends it too.
    fn end_file(&self, connection: &Connection, error: io::Error) -> TcpError {
        let error = self.shown(error);
        let end = match error {
            TcpError::ConnectionReset => TcpError::ConnectionReset,
            _ => TcpError::Closed,
        };
        self.end_writes(connection, end, Told::ReaderAndSender);
        error
    }
}
