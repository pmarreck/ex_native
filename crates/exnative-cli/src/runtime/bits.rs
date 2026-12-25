#[derive(Clone)]
struct Bitstring {
    backing: Binary,
    start: usize,
    bits: usize,
}

#[derive(Clone, Copy)]
struct BitView<'a> {
    backing: &'a Binary,
    bytes: &'a [u8],
    start: usize,
    bits: usize,
}

impl Binary {
    // Reuse the loop's private descriptor. Other references retain their old
    // immutable slice, and the byte storage itself is never modified.
    #[inline(always)]
    fn advance_match(&mut self, offset: usize) {
        debug_assert!(offset <= self.bit_length() && offset.is_multiple_of(8));
        match self {
            Self::BufferView { start, len, .. } => {
                let bytes = (offset / 8) as u32;
                // A view's start and length can each fit u32 while their sum
                // exceeds it. Fall back to the usize slice descriptor there.
                if let Some(next) = start.checked_add(bytes) {
                    *start = next;
                    *len -= bytes;
                    return;
                }
            }
            // A bit-offset view that nobody else holds just moves forward.
            Self::Slice(slice) => {
                if let Some(slice) = crate::ExnShared::get_mut(slice)
                    && slice.packed.get().is_none()
                    && slice.pieces.is_none()
                {
                    slice.start += offset;
                    slice.len -= offset / 8;
                    return;
                }
            }
            _ => {}
        }
        self.advance_match_slow(offset);
    }

    #[inline(never)]
    fn advance_match_slow(&mut self, offset: usize) {
        let bits = self.bit_length();
        if let Self::Slice(slice) = self
            && let Some(slice) = crate::ExnShared::get_mut(slice)
            && offset < bits
        {
            slice.len -= offset / 8;
            if let Some(pieces) = &mut slice.pieces {
                pieces.skip_bytes(offset / 8);
                return;
            }
            slice.start += offset;
            slice.packed = crate::ExnOnceCell::new();
            return;
        }
        *self = self.bit_view().binary_slice(offset, bits - offset);
    }

    #[inline(always)]
    fn bit_length(&self) -> usize {
        self.byte_length() * 8
    }

    #[inline(always)]
    fn bit_view(&self) -> BitView<'_> {
        match self {
            Self::Slice(slice) if slice.pieces.is_none() => BitView {
                backing: &slice.source,
                bytes: slice.source.as_bytes(),
                start: slice.start,
                bits: slice.len * 8,
            },
            // Only the first piece. Reads of what comes after it use `gathered` or
            // `whole`.
            Self::Slice(slice) => BitView {
                backing: self,
                bytes: slice.pieces.as_ref().map_or(&[], BinaryPieces::first_bytes),
                start: 0,
                bits: slice.len * 8,
            },
            _ => {
                let bytes = self.as_bytes();
                BitView {
                    backing: self,
                    bytes,
                    start: 0,
                    bits: bytes.len() * 8,
                }
            }
        }
    }

    fn bit_slice(&self, start: usize, width: usize) -> Self {
        debug_assert!(width.is_multiple_of(8));
        debug_assert!(start + width <= self.bit_length());
        if width == 0 {
            return Self::Literal(&[]);
        }
        let len = width / 8;
        if let Self::Literal(bytes) = self
            && start.is_multiple_of(8)
        {
            return Self::Literal(&bytes[start / 8..start / 8 + len]);
        }
        if start.is_multiple_of(8)
            && let Some(pieces) = self.shared_pieces()
        {
            return pieces.slice(start / 8, len);
        }
        if start.is_multiple_of(8)
            && let Some(view) = self.buffer_slice(start / 8, len)
        {
            return view;
        }
        Self::Slice(crate::ExnShared::new(BinarySlice {
            source: self.clone(),
            start,
            len,
            packed: crate::ExnOnceCell::new(),
            pieces: None,
        }))
    }
}

impl Bitstring {
    fn bit_length(&self) -> usize {
        self.bits
    }

