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
    pub parameters: Vec<Scalar>,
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
            parameters => parameters
                .split(',')
                .map(parse_parameter)
                .collect::<Result<_, _>>()?,
        };
        Ok(Self {
            symbol: symbol.into(),
            result,
            parameters,
        })
    }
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
