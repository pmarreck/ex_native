use crate::analysis::Type;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Scalar {
    I32,
    U32,
    I64,
    U64,
    F32,
    F64,
    Void,
}

impl Scalar {
    fn parse(text: &str) -> Option<Self> {
        Some(
            match text
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .as_str()
            {
                "int" | "signed" | "signed int" | "int32_t" => Self::I32,
                "unsigned" | "unsigned int" | "uint32_t" => Self::U32,
                "long" | "long int" | "long long" | "long long int" | "int64_t" => Self::I64,
                "unsigned long"
                | "unsigned long int"
                | "unsigned long long"
                | "unsigned long long int"
                | "uint64_t" => Self::U64,
                "float" => Self::F32,
                "double" => Self::F64,
                "void" => Self::Void,
                _ => return None,
            },
        )
    }

    pub fn rust(self) -> &'static str {
        match self {
            Self::I32 => "i32",
            Self::U32 => "u32",
            Self::I64 => "i64",
            Self::U64 => "u64",
            Self::F32 => "f32",
            Self::F64 => "f64",
            Self::Void => "()",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::I32 => "int32_t",
            Self::U32 => "uint32_t",
            Self::I64 => "int64_t",
            Self::U64 => "uint64_t",
            Self::F32 => "float",
            Self::F64 => "double",
            Self::Void => "void",
        }
    }

    pub fn elixir(self) -> Type {
        match self {
            Self::I32 | Self::U32 | Self::I64 | Self::U64 => Type::Integer,
            Self::F32 | Self::F64 => Type::Float,
            Self::Void => Type::Atom,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Prototype {
    pub symbol: String,
    pub result: Scalar,
    pub parameters: Vec<Parameter>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Parameter {
    Scalar(Scalar),
    BorrowedBytes,
}

impl Parameter {
    pub fn elixir(self) -> Type {
        match self {
            Self::Scalar(scalar) => scalar.elixir(),
            Self::BorrowedBytes => Type::Binary,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Scalar(scalar) => scalar.name(),
            Self::BorrowedBytes => "const uint8_t *, size_t",
        }
    }
}

impl Prototype {
    pub fn parse(source: &[u8]) -> Result<Self, &'static str> {
        let source = std::str::from_utf8(source)
            .map_err(|_| "the C declaration must be UTF-8")?
            .trim();
        let source = source.strip_suffix(';').unwrap_or(source).trim_end();
        let source = source
            .strip_prefix("extern ")
            .unwrap_or(source)
            .trim_start();
        let (head, parameters) = source
            .strip_suffix(')')
            .and_then(|text| text.split_once('('))
            .ok_or("expected a C function prototype")?;
        let (result, symbol) = head
            .trim()
            .rsplit_once(char::is_whitespace)
            .ok_or("expected a return type and a C symbol name")?;
        if !identifier(symbol) {
            return Err("expected a C identifier for the symbol name");
        }
        let result = Scalar::parse(result).ok_or("unsupported C return type")?;
        let parameters = match parameters.trim() {
            "void" => Vec::new(),
            "" => return Err("write (void) for a C function without parameters"),
            parameters => parse_parameters(parameters)?,
        };
        Ok(Self {
            symbol: symbol.into(),
            result,
            parameters,
        })
    }
}

fn parse_parameters(parameters: &str) -> Result<Vec<Parameter>, &'static str> {
    let mut fields = parameters.split(',');
    let mut result = Vec::new();
    while let Some(field) = fields.next() {
        let normalized = field.replace('*', " * ");
        let words: Vec<_> = normalized.split_whitespace().collect();
        let is_byte_pointer = [
            &["const", "uint8_t", "*"][..],
            &["uint8_t", "const", "*"][..],
        ]
        .iter()
        .any(|prefix| {
            matches!(words.strip_prefix(*prefix), Some([]))
                || matches!(words.strip_prefix(*prefix), Some([name]) if identifier(name))
        });
        let parameter = if is_byte_pointer {
            let length: Vec<_> = fields
                .next()
                .unwrap_or_default()
                .split_whitespace()
                .collect();
            if !matches!(length.as_slice(), ["size_t"])
                && !matches!(length.as_slice(), ["size_t", name] if identifier(name))
            {
                return Err("a borrowed C byte pointer must be followed by size_t");
            }
            Parameter::BorrowedBytes
        } else {
            Parameter::Scalar(parse_parameter(field)?)
        };
        result.push(parameter);
    }
    Ok(result)
}

fn parse_parameter(text: &str) -> Result<Scalar, &'static str> {
    let ty = Scalar::parse(text).or_else(|| {
        let (ty, name) = text.trim().rsplit_once(char::is_whitespace)?;
        identifier(name).then(|| Scalar::parse(ty)).flatten()
    });
    ty.filter(|ty| *ty != Scalar::Void)
        .ok_or("unsupported C parameter type")
}

fn identifier(text: &str) -> bool {
    let mut bytes = text.bytes();
    bytes
        .next()
        .is_some_and(|byte| byte.is_ascii_alphabetic() || byte == b'_')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}
