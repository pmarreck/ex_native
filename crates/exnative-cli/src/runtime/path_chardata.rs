enum PathValue<'a> {
    Binary(&'a Binary),
    OwnedBinary(Binary),
    Codepoint(i64),
    WideInteger(&'a dyn std::fmt::Display),
    List(PathList<'a>),
    Other(PathOpaque<'a>),
}

struct PathOpaque<'a> {
    keyword: bool,
    render: Box<dyn Fn(&mut ValueInspection, bool) + 'a>,
}

struct PathList<'a> {
    cells: Box<dyn Iterator<Item = PathValue<'a>> + 'a>,
    tail: Option<Box<PathValue<'a>>>,
}

impl<'a> PathList<'a> {
    fn new(cells: impl Iterator<Item = PathValue<'a>> + 'a, tail: Option<PathValue<'a>>) -> Self {
        Self {
            cells: Box::new(cells),
            tail: tail.map(Box::new),
        }
    }

    fn with_tail(cells: impl Iterator<Item = PathValue<'a>> + 'a, tail: PathValue<'a>) -> Self {
        match tail {
            // A typed cons can hold another cons in its tail. The cells belong
            // to one logical list, with only the final term as its terminator.
            PathValue::List(rest) => Self {
                cells: Box::new(cells.chain(rest.cells)),
                tail: rest.tail,
            },
            other => Self::new(cells, Some(other)),
        }
    }
}

impl<'a> PathValue<'a> {
    fn is_codepoint(&self, point: u8) -> bool {
        matches!(self, Self::Codepoint(value) if *value == i64::from(point))
    }

    fn is_separator(&self) -> bool {
        self.is_codepoint(b'/') || (cfg!(windows) && self.is_codepoint(b'\\'))
    }

    fn to_path_binary(
        self,
        replay: impl FnOnce() -> Result<Self, RuntimeError>,
    ) -> Result<Binary, RuntimeError> {
        match self {
            Self::Binary(value) => Ok(value.clone()),
            Self::OwnedBinary(value) => Ok(value),
            Self::List(list) => match path_encode_list(list) {
                Ok(binary) => Ok(binary),
                Err(PathListError::Conversion(error)) => Err(error),
                Err(PathListError::InvalidTerm) => Err(path_invalid_chardata(replay()?)),
            },
            _ => Err(RuntimeError::FunctionClause("IO.chardata_to_string/1")),
        }
    }
}

enum PathListError {
    Conversion(RuntimeError),
    InvalidTerm,
}

fn path_encode_list(list: PathList<'_>) -> Result<Binary, PathListError> {
    let mut bytes = ChardataBytes::default();
    let mut levels = vec![list];
    while let Some(level) = levels.last_mut() {
        let result = match level.cells.next() {
            Some(PathValue::List(list)) => {
                levels.push(list);
                Ok(())
            }
            Some(PathValue::Binary(value)) => value.append_utf8(&mut bytes),
            Some(PathValue::OwnedBinary(value)) => value.append_utf8(&mut bytes),
            Some(PathValue::Codepoint(value)) => value.append_utf8(&mut bytes),
            Some(PathValue::WideInteger(value)) => bytes
                .before_codepoint()
                .and_then(|()| Err(format!("invalid code point {value}"))),
            Some(PathValue::Other(_)) => return Err(PathListError::InvalidTerm),
            None => {
                let tail = level.tail.take();
                levels.pop();
                match tail.map(|value| *value) {
                    Some(PathValue::Binary(value)) => value.append_utf8(&mut bytes),
                    Some(_) => return Err(PathListError::InvalidTerm),
                    None => Ok(()),
                }
            }
        };
        if let Err(message) = result {
            // OTP validates the list structure before decoding. Once a
            // decoding error is known, only the remaining shape can take
            // precedence over it.
            if path_has_invalid_terms(levels) {
                return Err(PathListError::InvalidTerm);
            }
            return Err(PathListError::Conversion(bytes.into_unicode_error(message)));
        }
    }
    bytes.into_binary().map_err(PathListError::Conversion)
}

fn path_has_invalid_terms(mut levels: Vec<PathList<'_>>) -> bool {
    while let Some(level) = levels.last_mut() {
        match level.cells.next() {
            Some(PathValue::Other(_)) => return true,
            Some(PathValue::List(list)) => levels.push(list),
            Some(_) => {}
            None => {
                if let Some(tail) = &level.tail
                    && !matches!(tail.as_ref(), PathValue::Binary(_))
                {
                    return true;
                }
                levels.pop();
            }
        }
    }
    false
}

fn path_invalid_chardata(value: PathValue<'_>) -> RuntimeError {
    let modes = InspectModes {
        charlists: InspectCharlists::AsLists,
        ..InspectModes::default()
    };
    let mut out = ValueInspection::new(
        DEFAULT_INSPECT_LIMIT,
        DEFAULT_INSPECT_PRINTABLE_LIMIT,
        None,
        modes,
        &[],
        "",
        None,
    );
    path_inspect(&mut out, value, false);
    let mut message = LIST_TO_STRING_ARGUMENT.as_bytes().to_vec();
    message.push(b'\n');
    message.extend(out.finish());
    message.push(b'\n');
    RuntimeError::ExplicitArgument(message)
}

fn path_inspect(out: &mut ValueInspection, value: PathValue<'_>, keyword: bool) {
    use std::io::Write as _;
    match value {
        PathValue::Binary(value) => out.byte_string(value.as_bytes()),
        PathValue::OwnedBinary(value) => out.byte_string(value.as_bytes()),
        PathValue::Codepoint(value) => write!(out.text, "{value}").unwrap(),
        PathValue::WideInteger(value) => write!(out.text, "{value}").unwrap(),
        PathValue::List(list) => path_inspect_list(out, list),
        PathValue::Other(value) => (value.render)(out, keyword),
    }
}

fn path_keyword(value: &PathValue<'_>) -> bool {
    matches!(value, PathValue::Other(value) if value.keyword)
}

fn path_inspect_list(out: &mut ValueInspection, mut list: PathList<'_>) {
    let preview: Vec<_> = list.cells.by_ref().take(out.remaining + 1).collect();
    if let Some(tail) = list.tail {
        let length = preview.len();
        let mut cells = preview.into_iter();
        out.cons(
            length,
            |out, _| path_inspect(out, cells.next().expect("captured list cell"), false),
            |out| path_inspect(out, *tail, false),
        );
        return;
    }
    let keywords = !preview.is_empty()
        && preview.iter().all(path_keyword)
        && list.cells.all(|value| path_keyword(&value));
    let style = if keywords {
        SectionStyle::Keywords
    } else {
        SectionStyle::List
    };
    out.sequence("[", "]", style, preview.into_iter(), |out, value| {
        path_inspect(out, value, keywords)
    });
}

struct PathCursor<'a> {
    pending: Vec<Box<dyn Iterator<Item = PathValue<'a>> + 'a>>,
    tail: Option<Box<PathValue<'a>>>,
}

