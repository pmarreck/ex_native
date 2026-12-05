struct Filename<'a> {
    source: &'a Binary,
    bytes: &'a [u8],
}

impl<'a> Filename<'a> {
    fn new(source: &'a Binary) -> Self {
        Self {
            source,
            bytes: source.as_bytes(),
        }
    }

    fn drive_end(&self) -> usize {
        if cfg!(windows) && matches!(self.bytes, [letter, b':', ..] if letter.is_ascii_alphabetic())
        {
            2
        } else {
            0
        }
    }

    fn basename_range(&self) -> std::ops::Range<usize> {
        let drive = self.drive_end();
        let end = self.bytes[drive..]
            .iter()
            .rposition(|&byte| !filename_separator(byte))
            .map_or(drive, |offset| drive + offset + 1);
        let start = self.bytes[drive..end]
            .iter()
            .rposition(|&byte| filename_separator(byte))
            .map_or(drive, |offset| drive + offset + 1);
        start..end
    }

    fn slice(&self, range: std::ops::Range<usize>) -> Binary {
        self.source.byte_slice(range.start, range.len())
    }

    fn normalized_prefix(&self, end: usize) -> Binary {
        if cfg!(windows) && self.bytes[..end].contains(&b'\\') {
            return Binary::from_buffer(
                self.bytes[..end]
                    .iter()
                    .map(|&byte| if byte == b'\\' { b'/' } else { byte })
                    .collect(),
            );
        }
        self.slice(0..end)
    }
}

fn filename_separator(byte: u8) -> bool {
    byte == b'/' || (cfg!(windows) && byte == b'\\')
}

fn filename_prefix(bytes: &[u8]) -> (&'static str, usize) {
    match bytes {
        [first, second, ..]
            if cfg!(windows) && filename_separator(*first) && filename_separator(*second) =>
        {
            ("absolute", 2)
        }
        [first, ..] if filename_separator(*first) => (
            if cfg!(windows) {
                "volumerelative"
            } else {
                "absolute"
            },
            1,
        ),
        [_, b':', third, ..] if cfg!(windows) && filename_separator(*third) => ("absolute", 3),
        [_, b':', ..] if cfg!(windows) => ("volumerelative", 2),
        _ => ("relative", 0),
    }
}

fn filename_type(source: Binary) -> &'static str {
    filename_prefix(source.as_bytes()).0
}

fn filename_relative(source: Binary) -> Binary {
    let bytes = source.as_bytes();
    if !cfg!(windows) && bytes == b"/" {
        return Binary::Literal(b".");
    }
    let (_, prefix) = filename_prefix(bytes);
    source.byte_slice(prefix, bytes.len() - prefix)
}

fn filename_join(left: Binary, right: Binary) -> Binary {
    Binary::from_buffer(filename_join_bytes(left.as_bytes(), right.as_bytes()))
}

fn filename_join_bytes(left: &[u8], right: &[u8]) -> Vec<u8> {
    let (first, second) = if filename_prefix(right).0 == "relative" {
        (left, right)
    } else {
        (right, &[][..])
    };
    let mut result = Vec::with_capacity(first.len() + second.len() + 1);
    let first = if cfg!(windows) {
        match first {
            [drive, b':', rest @ ..] if drive.is_ascii_alphabetic() => {
                result.extend([drive.to_ascii_lowercase(), b':']);
                rest
            }
            [b'/', b'/', rest @ ..] | [b'\\', b'\\' | b'/', rest @ ..] => {
                result.extend(b"//");
                rest
            }
            _ => first,
        }
    } else {
        first
    };
    append_filename_bytes(&mut result, first);
    if !second.is_empty() {
        if result.ends_with(b"/.") {
            result.pop();
        } else if !result.ends_with(b"/") && !(cfg!(windows) && result.ends_with(b":")) {
            result.push(b'/');
        }
        append_filename_bytes(&mut result, second);
    }
    if result.ends_with(b"/")
        && result != b"/"
        && !(cfg!(windows) && (result == b"//" || matches!(result.as_slice(), [_, b':', b'/'])))
    {
        result.pop();
    }
    result
}

fn append_filename_bytes(result: &mut Vec<u8>, path: &[u8]) {
    for &byte in path {
        if filename_separator(byte) {
            if result.ends_with(b"/.") {
                result.pop();
            } else if !result.ends_with(b"/") {
                result.push(b'/');
            }
        } else {
            result.push(byte);
        }
    }
}

fn path_trim_separator(path: &[u8]) -> &[u8] {
    if path != b"/" && path.last().copied().is_some_and(filename_separator) {
        &path[..path.len() - 1]
    } else {
        path
    }
}

