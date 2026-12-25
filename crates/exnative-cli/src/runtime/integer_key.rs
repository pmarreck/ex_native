impl PartialEq for Integer {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Small(left), Self::Small(right)) => left == right,
            _ => self.as_big() == other.as_big(),
        }
    }
}

impl Eq for Integer {}

impl std::hash::Hash for Integer {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        match self {
            Self::Small(value) => std::hash::Hash::hash(value, state),
            Self::Big(value) => match i64::try_from(value.as_ref()) {
                Ok(small) => std::hash::Hash::hash(&small, state),
                Err(_) => std::hash::Hash::hash(value, state),
            },
        }
    }
}
