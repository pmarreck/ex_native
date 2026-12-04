#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub enum StrictFloatOperation {
    Binary,
    String,
    Charlist,
    List,
}

impl StrictFloatOperation {
    pub fn name(self) -> &'static str {
        match self {
            Self::Binary => "erlang.binary_to_float/1",
            Self::String => "String.to_float/1",
            Self::Charlist => "erlang.list_to_float/1",
            Self::List => "List.to_float/1",
        }
    }
}
