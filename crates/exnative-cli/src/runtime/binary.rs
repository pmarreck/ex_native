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