    fn literal(bytes: &'static [u8], bits: usize) -> Self {
        Self {
            backing: Binary::Literal(bytes),
            start: 0,
            bits,
        }
    }

    #[inline(always)]
    fn bit_view(&self) -> BitView<'_> {
        BitView {
            backing: &self.backing,
            bytes: self.backing.as_bytes(),
            start: self.start,
            bits: self.bits,
        }
    }
}

impl PartialEq for Bitstring {
    fn eq(&self, other: &Self) -> bool {
        if self.bits != other.bits {
            return false;
        }
        let left = self.bit_view();
        let right = other.bit_view();
        let mut offset = 0;
        if self.start.is_multiple_of(8) && other.start.is_multiple_of(8) {
            let whole_bytes = self.bits / 8;
            let left_start = self.start / 8;
            let right_start = other.start / 8;
            if left.bytes[left_start..left_start + whole_bytes]
                != right.bytes[right_start..right_start + whole_bytes]
            {
                return false;
            }
            offset = whole_bytes * 8;
        }
        (offset..self.bits).step_by(8).all(|position| {
            let width = (self.bits - position).min(8);
            left.chunk(position, width) == right.chunk(position, width)
        })
    }
}

impl Eq for Bitstring {}

impl std::hash::Hash for Bitstring {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&self.bits, state);
        let view = self.bit_view();
        for offset in (0..self.bits).step_by(8) {
            let width = (self.bits - offset).min(8);
            std::hash::Hash::hash(&(view.chunk(offset, width) as u8), state);
        }
    }
}

fn checked_bit_end(bits: usize, offset: usize, width: usize) -> Option<usize> {
    offset.checked_add(width).filter(|end| *end <= bits)
}

fn bit_remainder_end(bits: usize, offset: usize, unit: usize) -> Option<usize> {
    let remaining = bits.checked_sub(offset)?;
    remaining.is_multiple_of(unit).then_some(bits)
}

