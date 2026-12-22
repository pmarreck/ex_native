// How much a read takes from the system at once.
const READ_CHUNK: usize = 9 * 1024;

#[derive(Default)]
struct ReadState {
    buffered: VecDeque<u8>,
    /// The size of the buffer that OTP would read into, or zero without one.
    room: usize,
    /// What went wrong after the bytes that a read took.
    error: Option<io::Error>,
    eof: bool,
}

impl ReadState {
    /// The buffer that OTP makes for a read lasts until the program has all of
    /// its bytes, even if that read times out. Only a longer one makes it grow.
    fn make_room(&mut self, length: usize, buffer: usize) {
        self.room = match (self.room, length) {
            (0, 0) => buffer,
            (room, _) => room.max(length),
        };
    }

    fn take_ready(&mut self, length: usize) -> Option<Vec<u8>> {
        if self.buffered.len() < length || self.buffered.is_empty() {
            return None;
        }
        if length == 0 || length == self.buffered.len() {
            self.room = 0;
            return Some(mem::take(&mut self.buffered).into());
        }
        // Smaller reads can drain a prefix retained by an earlier, longer
        // request without shifting or copying the unread remainder.
        Some(self.buffered.drain(..length).collect())
    }

    fn read(&mut self, stream: &TcpStream, length: usize) -> io::Result<usize> {
        if let Some(error) = self.error.take() {
            return Err(error);
        }
        let mut remaining = if length == 0 { self.room } else { length } - self.buffered.len();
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
            if length > 0 || count < size || remaining == 0 {
                return Ok(total);
            }
        }
    }
}
