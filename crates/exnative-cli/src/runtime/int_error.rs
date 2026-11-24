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
    Raised(Vec<u8>),
    CaseClause(String),
    FunctionClause(&'static str),
    Match(String),
    WithClause(String),
    TryClause(String),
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

impl RuntimeError {
    fn class(&self) -> Option<&'static str> {
        Some(match self {
            Self::Arithmetic => "ArithmeticError",
            Self::SystemLimit => "SystemLimitError",
            Self::InvalidIntegerText
            | Self::InvalidRadix
            | Self::InvalidChardata
            | Self::BitConstruction(..)
            | Self::InvalidBoolean => "ArgumentError",
            Self::UnicodeConversion(_) => "UnicodeConversionError",
            Self::Raised(_) => "RuntimeError",
            Self::CaseClause(_) => "CaseClauseError",
            Self::FunctionClause(_) => "FunctionClauseError",
            Self::Match(_) => "MatchError",
            Self::WithClause(_) => "WithClauseError",
            Self::TryClause(_) => "TryClauseError",
            Self::CondClause => "CondClauseError",
            Self::BadBoolean(..) => "BadBooleanError",
            Self::Io(_) | Self::IntegerInvariant => return None,
        })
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
            Self::Raised(bytes) => match std::str::from_utf8(bytes) {
                Ok(message) => write!(formatter, "** (RuntimeError) {message}"),
                Err(_) => write!(formatter, "** (RuntimeError) {}", inspect_binary(bytes)),
            },
            Self::CaseClause(value) => write!(formatter, "** (CaseClauseError) no case clause matching:\n\n    {value}\n"),
            Self::FunctionClause(function) => write!(
                formatter,
                "** (FunctionClauseError) no function clause matching in {function}"
            ),
            Self::Match(value) => write!(formatter, "** (MatchError) no match of right hand side value:\n\n    {value}\n"),
            Self::WithClause(value) => write!(formatter, "** (WithClauseError) no with clause matching:\n\n    {value}\n"),
            Self::TryClause(value) => write!(formatter, "** (TryClauseError) no try clause matching:\n\n    {value}\n"),
            Self::CondClause => formatter.write_str("** (CondClauseError) no cond clause evaluated to a truthy value"),
            Self::InvalidBoolean => formatter.write_str("** (ArgumentError) argument error"),
            Self::BadBoolean(operation, value) => write!(formatter, "** (BadBooleanError) expected a boolean on left-side of {operation:?}, got:\n\n    {value}\n"),
            Self::IntegerInvariant => {
                formatter.write_str("error[EXN-INTERNAL]: invalid integer constant or range proof")
            }
        }
    }
}

fn inspect_sequence(
    open: &str,
    close: &str,
    values: impl IntoIterator<Item = String>,
) -> String {
    let mut values = values.into_iter();
    let mut parts: Vec<_> = values.by_ref().take(50).collect();
    if values.next().is_some() {
        parts.push("...".into());
    }
    format!("{open}{}{close}", parts.join(", "))
}

fn quoted_text(text: &str) -> String {
    use std::fmt::Write as _;

    let mut result = String::from("\"");
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        let escape = match ch {
            '\u{7}' => "\\a",
            '\u{8}' => "\\b",
            '\t' => "\\t",
            '\n' => "\\n",
            '\u{b}' => "\\v",
            '\u{c}' => "\\f",
            '\r' => "\\r",
            '\u{1b}' => "\\e",
            '\u{7f}' => "\\d",
            '"' => "\\\"",
            '\\' => "\\\\",
            '#' if chars.peek() == Some(&'{') => "\\#",
            value if value.is_control()
                || (value != ' ' && value.is_whitespace())
                || matches!(value, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{feff}') =>
            {
                let codepoint = u32::from(value);
                if codepoint <= 0xffff {
                    write!(result, "\\u{codepoint:04X}").unwrap();
                } else {
                    write!(result, "\\u{{{codepoint:X}}}").unwrap();
                }
                continue;
            }
            _ => {
                result.push(ch);
                continue;
            }
        };
        result.push_str(escape);
    }
    result.push('"');
    result
}

fn printable_byte(byte: u8) -> bool {
    matches!(byte, 7..=13 | 27 | 32..=127)
}

fn inspect_binary(bytes: &[u8]) -> String {
    if let Ok(text) = std::str::from_utf8(bytes)
        && bytes.iter().all(|&byte| !byte.is_ascii() || printable_byte(byte))
    {
        quoted_text(text)
    } else {
        inspect_sequence("<<", ">>", bytes.iter().map(u8::to_string))
    }
}

fn inspect_charlist(bytes: impl Iterator<Item = Option<u8>>) -> Option<String> {
    let bytes = bytes
        .map(|byte| byte.filter(|byte| printable_byte(*byte)))
        .collect::<Option<Vec<_>>>()?;
    if bytes.is_empty() {
        return None;
    }
    let text = std::str::from_utf8(&bytes).expect("printable charlist uses ASCII");
    Some(format!("~c{}", quoted_text(text)))
}
