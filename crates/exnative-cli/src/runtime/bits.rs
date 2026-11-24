#[derive(Clone, Copy, PartialEq, Eq)]
struct Bitstring {
    bytes: &'static [u8],
    bits: usize,
}

struct BitView<'a> {
    bytes: &'a [u8],
    bits: usize,
}

impl Binary {
    fn bit_view(&self) -> BitView<'_> {
        let bytes = self.as_bytes();
        BitView { bytes, bits: bytes.len() * 8 }
    }
}

impl Bitstring {
    fn bit_view(&self) -> BitView<'_> {
        BitView { bytes: self.bytes, bits: self.bits }
    }
}

impl BitView<'_> {
    fn matches(&self, offset: usize, literal: &[u8]) -> bool {
        debug_assert!(offset + literal.len() * 8 <= self.bits);
        if offset.is_multiple_of(8) {
            let start = offset / 8;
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
