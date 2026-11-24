#[derive(Debug)]
enum RuntimeError {
    Io(std::io::Error),
    Arithmetic,
    SystemLimit,
    InvalidIntegerText,
    InvalidRadix,
    InvalidChardata,
    BitConstruction(usize, &'static str, String),
    UnicodeConversion(String),
    CaseClause(String),
    FunctionClause(&'static str),
    Match(String),
    WithClause(String),
    CondClause,
    InvalidBoolean,
    BadBoolean(&'static str, String),
    IntegerInvariant,
}

impl From<std::io::Error> for RuntimeError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl std::fmt::Display for RuntimeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => error.fmt(formatter),
            Self::Arithmetic => {
                formatter.write_str("** (ArithmeticError) bad argument in arithmetic expression")
            }
            Self::SystemLimit => {
                formatter.write_str("** (SystemLimitError) a system limit has been reached")
            }
            Self::InvalidIntegerText => formatter.write_str(
                "** (ArgumentError) errors were found at the given arguments:\n\n  * 1st argument: not a textual representation of an integer",
            ),
            Self::InvalidRadix => formatter.write_str(
                "** (ArgumentError) errors were found at the given arguments:\n\n  * 2nd argument: not an integer in the range 2 through 36",
            ),
            Self::InvalidChardata => formatter.write_str("** (ArgumentError) argument error"),
            Self::BitConstruction(segment, kind, detail) => write!(formatter,
                "** (ArgumentError) construction of binary failed: segment {segment} of type '{kind}': {detail}"
            ),
            Self::UnicodeConversion(message) => write!(formatter, "** (UnicodeConversionError) {message}"),
            Self::CaseClause(value) => write!(formatter, "** (CaseClauseError) no case clause matching:\n\n    {value}\n"),
            Self::FunctionClause(function) => write!(
                formatter,
                "** (FunctionClauseError) no function clause matching in {function}"
            ),
            Self::Match(value) => write!(formatter, "** (MatchError) no match of right hand side value:\n\n    {value}\n"),
            Self::WithClause(value) => write!(formatter, "** (WithClauseError) no with clause matching: {value}"),
            Self::CondClause => formatter.write_str("** (CondClauseError) no cond clause evaluated to a truthy value"),
            Self::InvalidBoolean => formatter.write_str("** (ArgumentError) argument error"),
            Self::BadBoolean(operation, value) => write!(formatter, "** (BadBooleanError) expected a boolean on left-side of {operation:?}, got:\n\n    {value}\n"),
            Self::IntegerInvariant => {
                formatter.write_str("error[EXN-INTERNAL]: invalid integer constant or range proof")
            }
        }
    }
}
