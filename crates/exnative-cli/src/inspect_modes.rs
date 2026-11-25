#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InspectModes {
    pub radix: InspectRadix,
    pub binaries: InspectBinaries,
    pub charlists: InspectCharlists,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InspectRadix {
    #[default]
    Decimal,
    Binary,
    Octal,
    Hex,
}

impl InspectRadix {
    pub fn base(self) -> u32 {
        match self {
            Self::Decimal => 10,
            Self::Binary => 2,
            Self::Octal => 8,
            Self::Hex => 16,
        }
    }

    pub fn prefix(self) -> &'static str {
        match self {
            Self::Decimal => "",
            Self::Binary => "0b",
            Self::Octal => "0o",
            Self::Hex => "0x",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InspectBinaries {
    #[default]
    Infer,
    AsBinaries,
    AsStrings,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InspectCharlists {
    #[default]
    Infer,
    AsLists,
    AsCharlists,
}
