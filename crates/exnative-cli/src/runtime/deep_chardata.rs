#[derive(Clone)]
enum DeepUnicodeItem<T, End = Binary> {
    Scalar(T),
    Improper(crate::ExnShared<(List<RecursiveItem<Self>>, End)>),
    Invalid,
}

// End values of improper chardata, shared by the grapheme, codepoint, and
// conversion walkers: a binary, or (typed terminals) an invalid term.
trait ChardataEnd<T>: Clone {
    fn binary(value: Binary) -> Self;
    /// An end holding an invalid term, when this end type can carry one.
    fn invalid_term(value: T) -> Option<Self>;
    fn as_binary(&self) -> Option<&Binary>;
    fn into_leaf(self, binary: &impl Fn(Binary) -> T) -> T;
}

impl<T> ChardataEnd<T> for Binary {
    fn binary(value: Binary) -> Self {
        value
    }

    fn invalid_term(_value: T) -> Option<Self> {
        None
    }

    fn as_binary(&self) -> Option<&Binary> {
        Some(self)
    }

    fn into_leaf(self, binary: &impl Fn(Binary) -> T) -> T {
        binary(self)
    }
}

#[derive(Clone)]
enum ChardataTerm<T> {
    Binary(Binary),
    Invalid(T),
}

impl<T: Clone> ChardataEnd<T> for ChardataTerm<T> {
    fn binary(value: Binary) -> Self {
        Self::Binary(value)
    }

    fn invalid_term(value: T) -> Option<Self> {
        Some(Self::Invalid(value))
    }

    fn as_binary(&self) -> Option<&Binary> {
        match self {
            Self::Binary(value) => Some(value),
            Self::Invalid(_) => None,
        }
    }

    fn into_leaf(self, binary: &impl Fn(Binary) -> T) -> T {
        match self {
            Self::Binary(value) => binary(value),
            Self::Invalid(value) => value,
        }
    }
}


/// What the Unicode conversion walkers need from an improper list's end: the
/// binary it holds, or none for an invalid term, which raises badarg when the
/// walk reaches it.
trait UnicodeEnd: Clone {
    fn end_binary(&self) -> Option<&Binary>;
}

impl UnicodeEnd for Binary {
    fn end_binary(&self) -> Option<&Binary> {
        Some(self)
    }
}

impl<T: Clone> UnicodeEnd for ChardataTerm<T> {
    fn end_binary(&self) -> Option<&Binary> {
        match self {
            Self::Binary(value) => Some(value),
            Self::Invalid(_) => None,
        }
    }
}
