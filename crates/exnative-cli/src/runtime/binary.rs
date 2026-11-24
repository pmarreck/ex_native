#[derive(Clone)]
enum Binary {
    Literal(&'static [u8]),
    Owned(std::rc::Rc<[u8]>),
}

impl Binary {
    fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Literal(bytes) => bytes,
            Self::Owned(bytes) => bytes,
        }
    }
}
