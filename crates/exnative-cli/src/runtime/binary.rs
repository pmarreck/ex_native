#[derive(Clone)]
#[allow(dead_code, reason = "each program builds only some kinds of binaries")]
enum Binary {
    Literal(&'static [u8]),
    Owned(crate::ExnShared<[u8]>),
    // Keep the builder's capacity available for a following append.
    Buffer(crate::ExnShared<Vec<u8>>),
    BufferView {
        bytes: crate::ExnShared<Vec<u8>>,
        start: u32,
        len: u32,
    },
    Slice(crate::ExnShared<BinarySlice>),
}

struct BinarySlice {
    source: Binary,
    start: usize,
    len: usize,
    packed: crate::ExnOnceCell<Box<[u8]>>,
    // The bytes, instead of `source`, of a long value that grew while something used
    // it. This is not a variant of `Binary`, as one more makes all binaries slower.
    pieces: Option<BinaryPieces>,
}

impl Binary {
    fn from_buffer(bytes: Vec<u8>) -> Self {
        if bytes.is_empty() {
            Self::Literal(&[])
        } else {
            Self::Buffer(crate::ExnShared::new(bytes))
        }
    }

    #[inline(always)]
    fn byte_length(&self) -> usize {
        match self {
            Self::Literal(bytes) => bytes.len(),
            Self::Owned(bytes) => bytes.len(),
            Self::Buffer(bytes) => bytes.len(),
            Self::BufferView { len, .. } => *len as usize,
            Self::Slice(slice) => slice.len,
        }
    }

    fn buffer_slice(&self, offset: usize, len: usize) -> Option<Self> {
        let (bytes, start) = match self {
            Self::Buffer(bytes) => (bytes, 0),
            Self::BufferView { bytes, start, .. } => (bytes, *start),
            _ => return None,
        };
        let start = start.checked_add(u32::try_from(offset).ok()?)?;
        let len = u32::try_from(len).ok()?;
        Some(Self::BufferView {
            bytes: bytes.clone(),
            start,
            len,
        })
    }

    fn byte_slice(&self, offset: usize, len: usize) -> Self {
        if len == 0 {
            return Self::Literal(&[]);
        }
        if let Some(view) = self.buffer_slice(offset, len) {
            return view;
        }
        if let Some(pieces) = self.shared_pieces() {
            return pieces.slice(offset, len);
        }
        let (source, start) = match self {
            Self::Literal(bytes) => return Self::Literal(&bytes[offset..offset + len]),
            Self::Owned(_) | Self::Buffer(_) | Self::BufferView { .. } => {
                (self.clone(), offset * 8)
            }
            Self::Slice(slice) => (slice.source.clone(), slice.start + offset * 8),
        };
        Self::Slice(crate::ExnShared::new(BinarySlice {
            source,
            start,
            len,
            packed: crate::ExnOnceCell::new(),
            pieces: None,
        }))
    }

    #[inline(always)]
    fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Literal(bytes) => bytes,
            Self::Owned(bytes) => bytes,
            Self::Buffer(bytes) => bytes,
            Self::BufferView { bytes, start, len } => {
                let start = *start as usize;
                &bytes[start..start + *len as usize]
            }
            Self::Slice(slice) => Self::slice_bytes(slice),
        }
    }

    // Recursive and rarely needed, so keep it out of the inlined fast path.
    #[inline(never)]
    fn slice_bytes(slice: &BinarySlice) -> &[u8] {
        if let Some(pieces) = &slice.pieces {
            return pieces.joined();
        }
        let (start, shift) = (slice.start / 8, slice.start % 8);
        let bytes = slice.source.as_bytes();
        if shift == 0 {
            &bytes[start..start + slice.len]
        } else {
            slice.packed.get_or_init(|| {
                bytes[start..=start + slice.len]
                    .windows(2)
                    .map(|pair| (pair[0] << shift) | (pair[1] >> (8 - shift)))
                    .collect()
            })
        }
    }
}

impl PartialEq for Binary {
    fn eq(&self, other: &Self) -> bool {
        // Do not join pieces to compare values of different lengths.
        if matches!((self, other), (Self::Slice(_), _) | (_, Self::Slice(_)))
            && self.byte_length() != other.byte_length()
        {
            return false;
        }
        self.as_bytes() == other.as_bytes()
    }
}

impl Eq for Binary {}

impl std::hash::Hash for Binary {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(self.as_bytes(), state);
    }
}
