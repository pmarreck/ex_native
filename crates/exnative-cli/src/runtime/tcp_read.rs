use std::mem::MaybeUninit;

use super::decode_packet_runtime::{Found as Measured, PacketRules};

// How much a read takes from the system at once.
const READ_CHUNK: usize = 9 * 1024;

#[derive(Default)]
struct ReadState {
    buffered: VecDeque<u8>,
    /// The size of the buffer that OTP would read into, or zero without one.
    room: usize,
    /// How many bytes to return, or zero as long as the packet type decides.
    wanted: usize,
    /// How many of the bytes have been searched for the end of a line, and which
    /// one that was. A line that arrives in many parts is searched only once.
    searched: (usize, u8),
    /// What went wrong after the bytes that a read took.
    error: Option<io::Error>,
    eof: bool,
}

struct Packet {
    data: Vec<u8>,
    /// How many bytes it took, with the length before it.
    length: usize,
}

/// What a read finds.
enum Found {
    Packet(Packet),
    /// Too few bytes, and there may be more.
    More,
    /// All that there are for now, and too few for a length that was known.
    Short,
    /// A packet that is longer than the program takes.
    TooLong,
    /// The end of what the peer sends.
    End,
}

/// Why there is nothing more to read.
enum ReadEnd {
    Closed,
    TooLong,
    Failed(io::Error),
}

/// When to refuse a packet that is too long and has arrived already.
#[derive(Clone, Copy, PartialEq)]
enum Refusal {
    AtOnce,
    /// As soon as there is something else to read, even if it is the end.
    WithMore,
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

    /// What there is to return without asking the system. As in OTP, a length
    /// that is known counts even if the packet type has changed since.
    fn take_ready(&mut self, rules: &PacketRules) -> Option<Found> {
        if self.eof {
            return Some(Found::End);
        }
        if self.buffered.len() < self.wanted || self.buffered.is_empty() {
            return None;
        }
        let length = match mem::take(&mut self.wanted) {
            0 if rules.framing == Framing::Raw => self.buffered.len(),
            0 => match self.measure(rules) {
                Measured::Packet(length) => length,
                Measured::More(Some(length)) => {
                    self.wanted = length.unsigned_abs() as usize;
                    self.room = self.room.max(self.wanted);
                    return None;
                }
                Measured::More(None) if self.makes_room(rules) => return None,
                Measured::More(None) | Measured::Invalid => return Some(Found::TooLong),
            },
            wanted => wanted,
        };
        self.searched = (0, 0);
        // The program does not get the length that comes before a packet. OTP
        // crashes if a length that was known is less than that, as it may be after
        // a change of the packet type.
        let header = rules.framing.header_length().min(length);
        let data = if length == self.buffered.len() {
            self.room = 0;
            let mut packet = mem::take(&mut self.buffered);
            if header > 0 {
                packet.drain(..header);
            }
            packet.into()
        } else {
            // Smaller reads can drain a prefix retained by an earlier, longer
            // request without shifting or copying the unread remainder.
            self.buffered.drain(..header);
            self.buffered.drain(..length - header).collect()
        };
        Some(Found::Packet(Packet { data, length }))
    }

    /// Finds a packet in the bytes. OTP cuts a line that fills its buffer.
    fn measure(&mut self, rules: &PacketRules) -> Measured {
        let line_length = u32::try_from(self.room).unwrap_or(u32::MAX);
        let rules = PacketRules {
            line_length,
            ..*rules
        };
        let searched = match self.searched {
            (searched, end) if end == rules.delimiter => searched,
            _ => 0,
        };
        let found = rules.measure_after(self.buffered.make_contiguous(), searched);
        if rules.framing == Framing::Line && matches!(found, Measured::More(_)) {
            self.searched = (self.buffered.len(), rules.delimiter);
        }
        found
    }

    /// Whether the buffer has room for the rest of a packet of unknown length.
    /// OTP makes a full one as large as a packet may be, in 31 bits, and refuses
    /// the packet if it is that large already.
    fn makes_room(&mut self, rules: &PacketRules) -> bool {
        if self.buffered.len() < self.room {
            return true;
        }
        match i32::try_from(rules.packet_size) {
            Ok(size) if size.unsigned_abs() as usize > self.room => {
                self.room = size.unsigned_abs() as usize;
                true
            }
            _ => false,
        }
    }

    /// Reads from the system once if there is nothing to return.
    fn next(
        &mut self,
        stream: &TcpStream,
        rules: &PacketRules,
        refusal: Refusal,
    ) -> io::Result<Found> {
        match self.take_ready(rules) {
            Some(Found::TooLong) if refusal == Refusal::WithMore && self.error.is_none() => {
                let peeked = SockRef::from(stream).peek(&mut [MaybeUninit::uninit()]);
                return match peeked {
                    Err(error)
                        if matches!(
                            error.kind(),
                            ErrorKind::Interrupted | ErrorKind::WouldBlock
                        ) =>
                    {
                        Err(error)
                    }
                    _ => Ok(Found::TooLong),
                };
            }
            Some(found) => return Ok(found),
            None => {}
        }
        let has_length = self.wanted > 0;
        let (count, is_drained) = self.read(stream)?;
        if count == 0 {
            return Ok(Found::End);
        }
        Ok(match self.take_ready(rules) {
            Some(found) => found,
            None if has_length && is_drained => Found::Short,
            None => Found::More,
        })
    }

    /// Returns how many bytes it found, and whether that was all that there were.
    fn read(&mut self, stream: &TcpStream) -> io::Result<(usize, bool)> {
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
                    return Ok((total, true));
                }
            };
            self.buffered
                .try_reserve(count)
                .map_err(|error| io::Error::new(ErrorKind::OutOfMemory, error))?;
            self.buffered.extend(&chunk[..count]);
            total += count;
            remaining -= count;
            if !wants_all || count < size || remaining == 0 {
                return Ok((total, count < size));
            }
        }
    }
}
