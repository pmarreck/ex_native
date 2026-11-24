#[derive(Clone, Copy, PartialEq, Eq)]
struct Bitstring {
    bytes: &'static [u8],
    bits: usize,
}

struct BitView<'a> {
    bytes: &'a [u8],
    start: usize,
    bits: usize,
}

impl Binary {
    fn bit_view(&self) -> BitView<'_> {
        match self {
            Self::Slice(slice) => BitView {
                bytes: slice.source.as_bytes(),
                start: slice.start,
                bits: slice.len * 8,
            },
            _ => {
                let bytes = self.as_bytes();
                BitView { bytes, start: 0, bits: bytes.len() * 8 }
            }
        }
    }

    fn slice_bits(&self, offset: usize, width: usize) -> Self {
        match self {
            Self::Slice(slice) => Self::bit_slice(slice.source.clone(), slice.start + offset, width),
            _ => Self::bit_slice(self.clone(), offset, width),
        }
    }

    fn bit_slice(source: Self, start: usize, width: usize) -> Self {
        debug_assert!(width.is_multiple_of(8));
        debug_assert!(start + width <= source.as_bytes().len() * 8);
        if width == 0 {
            return Self::Literal(&[]);
        }
        let len = width / 8;
        if let Self::Literal(bytes) = source
            && start.is_multiple_of(8)
        {
            return Self::Literal(&bytes[start / 8..start / 8 + len]);
        }
        Self::Slice(std::rc::Rc::new(BinarySlice {
            source,
            start,
            len,
            packed: std::cell::OnceCell::new(),
        }))
    }
}

impl Bitstring {
    fn bit_view(&self) -> BitView<'_> {
        BitView { bytes: self.bytes, start: 0, bits: self.bits }
    }

    fn slice_bits(&self, offset: usize, width: usize) -> Binary {
        Binary::bit_slice(Binary::Literal(self.bytes), offset, width)
    }
}

impl BitView<'_> {
    fn checked_end(&self, offset: usize, width: usize) -> Option<usize> {
        offset.checked_add(width).filter(|end| *end <= self.bits)
    }

    fn remainder_end(&self, offset: usize, unit: usize) -> Option<usize> {
        let remaining = self.bits.checked_sub(offset)?;
        remaining.is_multiple_of(unit).then_some(self.bits)
    }

    fn matches(&self, offset: usize, literal: &[u8]) -> bool {
        debug_assert!(offset + literal.len() * 8 <= self.bits);
        let position = self.start + offset;
        if position.is_multiple_of(8) {
            let start = position / 8;
            return self.bytes[start..start + literal.len()] == *literal;
        }
        literal.iter().enumerate().all(|(index, byte)| {
            self.chunk(offset + index * 8, 8) == u64::from(*byte)
        })
    }

    fn integer(&self, offset: usize, width: usize, little: bool, signed: bool) -> i64 {
        // The pattern length check precedes all extraction.
        debug_assert!(width <= 64 && offset + width <= self.bits);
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
        if signed && width != 0 {
            let shift = 64 - width;
            ((value << shift) as i64) >> shift
        } else {
            value as i64
        }
    }

    fn chunk(&self, position: usize, width: usize) -> u64 {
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
