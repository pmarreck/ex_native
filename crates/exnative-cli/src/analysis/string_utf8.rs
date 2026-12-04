use super::Type;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum StringUtf8Operation {
    Valid,
    ValidWithAlgorithm,
    ValidCharacter,
    ReplaceInvalid,
    ReplaceInvalidWith,
    ByteSlice,
}

impl StringUtf8Operation {
    pub(super) fn resolve(function: &str, arity: usize) -> Option<Self> {
        Some(match (function, arity) {
            ("valid?", 1) => Self::Valid,
            ("valid?", 2) => Self::ValidWithAlgorithm,
            ("valid_character?", 1) => Self::ValidCharacter,
            ("replace_invalid", 1) => Self::ReplaceInvalid,
            ("replace_invalid", 2) => Self::ReplaceInvalidWith,
            ("byte_slice", 3) => Self::ByteSlice,
            _ => return None,
        })
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Valid => "String.valid?/1",
            Self::ValidWithAlgorithm => "String.valid?/2",
            Self::ValidCharacter => "String.valid_character?/1",
            Self::ReplaceInvalid => "String.replace_invalid/1",
            Self::ReplaceInvalidWith => "String.replace_invalid/2",
            Self::ByteSlice => "String.byte_slice/3",
        }
    }

    pub(super) fn capability(self) -> &'static str {
        match self {
            Self::Valid | Self::ValidWithAlgorithm => "utf8-string-validation",
            Self::ValidCharacter => "utf8-character-validation",
            Self::ReplaceInvalid | Self::ReplaceInvalidWith => "utf8-string-repair",
            Self::ByteSlice => "utf8-byte-slice",
        }
    }

    pub(super) fn output(self) -> Type {
        match self {
            Self::Valid | Self::ValidWithAlgorithm | Self::ValidCharacter => Type::Atom,
            Self::ReplaceInvalid | Self::ReplaceInvalidWith | Self::ByteSlice => Type::Binary,
        }
    }
}