impl<'a> PathCursor<'a> {
    fn new(list: PathList<'a>) -> Self {
        Self {
            pending: vec![list.cells],
            tail: list.tail,
        }
    }

    // Only list cells examined by the classifier are spliced into the path.
    // Binaries inside the list stay single cells, including empty binaries.
    fn unfold(&mut self) -> Result<Option<PathValue<'a>>, RuntimeError> {
        loop {
            match self.next() {
                Some(PathValue::List(list)) if list.tail.is_none() => self.pending.push(list.cells),
                Some(PathValue::List(_)) => return Err(RuntimeError::BifArgument("")),
                cell => return Ok(cell),
            }
        }
    }

    fn remainder(mut self, retained: impl Iterator<Item = PathValue<'a>> + 'a) -> PathValue<'a> {
        let tail = self.tail.take().map(|value| *value);
        let mut cells = retained.chain(self).peekable();
        if cells.peek().is_none() {
            return tail.unwrap_or(PathValue::OwnedBinary(Binary::Literal(b"")));
        }
        PathValue::List(PathList::new(cells, tail))
    }
}

impl<'a> Iterator for PathCursor<'a> {
    type Item = PathValue<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        while let Some(cells) = self.pending.last_mut() {
            if let Some(cell) = cells.next() {
                return Some(cell);
            }
            self.pending.pop();
        }
        None
    }
}

struct PathPrefix<'a> {
    kind: &'static str,
    remainder: PathValue<'a>,
}