impl BitView<'_> {
    fn bit_length(&self) -> usize {
        self.bits
    }

    fn bit_view(&self) -> Self {
        *self
    }

    // Whether `bytes` has all bits of a field. It does not if the value is in pieces
    // and the field goes beyond the first one.
    #[inline(always)]
    fn holds(&self, offset: usize, width: usize) -> bool {
        self.start + offset + width <= self.bytes.len() * 8
    }

    #[inline]
    fn whole(self) -> Self {
        if self.holds(0, self.bits) {
            return self;
        }
        Self {
            bytes: self.backing.as_bytes(),
            ..self
        }
    }

    #[cold]
    #[inline(never)]
    fn gathered_integer(self, offset: usize, width: usize, little: bool, signed: bool) -> i64 {
        self.gathered(offset, width, |view| {
            view.integer(0, width, little, signed) as u64
        }) as i64
    }

    // Reads a field of at most 64 bits from the pieces that have it.
    #[cold]
    #[inline(never)]
    fn gathered(self, offset: usize, width: usize, read: impl FnOnce(BitView<'_>) -> u64) -> u64 {
        let position = self.start + offset;
        let mut bytes = [0; 9];
        let len = (position % 8 + width).div_ceil(8);
        let pieces = self
            .backing
            .shared_pieces()
            .expect("other values have all their bytes in the view");
        bytes[..len].copy_from_slice(&pieces.copy(position / 8, len));
        read(BitView {
            backing: self.backing,
            bytes: &bytes[..len],
            start: position % 8,
            bits: width,
        })
    }

    // These functions leave the reading to one that needs all bits in `bytes`. If they
    // called themselves after `whole` or `gathered`, rustc would not inline them.
    fn count_ones(&self) -> usize {
        self.whole().count_held_ones()
    }

    fn count_held_ones(&self) -> usize {
        let head = ((8 - self.start % 8) % 8).min(self.bits);
        let mut count = if head == 0 {
            0
        } else {
            self.held_chunk(0, head).count_ones() as usize
        };
        let body = (self.bits - head) / 8;
        let start = (self.start + head) / 8;
        let (words, remaining) = self.bytes[start..start + body].as_chunks::<8>();
        count += words
            .iter()
            .map(|word| u64::from_ne_bytes(*word).count_ones() as usize)
            .sum::<usize>();
        count += remaining
            .iter()
            .map(|byte| byte.count_ones() as usize)
            .sum::<usize>();
        let tail = self.bits - head - body * 8;
        if tail != 0 {
            count += self.held_chunk(head + body * 8, tail).count_ones() as usize;
        }
        count
    }

    fn compare(&self, other: BitView<'_>) -> std::cmp::Ordering {
        self.whole().compare_held(other.whole())
    }

    fn compare_held(&self, other: BitView<'_>) -> std::cmp::Ordering {
        let common = self.bits.min(other.bits);
        let mut offset = 0;
        if self.start.is_multiple_of(8) && other.start.is_multiple_of(8) {
            let bytes = common / 8;
            let left = self.start / 8;
            let right = other.start / 8;
            let order = self.bytes[left..left + bytes].cmp(&other.bytes[right..right + bytes]);
            if !order.is_eq() {
                return order;
            }
            offset = bytes * 8;
        }
        for position in (offset..common).step_by(8) {
            let width = (common - position).min(8);
            let order = self
                .held_chunk(position, width)
                .cmp(&other.held_chunk(position, width));
            if !order.is_eq() {
                return order;
            }
        }
        self.bits.cmp(&other.bits)
    }

    fn frame(&self, offset: usize, width: usize) -> Self {
        debug_assert!(offset + width <= self.bits);
        Self {
            start: self.start + offset,
            bits: width,
            ..*self
        }
    }

    fn inspect_segments(&self) -> String {
        self.inspect_segments_with_limit(50)
    }

    fn inspect_segments_with_limit(&self, limit: usize) -> String {
        let mut segments = Vec::new();
        for offset in (0..self.bits).step_by(8).take(limit) {
            let width = (self.bits - offset).min(8);
            let value = self.chunk(offset, width);
            segments.push(if width == 8 {
                value.to_string()
            } else {
                format!("{value}::size({width})")
            });
        }
        if self.bits.div_ceil(8) > limit {
            segments.push("...".into());
        }
        format!("<<{}>>", segments.join(", "))
    }

    fn binary_slice(&self, offset: usize, width: usize) -> Binary {
        debug_assert!(offset + width <= self.bits);
        self.backing.bit_slice(self.start + offset, width)
    }

    fn bitstring_slice(&self, offset: usize, width: usize) -> Bitstring {
        debug_assert!(offset + width <= self.bits);
        debug_assert!(!width.is_multiple_of(8));
        Bitstring {
            backing: self.backing.clone(),
            start: self.start + offset,
            bits: width,
        }
    }

    fn checked_end(&self, offset: usize, width: usize) -> Option<usize> {
        checked_bit_end(self.bits, offset, width)
    }

    fn remainder_end(&self, offset: usize, unit: usize) -> Option<usize> {
        bit_remainder_end(self.bits, offset, unit)
    }

    #[inline(always)]
    fn matches(&self, offset: usize, literal: &[u8]) -> bool {
        debug_assert!(offset + literal.len() * 8 <= self.bits);
        let position = self.start + offset;
        if position.is_multiple_of(8) && self.holds(offset, literal.len() * 8) {
            let start = position / 8;
            return self.bytes[start..start + literal.len()] == *literal;
        }
        literal
            .iter()
            .enumerate()
            .all(|(index, byte)| self.chunk(offset + index * 8, 8) == u64::from(*byte))
    }

    #[inline(always)]
    fn integer(&self, offset: usize, width: usize, little: bool, signed: bool) -> i64 {
        // The pattern length check precedes all extraction.
        debug_assert!(width <= 64 && offset + width <= self.bits);
        let position = self.start + offset;
        let start = position / 8;
        let value = match (position % 8, width) {
            (0, 16) => {
                let Some(bytes) = self.bytes.get(start..start + 2) else {
                    return self.gathered_integer(offset, width, little, signed);
                };
                let bytes = bytes.try_into().expect("the length was asked for");
                u64::from(if little {
                    u16::from_le_bytes(bytes)
                } else {
                    u16::from_be_bytes(bytes)
                })
            }
            (0, 32) => {
                let Some(bytes) = self.bytes.get(start..start + 4) else {
                    return self.gathered_integer(offset, width, little, signed);
                };
                let bytes = bytes.try_into().expect("the length was asked for");
                u64::from(if little {
                    u32::from_le_bytes(bytes)
                } else {
                    u32::from_be_bytes(bytes)
                })
            }
            (0, 64) => {
                let Some(bytes) = self.bytes.get(start..start + 8) else {
                    return self.gathered_integer(offset, width, little, signed);
                };
                let bytes = bytes.try_into().expect("the length was asked for");
                if little {
                    u64::from_le_bytes(bytes)
                } else {
                    u64::from_be_bytes(bytes)
                }
            }
            (0, 8) => match self.bytes.get(start) {
                Some(byte) => u64::from(*byte),
                None => return self.gathered_integer(offset, width, little, signed),
            },
            // Any other field of at most 56 bits lies within eight bytes when
            // the backing slice has that much room after its first byte.
            (bit, 1..=56)
                if (!little || width.is_multiple_of(8)) && start + 8 <= self.bytes.len() =>
            {
                let word = u64::from_be_bytes(
                    self.bytes[start..start + 8]
                        .try_into()
                        .expect("checked eight-byte window"),
                );
                Self::word_field(word, bit, width, little)
            }
            (_, 1..=56) if (!little || width.is_multiple_of(8)) && self.bytes.len() >= 8 => {
                if !self.holds(offset, width) {
                    return self.gathered_integer(offset, width, little, signed);
                }
                // The field ends inside the backing bytes. A window that
                // ends there can overlap the earlier bytes instead of
                // loading the short final field one chunk at a time.
                let start = self.bytes.len() - 8;
                let word = u64::from_be_bytes(
                    *self.bytes.last_chunk::<8>().expect("checked final window"),
                );
                Self::word_field(word, position - start * 8, width, little)
            }
            _ => self.integer_chunks(offset, width, little),
        };
        if signed && width != 0 {
            let shift = 64 - width;
            ((value << shift) as i64) >> shift
        } else {
            value as i64
        }
    }

    #[inline(always)]
    fn word_field(word: u64, bit: usize, width: usize, little: bool) -> u64 {
        let raw = (word << bit) >> (64 - width);
        if little {
            raw.swap_bytes() >> (64 - width)
        } else {
            raw
        }
    }

    // The `width` bits at `offset` as an unsigned big-endian number, for
    // widths up to 56 bits.
    #[inline(always)]
    fn window(&self, offset: usize, width: usize) -> u64 {
        self.integer(offset, width, false, false) as u64
    }

    fn integer_chunks(&self, offset: usize, width: usize, little: bool) -> u64 {
        let mut value = 0u64;
        for consumed in (0..width).step_by(8) {
            let size = (width - consumed).min(8);
            let chunk = self.chunk(offset + consumed, size);
            value = if little {
                value | (chunk << consumed)
            } else {
                (value << size) | chunk
            };
        }
        value
    }

    fn chunk(&self, position: usize, width: usize) -> u64 {
        if !self.holds(position, width) {
            return self.gathered(position, width, |view| view.held_chunk(0, width));
        }
        self.held_chunk(position, width)
    }

    fn held_chunk(&self, position: usize, width: usize) -> u64 {
        let position = self.start + position;
        let index = position / 8;
        let offset = position % 8;
        let mut word = u16::from(self.bytes[index]) << 8;
        if offset + width > 8 {
            word |= u16::from(self.bytes[index + 1]);
        }
        let shift = 16 - offset - width;
        u64::from((word >> shift) & ((1u16 << width) - 1))
    }
}
