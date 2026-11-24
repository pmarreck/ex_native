#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Comparison {
    Equal,
    NotEqual,
    ExactEqual,
    ExactNotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}

impl Comparison {
    pub fn from_call(name: &str) -> Option<Self> {
        match name {
            "==" => Some(Self::Equal),
            "!=" | "/=" => Some(Self::NotEqual),
            "===" | "=:=" => Some(Self::ExactEqual),
            "!==" | "=/=" => Some(Self::ExactNotEqual),
            "<" => Some(Self::Less),
            "<=" | "=<" => Some(Self::LessEqual),
            ">" => Some(Self::Greater),
            ">=" => Some(Self::GreaterEqual),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Equal => "Kernel.==/2",
            Self::NotEqual => "Kernel.!=/2",
            Self::ExactEqual => "Kernel.===/2",
            Self::ExactNotEqual => "Kernel.!==/2",
            Self::Less => "Kernel.</2",
            Self::LessEqual => "Kernel.<=/2",
            Self::Greater => "Kernel.>/2",
            Self::GreaterEqual => "Kernel.>=/2",
        }
    }

    pub fn exact(self) -> bool {
        matches!(self, Self::ExactEqual | Self::ExactNotEqual)
    }

    pub fn equality(self) -> bool {
        matches!(
            self,
            Self::Equal | Self::NotEqual | Self::ExactEqual | Self::ExactNotEqual
        )
    }

    pub fn negated(self) -> bool {
        matches!(self, Self::NotEqual | Self::ExactNotEqual)
    }

    pub fn ordering_test(self) -> &'static str {
        match self {
            Self::Equal | Self::ExactEqual => "is_eq",
            Self::NotEqual | Self::ExactNotEqual => "is_ne",
            Self::Less => "is_lt",
            Self::LessEqual => "is_le",
            Self::Greater => "is_gt",
            Self::GreaterEqual => "is_ge",
        }
    }
}
