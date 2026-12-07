use super::Type;
use crate::shapes::Shapes;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum StringUtf8Operation {
    Valid,
    ValidWithAlgorithm,
    ValidCharacter,
    ReplaceInvalid,
    ReplaceInvalidWith,
    ByteSlice,
    Printable,
    PrintableWithLimit,
    Chunk,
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
            ("printable?", 1) => Self::Printable,
            ("printable?", 2) => Self::PrintableWithLimit,
            ("chunk", 2) => Self::Chunk,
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
            Self::Printable => "String.printable?/1",
            Self::PrintableWithLimit => "String.printable?/2",
            Self::Chunk => "String.chunk/2",
        }
    }

    pub(super) fn capability(self) -> &'static str {
        match self {
            Self::Valid | Self::ValidWithAlgorithm => "utf8-string-validation",
            Self::ValidCharacter => "utf8-character-validation",
            Self::ReplaceInvalid | Self::ReplaceInvalidWith => "utf8-string-repair",
            Self::ByteSlice => "utf8-byte-slice",
            Self::Printable | Self::PrintableWithLimit | Self::Chunk => "utf8-character-traits",
        }
    }

    pub(super) fn output(self, shapes: &mut Shapes) -> Type {
        match self {
            Self::Valid
            | Self::ValidWithAlgorithm
            | Self::ValidCharacter
            | Self::Printable
            | Self::PrintableWithLimit => Type::ATOM,
            Self::ReplaceInvalid | Self::ReplaceInvalidWith | Self::ByteSlice => Type::Binary,
            Self::Chunk => shapes.list(Some(Type::Binary)),
        }
    }
}