fn path_list_prefix(list: PathList<'_>) -> Result<PathPrefix<'_>, RuntimeError> {
    let mut cursor = PathCursor::new(list);
    let first = cursor.unfold()?;
    let Some(first) = first else {
        let tail = cursor.remainder(std::iter::empty());
        return match tail {
            PathValue::Binary(bytes) => Ok(PathPrefix {
                kind: filename_prefix(bytes.as_bytes()).0,
                remainder: PathValue::OwnedBinary(filename_relative(bytes.clone())),
            }),
            remainder => Ok(PathPrefix {
                kind: "relative",
                remainder,
            }),
        };
    };
    if !cfg!(windows) {
        if first.is_separator() {
            let next = cursor.next();
            let remainder = if next.is_none() && cursor.tail.is_none() {
                PathValue::OwnedBinary(Binary::Literal(b"."))
            } else {
                cursor.remainder(next.into_iter())
            };
            return Ok(PathPrefix {
                kind: "absolute",
                remainder,
            });
        }
        return Ok(PathPrefix {
            kind: "relative",
            remainder: cursor.remainder(std::iter::once(first)),
        });
    }

    let second = cursor.unfold()?;
    if first.is_separator() {
        if second.as_ref().is_some_and(PathValue::is_separator) {
            return Ok(PathPrefix {
                kind: "absolute",
                remainder: cursor.remainder(std::iter::empty()),
            });
        }
        return Ok(PathPrefix {
            kind: "volumerelative",
            remainder: cursor.remainder(second.into_iter()),
        });
    }
    let third = if second.is_some() {
        cursor.unfold()?
    } else {
        None
    };
    if second.as_ref().is_some_and(|cell| cell.is_codepoint(b':')) {
        if third.as_ref().is_some_and(PathValue::is_separator) {
            return Ok(PathPrefix {
                kind: "absolute",
                remainder: cursor.remainder(std::iter::empty()),
            });
        }
        return Ok(PathPrefix {
            kind: "volumerelative",
            remainder: cursor.remainder(third.into_iter()),
        });
    }
    Ok(PathPrefix {
        kind: "relative",
        remainder: cursor.remainder(std::iter::once(first).chain(second).chain(third)),
    })
}

fn path_type_chardata(value: PathValue<'_>) -> Result<&'static str, RuntimeError> {
    match value {
        PathValue::Binary(bytes) => Ok(filename_prefix(bytes.as_bytes()).0),
        PathValue::List(list) => Ok(path_list_prefix(list)?.kind),
        _ => Err(RuntimeError::FunctionClause("Path.type/1")),
    }
}

fn path_relative_value(value: PathValue<'_>) -> Result<PathValue<'_>, RuntimeError> {
    match value {
        PathValue::Binary(bytes) => Ok(PathValue::OwnedBinary(filename_relative(bytes.clone()))),
        PathValue::List(list) => Ok(path_list_prefix(list)?.remainder),
        _ => Err(RuntimeError::FunctionClause("IO.chardata_to_string/1")),
    }
}

fn path_relative_chardata<'a>(project: impl Fn() -> PathValue<'a>) -> Result<Binary, RuntimeError> {
    path_relative_value(project())?.to_path_binary(|| path_relative_value(project()))
}

fn path_chardata_binary<'a>(project: impl Fn() -> PathValue<'a>) -> Result<Binary, RuntimeError> {
    project().to_path_binary(|| Ok(project()))
}

fn path_join_chardata<'a, 'b>(
    left: impl Fn() -> PathValue<'a>,
    right: impl Fn() -> PathValue<'b>,
) -> Result<Binary, RuntimeError> {
    let left = path_chardata_binary(left)?;
    path_join_chardata_right(left, right(), || Ok(right()))
}

fn path_join_chardata_right<'a>(
    left: Binary,
    right: PathValue<'a>,
    replay: impl FnOnce() -> Result<PathValue<'a>, RuntimeError>,
) -> Result<Binary, RuntimeError> {
    if let PathValue::Binary(bytes) = right {
        return Ok(path_join(left, bytes.clone()));
    }
    let relative = path_relative_value(right)?.to_path_binary(|| path_relative_value(replay()?))?;
    Ok(path_join_relative(left, relative))
}

fn path_join_parts(parts: PathValue<'_>) -> Result<PathList<'_>, RuntimeError> {
    let error = RuntimeError::FunctionClause("Path.join/1");
    let PathValue::List(parts) = parts else {
        return Err(error);
    };
    if parts.tail.is_some() {
        return Err(error);
    }
    Ok(parts)
}

fn path_join_chardata_many<'a>(
    project: impl Fn() -> PathValue<'a>,
) -> Result<Binary, RuntimeError> {
    let mut cells = path_join_parts(project())?.cells;
    let replay = |index| {
        path_join_parts(project())?
            .cells
            .nth(index)
            .ok_or(RuntimeError::FunctionClause("Path.join/1"))
    };
    let first = cells
        .next()
        .ok_or(RuntimeError::FunctionClause("Path.join/1"))?;
    let mut left = first.to_path_binary(|| replay(0))?;
    for (index, right) in cells.enumerate() {
        left = path_join_chardata_right(left, right, || replay(index + 1))?;
    }
    Ok(left)
}
