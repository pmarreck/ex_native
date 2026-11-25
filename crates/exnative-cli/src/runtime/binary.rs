#[derive(Clone)]
enum Binary {
    Literal(&'static [u8]),
    Owned(crate::ExnShared<[u8]>),
    // Keep the builder's capacity available for a following append.
    Buffer(crate::ExnShared<Vec<u8>>),
    Slice(crate::ExnShared<BinarySlice>),
}

struct BinarySlice {
    source: Binary,
    start: usize,
    len: usize,
    packed: crate::ExnOnceCell<Box<[u8]>>,
}

impl Binary {
    fn from_buffer(bytes: Vec<u8>) -> Self {
        if bytes.is_empty() {
            Self::Literal(&[])
        } else {
            Self::Buffer(crate::ExnShared::new(bytes))
        }
    }

    fn byte_length(&self) -> usize {
        match self {
            Self::Literal(bytes) => bytes.len(),
            Self::Owned(bytes) => bytes.len(),
            Self::Buffer(bytes) => bytes.len(),
            Self::Slice(slice) => slice.len,
        }
    }

    fn byte_slice(&self, offset: usize, len: usize) -> Self {
        if len == 0 {
            return Self::Literal(&[]);
        }
        let (source, start) = match self {
            Self::Literal(bytes) => return Self::Literal(&bytes[offset..offset + len]),
            Self::Owned(_) | Self::Buffer(_) => (self.clone(), offset * 8),
            Self::Slice(slice) => (slice.source.clone(), slice.start + offset * 8),
        };
        Self::Slice(crate::ExnShared::new(BinarySlice {
            source,
            start,
            len,
            packed: crate::ExnOnceCell::new(),
        }))
    }

    fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Literal(bytes) => bytes,
            Self::Owned(bytes) => bytes,
            Self::Buffer(bytes) => bytes,
            Self::Slice(slice) => {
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
    }
}

impl PartialEq for Binary {
    fn eq(&self, other: &Self) -> bool {
        self.as_bytes() == other.as_bytes()
    }
}

impl Eq for Binary {}

impl std::hash::Hash for Binary {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(self.as_bytes(), state);
    }
}
