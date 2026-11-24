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
        use std::hash::Hash;

        match self {
            Self::Small(value) => value.hash(state),
            Self::Big(value) => match i64::try_from(value.as_ref()) {
                Ok(small) => small.hash(state),
                Err(_) => value.hash(state),
            },
        }
    }
}