fn path_join(left: Binary, right: Binary) -> Binary {
    if right.as_bytes() == b"/" {
        return left.byte_slice(
            0,
            path_trim_separator(path_trim_separator(left.as_bytes())).len(),
        );
    }
    path_join_relative(left, filename_relative(right))
}

fn path_join_relative(left: Binary, right: Binary) -> Binary {
    if left.as_bytes().is_empty() {
        return right.byte_slice(0, path_trim_separator(right.as_bytes()).len());
    }
    let root = left.as_bytes() == b"/";
    let left = path_trim_separator(left.as_bytes());
    let mut result = Vec::with_capacity(left.len() + right.byte_length() + 1);
    result.extend(left);
    if !root {
        result.push(b'/');
    }
    result.extend(right.as_bytes());
    result.truncate(path_trim_separator(&result).len());
    Binary::from_buffer(result)
}

fn filename_join_many<'a>(
    mut parts: impl Iterator<Item = &'a Binary>,
    path: bool,
) -> Option<Binary> {
    let first = parts.next()?.clone();
    if path {
        Some(parts.fold(first, |left, right| path_join(left, right.clone())))
    } else {
        let joined = parts.fold(first, |left, right| filename_join(left, right.clone()));
        Some(Binary::from_buffer(filename_join_bytes(
            joined.as_bytes(),
            b"",
        )))
    }
}

fn filename_basename(source: Binary, suffix: Option<Binary>) -> Binary {
    let path = Filename::new(&source);
    let basename = path.basename_range();
    if let Some(suffix) = suffix
        && suffix.byte_length() <= basename.len()
        && path.bytes.ends_with(suffix.as_bytes())
    {
        // The suffix test is against the full original binary. The range
        // retains the width of the basename from the end of that binary.
        let end = path.bytes.len();
        return path.slice(end - basename.len()..end - suffix.byte_length());
    }
    path.slice(basename)
}

fn filename_dirname(source: Binary) -> Binary {
    let path = Filename::new(&source);
    let drive = path.drive_end();
    let tail = &path.bytes[drive..];
    let Some(separator) = tail.iter().rposition(|&byte| filename_separator(byte)) else {
        return if drive == 0 {
            Binary::from_buffer(vec![b'.'])
        } else {
            path.slice(0..drive)
        };
    };
    let end = tail[..separator]
        .iter()
        .rposition(|&byte| !filename_separator(byte))
        .map_or(1, |offset| offset + 1);
    path.normalized_prefix(drive + end)
}

fn filename_extension(source: Binary) -> Binary {
    let path = Filename::new(&source);
    let start = path
        .bytes
        .iter()
        .rposition(|&byte| byte == b'.')
        .filter(|&dot| {
            dot != 0
                && !path.bytes[dot - 1..]
                    .iter()
                    .copied()
                    .any(filename_separator)
        })
        .unwrap_or(path.bytes.len());
    path.slice(start..path.bytes.len())
}

fn filename_rootname(source: Binary, suffix: Option<Binary>) -> Binary {
    let path = Filename::new(&source);
    if let Some(suffix) = suffix {
        if let Some(prefix) = path.bytes.strip_suffix(suffix.as_bytes())
            && !prefix.last().copied().is_some_and(filename_separator)
        {
            return path.slice(0..prefix.len());
        }
        return source;
    }

    let final_component = path
        .bytes
        .iter()
        .rposition(|&byte| filename_separator(byte));
    let end = path
        .bytes
        .iter()
        .rposition(|&byte| byte == b'.')
        .filter(|&dot| final_component.is_none_or(|separator| dot > separator + 1))
        .unwrap_or(path.bytes.len());
    path.normalized_prefix(end)
}

fn filename_split(source: Binary) -> Vec<Binary> {
    let path = Filename::new(&source);
    let drive = path.drive_end();
    let tail = &path.bytes[drive..];
    let mut pieces = Vec::new();
    let mut offset = drive;
    if drive != 0 {
        let mut root = vec![path.bytes[0].to_ascii_lowercase(), b':'];
        if tail.first().copied().is_some_and(filename_separator) {
            root.push(b'/');
            offset += 1;
        }
        pieces.push(Binary::from_buffer(root));
    } else if let Some(&first) = tail.first()
        && filename_separator(first)
    {
        offset = if cfg!(windows) && tail.get(1) == Some(&first) {
            2
        } else {
            1
        };
        pieces.push(Binary::from_buffer(vec![b'/'; offset]));
    }

    let mut start = offset;
    for (index, &byte) in path.bytes.iter().enumerate().skip(offset) {
        if filename_separator(byte) {
            if start < index {
                pieces.push(path.slice(start..index));
            }
            start = index + 1;
        }
    }
    if start < path.bytes.len() {
        pieces.push(path.slice(start..path.bytes.len()));
    }
    pieces
}
