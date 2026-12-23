fn one_byte_binary(byte: u8) -> Binary {
    static BYTES: [u8; 256] = {
        let mut bytes = [0; 256];
        let mut index = 0;
        while index < bytes.len() {
            bytes[index] = index as u8;
            index += 1;
        }
        bytes
    };
    let index = usize::from(byte);
    Binary::Literal(&BYTES[index..index + 1])
}

#[inline(always)]
fn append_aligned_small_integer(
    binary: Binary,
    value: i64,
    width: usize,
    little: bool,
) -> Result<Binary, RuntimeError> {
    let binary = match binary {
        Binary::Buffer(mut buffer) => {
            if let Some(bytes) = crate::ExnShared::get_mut(&mut buffer) {
                let count = width / 8;
                if bytes.len() > usize::MAX / 8 - count {
                    return Err(RuntimeError::SystemLimit);
                }
                extend_integer_bytes(bytes, value, count, little)?;
                return Ok(Binary::Buffer(buffer));
            }
            Binary::Buffer(buffer)
        }
        other => other,
    };
    let mut writer = BitWriter::from_binary(binary)?;
    writer.small_integer(value, width, little)?;
    Ok(writer.into_binary())
}

#[inline(always)]
fn extend_integer_bytes(
    bytes: &mut Vec<u8>,
    value: i64,
    count: usize,
    little: bool,
) -> Result<(), RuntimeError> {
    if bytes.capacity() - bytes.len() < count {
        grow_integer_bytes(bytes, count)?;
    }
    if little {
        bytes.extend_from_slice(&(value as u64).to_le_bytes()[..count]);
    } else {
        bytes.extend_from_slice(&(value as u64).to_be_bytes()[8 - count..]);
    }
    Ok(())
}

#[inline(never)]
fn grow_integer_bytes(bytes: &mut Vec<u8>, count: usize) -> Result<(), RuntimeError> {
    bytes
        .try_reserve(count)
        .map_err(|_| RuntimeError::SystemLimit)
}

#[derive(Default)]
struct BitWriter {
    bytes: Vec<u8>,
    bits: usize,
    start: WriterStart,
}

#[derive(Default)]
enum WriterStart {
    #[default]
    Nothing,
    // The allocation that held an exclusively owned buffer, kept so that an
    // append loop does not free and reallocate it on every step.
    Shell(crate::ExnShared<Vec<u8>>),
    // A long value that the bytes will follow, and that does not count in `bits`.
    Front(Binary),
}

impl BitWriter {
    #[inline(always)]
    fn from_binary(binary: Binary) -> Result<Self, RuntimeError> {
        let binary = match binary {
            Binary::Buffer(mut shell) => match crate::ExnShared::get_mut(&mut shell) {
                Some(bytes) => {
                    let bytes = std::mem::take(bytes);
                    let bits = bytes
                        .len()
                        .checked_mul(8)
                        .ok_or(RuntimeError::SystemLimit)?;
                    return Ok(Self {
                        bytes,
                        bits,
                        start: WriterStart::Shell(shell),
                    });
                }
                None => Binary::Buffer(shell),
            },
            binary => binary,
        };
        let view = binary.bit_view();
        if view.bits >= SHORTEST_IN_PIECES * 8 && binary.can_be_front() {
            return Ok(Self {
                start: WriterStart::Front(binary),
                ..Self::default()
            });
        }
        let mut writer = Self::default();
        writer.append(view)?;
        Ok(writer)
    }

    #[inline(always)]
    fn small_integer(
        &mut self,
        value: i64,
        width: usize,
        little: bool,
    ) -> Result<(), RuntimeError> {
        // Whole bytes at a byte boundary are the common case for packets.
        if self.bits.is_multiple_of(8) && width.is_multiple_of(8) && width <= 64 {
            extend_integer_bytes(&mut self.bytes, value, width / 8, little)?;
            self.bits += width;
            return Ok(());
        }
        self.write_integer(width, little, |bit, count| {
            let shifted = if bit < 64 { value >> bit } else { value >> 63 };
            (shifted as u8) & ((1u16 << count) - 1) as u8
        })
    }

    fn write_integer(
        &mut self,
        width: usize,
        little: bool,
        mut read: impl FnMut(usize, usize) -> u8,
    ) -> Result<(), RuntimeError> {
        let start = self.reserve_bits(width)?;
        for consumed in (0..width).step_by(8) {
            let count = (width - consumed).min(8);
            let bit = if little {
                consumed
            } else {
                width - consumed - count
            };
            self.put_chunk(start + consumed, count, read(bit, count));
        }
        Ok(())
    }

    fn append(&mut self, view: BitView<'_>) -> Result<(), RuntimeError> {
        let view = view.whole();
        let start = self.reserve_bits(view.bits)?;
        let mut offset = 0;
        if start.is_multiple_of(8) && view.start.is_multiple_of(8) {
            let bytes = view.bits / 8;
            let source = view.start / 8;
            let destination = start / 8;
            self.bytes[destination..destination + bytes]
                .copy_from_slice(&view.bytes[source..source + bytes]);
            offset = bytes * 8;
        }
        for position in (offset..view.bits).step_by(8) {
            let width = (view.bits - position).min(8);
            self.put_chunk(start + position, width, view.chunk(position, width) as u8);
        }
        Ok(())
    }

    fn reserve_bits(&mut self, width: usize) -> Result<usize, RuntimeError> {
        let start = self.bits;
        let end = start.checked_add(width).ok_or(RuntimeError::SystemLimit)?;
        let bytes = end.div_ceil(8);
        self.bytes
            .try_reserve(bytes - self.bytes.len())
            .map_err(|_| RuntimeError::SystemLimit)?;
        self.bytes.resize(bytes, 0);
        self.bits = end;
        Ok(start)
    }

    fn put_chunk(&mut self, position: usize, width: usize, value: u8) {
        let index = position / 8;
        let first = 8 - position % 8;
        if width <= first {
            self.bytes[index] |= value << (first - width);
        } else {
            let spill = width - first;
            self.bytes[index] |= value >> spill;
            self.bytes[index + 1] |= value << (8 - spill);
        }
    }

    #[inline(always)]
    fn into_binary(self) -> Binary {
        debug_assert!(self.bits.is_multiple_of(8));
        match self.start {
            WriterStart::Shell(mut shell) if !self.bytes.is_empty() => {
                if let Some(slot) = crate::ExnShared::get_mut(&mut shell) {
                    *slot = self.bytes;
                    return Binary::Buffer(shell);
                }
                Binary::from_buffer(self.bytes)
            }
            WriterStart::Front(front) => front.with_piece(self.bytes),
            _ => Binary::from_buffer(self.bytes),
        }
    }

    fn into_bitstring(self) -> Bitstring {
        debug_assert!(!self.bits.is_multiple_of(8));
        let front = match self.start {
            WriterStart::Front(front) => front,
            _ => Binary::Literal(&[]),
        };
        Bitstring {
            backing: Binary::Owned([front.as_bytes(), &self.bytes].concat().into()),
            start: 0,
            bits: front.bit_length() + self.bits,
        }
    }
}
