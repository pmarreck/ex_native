// A long binary that grew while something still used the value before. The bytes are
// in pieces that never change, so the old value stays as it was, and an append does
// not copy all of it. Each piece is more than twice as long as the next one, except
// where a value of its own grew in place. A value therefore has a logarithmic number
// of pieces, and each byte is copied a logarithmic number of times.
//
// `as_bytes` joins the pieces when it is first called and keeps the result. An
// operation that reads only a part must not call it, or appending in a loop that
// looks at the value each time takes quadratic time again.
struct BinaryPieces {
    pieces: Vec<BinaryPiece>,
    // How many bytes of what the ends count were taken off the front.
    skipped: usize,
    flat: crate::ExnOnceCell<Binary>,
}

#[derive(Clone)]
struct BinaryPiece {
    // Never pieces itself, and never empty.
    bytes: Binary,
    // Where the piece ends in the value, plus `skipped`.
    end: usize,
}

// A shorter value is copied. Of the limits from 64 bytes to 16 KiB, this one was the
// fastest or as fast as any other for buffers from 512 bytes to 32 KB.
const SHORTEST_IN_PIECES: usize = 2048;

impl BinaryPieces {
    fn byte_length(&self) -> usize {
        self.pieces
            .last()
            .map_or(0, |piece| piece.end - self.skipped)
    }

    // The piece with the byte at `index`, and the position of the byte in it.
    fn find(&self, index: usize) -> (usize, usize) {
        let index = index + self.skipped;
        let number = self.pieces.partition_point(|piece| piece.end <= index);
        let piece = &self.pieces[number];
        (number, index + piece.bytes.byte_length() - piece.end)
    }

    fn copy(&self, start: usize, len: usize) -> Vec<u8> {
        let mut copied = Vec::with_capacity(len);
        if len > 0 {
            let (first, from) = self.find(start);
            copied.extend(self.pieces[first].bytes.as_bytes()[from..].iter().take(len));
            for piece in &self.pieces[first + 1..] {
                let left = len - copied.len();
                if left == 0 {
                    break;
                }
                let bytes = piece.bytes.as_bytes();
                copied.extend_from_slice(&bytes[..bytes.len().min(left)]);
            }
        }
        copied
    }

    #[inline(never)]
    fn joined(&self) -> &[u8] {
        self.flat
            .get_or_init(|| Binary::from_buffer(self.copy(0, self.byte_length())))
            .as_bytes()
    }

    // All bytes if they are together already, or else those of the first piece.
    fn first_bytes(&self) -> &[u8] {
        self.flat.get().unwrap_or(&self.pieces[0].bytes).as_bytes()
    }

    fn slice(&self, start: usize, len: usize) -> Binary {
        if let Some(flat) = self.flat.get() {
            return flat.byte_slice(start, len);
        }
        let (first, from) = self.find(start);
        let bytes = &self.pieces[first].bytes;
        if from + len <= bytes.byte_length() {
            return bytes.byte_slice(from, len);
        }
        if len < SHORTEST_IN_PIECES {
            return Binary::from_buffer(self.copy(start, len));
        }
        let mut end = 0;
        let mut pieces = Vec::new();
        for (number, piece) in self.pieces.iter().enumerate().skip(first) {
            let from = if number == first { from } else { 0 };
            let part = (piece.bytes.byte_length() - from).min(len - end);
            end += part;
            pieces.push(BinaryPiece {
                bytes: piece.bytes.byte_slice(from, part),
                end,
            });
            if end == len {
                break;
            }
        }
        Self::new(pieces).into_shared_binary()
    }

    fn new(pieces: Vec<BinaryPiece>) -> Self {
        Self {
            pieces,
            skipped: 0,
            flat: crate::ExnOnceCell::new(),
        }
    }

    fn into_shared_binary(self) -> Binary {
        Binary::Slice(crate::ExnShared::new(BinarySlice {
            source: Binary::Literal(&[]),
            start: 0,
            len: self.byte_length(),
            packed: crate::ExnOnceCell::new(),
            pieces: Some(self),
        }))
    }

    // Takes bytes off the front of a value that nothing else uses.
    fn skip_bytes(&mut self, count: usize) {
        self.flat = crate::ExnOnceCell::new();
        let (first, from) = self.find(count);
        self.pieces.drain(..first);
        self.pieces[0].bytes.advance_front(from);
        self.skipped += count;
    }

    fn add_buffer(&mut self, mut more: Vec<u8>) {
        if let Some(flat) = self.flat.take() {
            let end = flat.byte_length();
            self.pieces = vec![BinaryPiece { bytes: flat, end }];
            self.skipped = 0;
        }
        let end = self.pieces.last().map_or(0, |piece| piece.end) + more.len();
        if let Some(last) = self.pieces.last_mut()
            && let Binary::Buffer(buffer) = &mut last.bytes
            && let Some(bytes) = crate::ExnShared::get_mut(buffer)
        {
            bytes.extend_from_slice(&more);
            last.end = end;
            return;
        }
        let mut first = self.pieces.len();
        let mut total = more.len();
        while first > 0 {
            let len = self.pieces[first - 1].bytes.byte_length();
            if len > 2 * total {
                break;
            }
            total += len;
            first -= 1;
        }
        if first < self.pieces.len() {
            let mut merged = Vec::with_capacity(total);
            for piece in self.pieces.drain(first..) {
                merged.extend_from_slice(piece.bytes.as_bytes());
            }
            merged.append(&mut more);
            more = merged;
        }
        self.pieces.push(BinaryPiece {
            bytes: Binary::from_buffer(more),
            end,
        });
    }
}

impl Binary {
    #[inline]
    fn shared_pieces(&self) -> Option<&BinaryPieces> {
        match self {
            Self::Slice(slice) => slice.pieces.as_ref(),
            _ => None,
        }
    }

    // Whether a long value can be a piece as it is. One at a bit offset has no bytes
    // of its own, and a small part of a buffer would keep all of that alive.
    #[inline(never)]
    fn can_be_front(&self) -> bool {
        match self {
            Self::Slice(slice) => slice.pieces.is_some(),
            Self::BufferView { bytes, len, .. } => bytes.len() / 2 <= *len as usize,
            _ => true,
        }
    }

    // This value with `more` at its end. The caller has checked that the value is
    // long enough for pieces.
    #[inline(never)]
    fn with_piece(mut self, more: Vec<u8>) -> Self {
        if more.is_empty() {
            return self;
        }
        if let Self::Slice(slice) = &mut self
            && let Some(slice) = crate::ExnShared::get_mut(slice)
            && let Some(pieces) = &mut slice.pieces
        {
            pieces.add_buffer(more);
            slice.len = pieces.byte_length();
            return self;
        }
        let mut pieces = match self.shared_pieces() {
            Some(old) if old.flat.get().is_none() => BinaryPieces {
                pieces: old.pieces.clone(),
                skipped: old.skipped,
                flat: crate::ExnOnceCell::new(),
            },
            old => {
                let bytes = old
                    .and_then(|old| old.flat.get())
                    .map_or_else(|| self.clone(), Self::clone);
                let end = bytes.byte_length();
                BinaryPieces::new(vec![BinaryPiece { bytes, end }])
            }
        };
        pieces.add_buffer(more);
        if pieces.pieces.len() == 1 {
            return pieces.pieces.remove(0).bytes;
        }
        pieces.into_shared_binary()
    }

    fn advance_front(&mut self, count: usize) {
        if count > 0 {
            *self = self.byte_slice(count, self.byte_length() - count);
        }
    }
}
