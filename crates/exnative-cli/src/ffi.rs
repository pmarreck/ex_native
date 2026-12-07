use crate::analysis::Type;
use crate::shapes::Shapes;
use std::collections::BTreeMap;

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
            Self::Void => Type::ATOM,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Prototype {
    pub symbol: String,
    pub result: Value,
    pub parameters: Vec<Parameter>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Parameter {
    Value(Value),
    BorrowedBytes,
    BorrowedArray { scalar: Scalar, count: usize },
    Callback(Callback),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Callback {
    pub args: Vec<Scalar>,
    pub result: Scalar,
}

impl Callback {
    pub fn bridge(&self) -> String {
        let mut name = format!("exn_callback_{}", self.result.name());
        for scalar in &self.args {
            name.push('_');
            name.push_str(scalar.name());
        }
        name
    }

    pub fn rust(&self) -> String {
        let args = std::iter::once("*mut std::ffi::c_void")
            .chain(self.args.iter().map(|scalar| scalar.rust()))
            .collect::<Vec<_>>()
            .join(", ");
        format!("unsafe extern \"C\" fn({args}) -> {}", self.result.rust())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Value {
    Scalar(Scalar),
    Record(Record),
    Handle(String),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Record {
    pub tag: String,
    pub fields: Vec<Field>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Field {
    pub name: String,
    pub scalar: Scalar,
    pub count: Option<usize>,
}

impl Record {
    pub fn rust(&self) -> String {
        format!("ExnCRecord_{}", self.tag)
    }

    pub fn name(&self) -> String {
        format!("struct {}", self.tag)
    }
}

impl Value {
    fn parse(text: &str, records: &BTreeMap<String, Record>) -> Option<Self> {
        if let Some(scalar) = Scalar::parse(text) {
            return Some(Self::Scalar(scalar));
        }
        if let Some(tag) = handle_tag(text, false) {
            return Some(Self::Handle(tag));
        }
        let words: Vec<_> = text.split_whitespace().collect();
        let ["struct", tag] = words.as_slice() else {
            return None;
        };
        records.get(*tag).cloned().map(Self::Record)
    }

    pub fn rust(&self) -> String {
        match self {
            Self::Scalar(scalar) => scalar.rust().into(),
            Self::Record(record) => record.rust(),
            Self::Handle(_) => "*mut std::ffi::c_void".into(),
        }
    }

    pub fn name(&self) -> String {
        match self {
            Self::Scalar(scalar) => scalar.name().into(),
            Self::Record(record) => record.name(),
            Self::Handle(tag) => format!("struct {tag} *"),
        }
    }

    pub fn elixir(&self, shapes: &mut Shapes) -> Type {
        match self {
            Self::Scalar(scalar) => scalar.elixir(),
            Self::Record(record) => {
                let fields = record
                    .fields
                    .iter()
                    .map(|field| {
                        let scalar = field.scalar.elixir();
                        field
                            .count
                            .map_or(scalar, |count| shapes.tuple(vec![scalar; count]))
                    })
                    .collect();
                shapes.tuple(fields)
            }
            Self::Handle(tag) => shapes.foreign_handle(tag),
        }
    }

    pub fn contains(&self, scalar: Scalar) -> bool {
        match self {
            Self::Scalar(value) => *value == scalar,
            Self::Record(record) => record.fields.iter().any(|field| field.scalar == scalar),
            Self::Handle(_) => false,
        }
    }
}

impl Parameter {
    pub fn elixir(&self, shapes: &mut Shapes) -> Option<Type> {
        Some(match self {
            Self::Value(value) => value.elixir(shapes),
            Self::BorrowedBytes => Type::Binary,
            Self::BorrowedArray { scalar, count } => shapes.tuple(vec![scalar.elixir(); *count]),
            Self::Callback(_) => return None,
        })
    }

    pub fn name(&self) -> String {
        match self {
            Self::Value(value) => value.name(),
            Self::BorrowedBytes => "const uint8_t *, size_t".into(),
            Self::BorrowedArray { scalar, count } => format!("const {}[{count}]", scalar.name()),
            Self::Callback(_) => "a scoped C function pointer".into(),
        }
    }
}

impl Prototype {
    pub fn parse(source: &[u8]) -> Result<Self, &'static str> {
        let source = std::str::from_utf8(source)
            .map_err(|_| "the C declaration must be UTF-8")?
            .trim();
        let (source, records) = parse_records(source)?;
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
        let result = Value::parse(result, &records).ok_or("unsupported C return type")?;
        let parameters = match parameters.trim() {
            "void" => Vec::new(),
            "" => return Err("write (void) for a C function without parameters"),
            parameters => parse_parameters(parameters, &records)?,
        };
        Ok(Self {
            symbol: symbol.into(),
            result,
            parameters,
        })
    }

    pub fn records(&self) -> impl Iterator<Item = &Record> {
        std::iter::once(&self.result)
            .chain(
                self.parameters
                    .iter()
                    .filter_map(|parameter| match parameter {
                        Parameter::Value(value) => Some(value),
                        Parameter::BorrowedBytes
                        | Parameter::BorrowedArray { .. }
                        | Parameter::Callback(_) => None,
                    }),
            )
            .filter_map(|value| match value {
                Value::Record(record) => Some(record),
                Value::Scalar(_) | Value::Handle(_) => None,
            })
    }
}

fn parse_records(mut source: &str) -> Result<(&str, BTreeMap<String, Record>), &'static str> {
    let mut records = BTreeMap::new();
    while let Some((head, rest)) = source.split_once('{') {
        if head.contains('(') {
            break;
        }
        let words: Vec<_> = head.split_whitespace().collect();
        let ["struct", tag] = words.as_slice() else {
            return Err("expected a named C struct definition");
        };
        if !identifier(tag) {
            return Err("expected a C identifier for the struct tag");
        }
        let (body, rest) = rest
            .split_once('}')
            .ok_or("missing end of C struct definition")?;
        let body = body
            .trim()
            .strip_suffix(';')
            .ok_or("C struct fields require semicolons")?;
        let fields: Vec<_> = body.split(';').map(parse_field).collect::<Result<_, _>>()?;
        for (index, field) in fields.iter().enumerate() {
            if fields[..index].iter().any(|prior| prior.name == field.name) {
                return Err("duplicate C struct field");
            }
        }
        let record = Record {
            tag: (*tag).into(),
            fields,
        };
        if records.insert(record.tag.clone(), record).is_some() {
            return Err("duplicate C struct tag");
        }
        source = rest
            .trim_start()
            .strip_prefix(';')
            .ok_or("C struct definitions require a trailing semicolon")?
            .trim_start();
    }
    Ok((source, records))
}

fn parse_field(text: &str) -> Result<Field, &'static str> {
    let text = text.trim();
    let (declaration, count) = if let Some((declaration, count)) = text
        .strip_suffix(']')
        .and_then(|text| text.rsplit_once('['))
    {
        let count = count
            .trim()
            .parse::<usize>()
            .ok()
            .filter(|count| (1..=256).contains(count))
            .ok_or("C struct arrays require a fixed length from 1 to 256")?;
        (declaration.trim_end(), Some(count))
    } else {
        (text, None)
    };
    let (ty, name) = declaration
        .rsplit_once(char::is_whitespace)
        .ok_or("expected a C struct field type and name")?;
    if !identifier(name) {
        return Err("expected a C identifier for the struct field");
    }
    let scalar = Scalar::parse(ty)
        .filter(|scalar| *scalar != Scalar::Void)
        .ok_or("unsupported C struct field type")?;
    Ok(Field {
        name: name.into(),
        scalar,
        count,
    })
}

fn parse_parameters(
    parameters: &str,
    records: &BTreeMap<String, Record>,
) -> Result<Vec<Parameter>, &'static str> {
    let mut fields = parameter_declarations(parameters)?.into_iter();
    let mut result = Vec::new();
    let mut seen_callback = false;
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
        let parameter = if field.contains('(') {
            if seen_callback {
                return Err("a C call supports one scoped callback");
            }
            let callback = parse_callback(field)?;
            if !fields.next().is_some_and(void_pointer) {
                return Err("a C callback parameter must be followed by void * context");
            }
            seen_callback = true;
            Parameter::Callback(callback)
        } else if is_byte_pointer {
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
        } else if let Some((head, count)) = field
            .trim()
            .strip_suffix(']')
            .and_then(|text| text.rsplit_once('['))
        {
            parse_borrowed_array(head, count)?
        } else {
            Parameter::Value(parse_parameter(field, records)?)
        };
        result.push(parameter);
    }
    Ok(result)
}

fn parameter_declarations(parameters: &str) -> Result<Vec<&str>, &'static str> {
    let mut fields = Vec::new();
    let mut start = 0;
    let mut depth = 0usize;
    for (index, byte) in parameters.bytes().enumerate() {
        match byte {
            b'(' => depth += 1,
            b')' => {
                depth = depth
                    .checked_sub(1)
                    .ok_or("unbalanced C parameter parentheses")?;
            }
            b',' if depth == 0 => {
                fields.push(&parameters[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    if depth != 0 {
        return Err("unbalanced C parameter parentheses");
    }
    fields.push(&parameters[start..]);
    Ok(fields)
}

fn void_pointer(declaration: &str) -> bool {
    let normalized = declaration.replace('*', " * ");
    let terms: Vec<_> = normalized.split_whitespace().collect();
    matches!(terms.as_slice(), ["void", "*"])
        || matches!(terms.as_slice(), ["void", "*", name] if identifier(name))
}

fn parse_callback(declaration: &str) -> Result<Callback, &'static str> {
    let (result, rest) = declaration
        .split_once('(')
        .ok_or("expected a C function pointer")?;
    let result = Scalar::parse(result).ok_or("a C callback requires a scalar or void result")?;
    let (binding, fields) = rest
        .split_once(')')
        .ok_or("expected a C function pointer")?;
    let name = binding.trim().strip_prefix('*').unwrap_or_default().trim();
    if !identifier(name) {
        return Err("expected (*name) in the C callback declaration");
    }
    let fields = fields
        .trim()
        .strip_prefix('(')
        .and_then(|fields| fields.strip_suffix(')'))
        .ok_or("expected C callback parameters")?;
    let mut args = fields.split(',');
    if !args.next().is_some_and(void_pointer) {
        return Err("the first C callback parameter must be void * context");
    }
    let scalars = BTreeMap::new();
    let args = args
        .map(
            |declaration| match parse_parameter(declaration, &scalars)? {
                Value::Scalar(scalar) => Ok(scalar),
                _ => Err("C callback parameters must be scalar"),
            },
        )
        .collect::<Result<_, _>>()?;
    Ok(Callback { args, result })
}

fn parse_borrowed_array(declaration: &str, count: &str) -> Result<Parameter, &'static str> {
    let (ty, name) = declaration
        .trim_end()
        .rsplit_once(char::is_whitespace)
        .ok_or("a borrowed C array needs a scalar type and parameter name")?;
    if !identifier(name) {
        return Err("expected a C identifier for the array parameter");
    }
    let ty = ty.split_whitespace().collect::<Vec<_>>().join(" ");
    let scalar = ty
        .strip_prefix("const ")
        .or_else(|| ty.strip_suffix(" const"))
        .ok_or("borrowed C arrays require a const scalar element type")?;
    let scalar = Scalar::parse(scalar)
        .filter(|scalar| *scalar != Scalar::Void)
        .ok_or("unsupported C array element type")?;
    let count = count.split_whitespace().collect::<Vec<_>>();
    let size = match count.as_slice() {
        ["static", size] | [size] => size.parse::<usize>().ok(),
        _ => None,
    };
    let count = size
        .filter(|count| (1..=256).contains(count))
        .ok_or("borrowed C arrays require a fixed length from 1 to 256")?;
    Ok(Parameter::BorrowedArray { scalar, count })
}

fn handle_tag(text: &str, parameter: bool) -> Option<String> {
    let normalized = text.replace('*', " * ");
    let words: Vec<_> = normalized.split_whitespace().collect();
    match words.as_slice() {
        ["struct", tag, "*"] if identifier(tag) => Some((*tag).into()),
        ["struct", tag, "*", name] if parameter && identifier(tag) && identifier(name) => {
            Some((*tag).into())
        }
        _ => None,
    }
}

fn parse_parameter(text: &str, records: &BTreeMap<String, Record>) -> Result<Value, &'static str> {
    if let Some(tag) = handle_tag(text, true) {
        return Ok(Value::Handle(tag));
    }
    let ty = Value::parse(text, records).or_else(|| {
        let (ty, name) = text.trim().rsplit_once(char::is_whitespace)?;
        identifier(name)
            .then(|| Value::parse(ty, records))
            .flatten()
    });
    ty.filter(|ty| *ty != Value::Scalar(Scalar::Void))
        .ok_or("unsupported C parameter type")
}

fn identifier(text: &str) -> bool {
    let mut bytes = text.bytes();
    bytes
        .next()
        .is_some_and(|byte| byte.is_ascii_alphabetic() || byte == b'_')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}
