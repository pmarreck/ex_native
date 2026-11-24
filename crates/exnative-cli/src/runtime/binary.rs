#[derive(Clone)]
enum Binary {
    Literal(&'static [u8]),
    Owned(std::rc::Rc<[u8]>),
    Slice(std::rc::Rc<BinarySlice>),
}

struct BinarySlice {
    source: Binary,
    start: usize,
    len: usize,
    packed: std::cell::OnceCell<Box<[u8]>>,
}

impl Binary {
    fn byte_length(&self) -> usize {
        match self {
            Self::Literal(bytes) => bytes.len(),
            Self::Owned(bytes) => bytes.len(),
            Self::Slice(slice) => slice.len,
        }
    }

    fn byte_slice(&self, offset: usize, len: usize) -> Self {
        if len == 0 {
            return Self::Literal(&[]);
        }
        let (source, start) = match self {
            Self::Literal(bytes) => return Self::Literal(&bytes[offset..offset + len]),
            Self::Owned(_) => (self.clone(), offset * 8),
            Self::Slice(slice) => (slice.source.clone(), slice.start + offset * 8),
        };
        Self::Slice(std::rc::Rc::new(BinarySlice {
            source,
            start,
            len,
            packed: std::cell::OnceCell::new(),
        }))
    }

    fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Literal(bytes) => bytes,
            Self::Owned(bytes) => bytes,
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
