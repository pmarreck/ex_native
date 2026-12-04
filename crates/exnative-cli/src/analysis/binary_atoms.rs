use super::TypedExpr;

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub enum BinaryAtomOperation {
    Create,
    CreateEncoded,
    Existing,
    ExistingEncoded,
    StringCreate,
    StringExisting,
}

impl BinaryAtomOperation {
    pub(super) fn resolve(module: &str, name: &str, arity: usize) -> Option<Self> {
        Some(match (module, name, arity) {
            ("erlang", "binary_to_atom", 1) => Self::Create,
            ("erlang", "binary_to_atom", 2) => Self::CreateEncoded,
            ("erlang", "binary_to_existing_atom", 1) => Self::Existing,
            ("erlang", "binary_to_existing_atom", 2) => Self::ExistingEncoded,
            ("String", "to_atom", 1) => Self::StringCreate,
            ("String", "to_existing_atom", 1) => Self::StringExisting,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Create => "erlang.binary_to_atom/1",
            Self::CreateEncoded => "erlang.binary_to_atom/2",
            Self::Existing => "erlang.binary_to_existing_atom/1",
            Self::ExistingEncoded => "erlang.binary_to_existing_atom/2",
            Self::StringCreate => "String.to_atom/1",
            Self::StringExisting => "String.to_existing_atom/1",
        }
    }

    pub fn existing(self) -> bool {
        matches!(
            self,
            Self::Existing | Self::ExistingEncoded | Self::StringExisting
        )
    }

    pub fn string_wrapper(self) -> bool {
        matches!(self, Self::StringCreate | Self::StringExisting)
    }
}

pub struct BinaryAtomCall {
    pub operation: BinaryAtomOperation,
    pub value: Box<TypedExpr>,
    pub encoding: Option<Box<TypedExpr>>,
}
