// How much a read takes from the system at once.
const READ_CHUNK: usize = 9 * 1024;

#[derive(Default)]
struct ReadState {
    buffered: VecDeque<u8>,
    /// The size of the buffer that OTP would read into, or zero without one.
    room: usize,
    /// How many bytes to return, or zero for all that there are.
    wanted: usize,
    /// What went wrong after the bytes that a read took.
    error: Option<io::Error>,
    eof: bool,
}

/// What a read finds.
enum Found {
    Bytes(Vec<u8>),
    /// Some bytes, but not as many as are wanted.
    More,
    /// The end of what the peer sends.
    End,
}

impl ReadState {
    /// The buffer that OTP makes for a read lasts until the program has all of
    /// its bytes, even if that read times out. Only a longer one makes it grow.
    /// A read without a length takes the one that a read without the time to
    /// wait left behind.
    fn want(&mut self, length: usize, buffer: usize) {
        self.room = match (self.room, length) {
            (0, 0) => buffer,
            (room, _) => room.max(length),
        };
        if length > 0 {
            self.wanted = length;
        }
    }

    /// What there is to return without asking the system.
    fn take_ready(&mut self) -> Option<Found> {
        if self.eof {
            return Some(Found::End);
        }
        if self.buffered.len() < self.wanted || self.buffered.is_empty() {
            return None;
        }
        let length = mem::take(&mut self.wanted);
        Some(Found::Bytes(
            if length == 0 || length == self.buffered.len() {
                self.room = 0;
                mem::take(&mut self.buffered).into()
            } else {
                // Smaller reads can drain a prefix retained by an earlier, longer
                // request without shifting or copying the unread remainder.
                self.buffered.drain(..length).collect()
            },
        ))
    }

    /// Reads from the system once if there is nothing to return.
    fn next(&mut self, stream: &TcpStream) -> io::Result<Found> {
        if let Some(found) = self.take_ready() {
            return Ok(found);
        }
        Ok(match self.read(stream)? {
            0 => Found::End,
            _ => self.take_ready().unwrap_or(Found::More),
        })
    }

    fn read(&mut self, stream: &TcpStream) -> io::Result<usize> {
        if let Some(error) = self.error.take() {
            return Err(error);
        }
        let wants_all = self.wanted == 0;
        let size = if wants_all { self.room } else { self.wanted };
        let mut remaining = size - self.buffered.len();
        let mut chunk = [0; READ_CHUNK];
        let mut total = 0;
        // The socket remains nonblocking. Taking the direct read path makes a
        // zero timeout see bytes the kernel received before the reactor polls.
        let socket = SockRef::from(stream);
        // A read without a length takes all that the buffer holds. Chunks keep its
        // work in proportion to the bytes that are there, where a program may
        // have chosen a much larger buffer. One with a length comes back for each
        // chunk, so that other processes get their turn.
        loop {
            let size = remaining.min(READ_CHUNK);
            let count = match (&*socket).read(&mut chunk[..size]) {
                Ok(count) => count,
                Err(error) if total == 0 => return Err(error),
                Err(error) => {
                    if !matches!(error.kind(), ErrorKind::Interrupted | ErrorKind::WouldBlock) {
                        self.error = Some(error);
                    }
                    return Ok(total);
                }
            };
            self.buffered
                .try_reserve(count)
                .map_err(|error| io::Error::new(ErrorKind::OutOfMemory, error))?;
            self.buffered.extend(&chunk[..count]);
            total += count;
            remaining -= count;
            if !wants_all || count < size || remaining == 0 {
                return Ok(total);
            }
        }
    }
}
