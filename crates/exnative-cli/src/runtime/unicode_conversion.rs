fn unicode_binary_prefix(value: Binary) -> (Binary, Option<(&'static str, Binary)>) {
    match utf8_prefix(value.as_bytes()) {
        Ok(_) => (value, None),
        Err(failure) => {
            let prefix = value.byte_slice(0, failure.offset);
            let rest = value.byte_slice(failure.offset, value.byte_length() - failure.offset);
            (prefix, Some((failure.tag(), rest)))
        }
    }
}

fn unicode_binary_charlist<T>(
    value: Binary,
    codepoint: impl Fn(char) -> T,
) -> (List<T>, Option<(&'static str, Binary)>) {
    let bytes = value.as_bytes();
    let (prefix, remainder) = match utf8_prefix(bytes) {
        Ok(text) => (text, None),
        Err(failure) => {
            let text =
                std::str::from_utf8(&bytes[..failure.offset]).expect("validated UTF-8 prefix");
            let rest = value.byte_slice(failure.offset, bytes.len() - failure.offset);
            (text, Some((failure.tag(), rest)))
        }
    };
    let list = List::from_values(
        prefix
            .chars()
            .map(codepoint)
            .collect::<Vec<_>>()
            .into_iter(),
    );
    (list, remainder)
}

fn latin1_to_charlist<T>(value: Binary, codepoint: impl Fn(char) -> T) -> List<T> {
    List::from_values(
        value
            .as_bytes()
            .iter()
            .map(|&byte| codepoint(char::from(byte))),
    )
}

fn latin1_to_utf8(value: Binary) -> Binary {
    if value.as_bytes().is_ascii() {
        return value;
    }
    let text: String = value
        .as_bytes()
        .iter()
        .map(|&byte| char::from(byte))
        .collect();
    Binary::from_buffer(text.into_bytes())
}

enum Latin1BinaryRemainder {
    Binary(Binary),
    Chunks(List<Binary>),
}

const LATIN1_CHUNK_BYTES: usize = 8192;

fn utf8_to_latin1(value: Binary) -> (Binary, Option<(&'static str, Latin1BinaryRemainder)>) {
    if value.byte_length() <= LATIN1_CHUNK_BYTES {
        let (prefix, failure) = utf8_to_latin1_fragment(value);
        return (
            prefix,
            failure.map(|(kind, rest)| (kind, Latin1BinaryRemainder::Binary(rest))),
        );
    }
    if value.as_bytes().is_ascii() {
        return (value, None);
    }

    let mut conversion = Latin1Output::default();
    let failure = conversion
        .append_utf8(&value)
        .map(|rest| ("error", rest))
        .or_else(|| {
            conversion
                .take_pending()
                .map(|rest| ("incomplete", Latin1BinaryRemainder::Binary(rest)))
        });
    (Binary::from_buffer(conversion.bytes), failure)
}

#[derive(Default)]
struct Latin1Output {
    bytes: Vec<u8>,
    pending: Vec<u8>,
}

impl Latin1Output {
    fn take_pending(&mut self) -> Option<Binary> {
        (!self.pending.is_empty()).then(|| Binary::from_buffer(std::mem::take(&mut self.pending)))
    }

    fn append_utf8(&mut self, source: &Binary) -> Option<Latin1BinaryRemainder> {
        let length = source.byte_length();
        let mut start = 0;
        let mut split = false;
        loop {
            if !self.pending.is_empty() {
                let missing = utf8_sequence_width(self.pending[0]) - self.pending.len();
                let fill = missing.min(length - start);
                self.pending
                    .extend_from_slice(&source.as_bytes()[start..start + fill]);
                if fill < missing {
                    return None;
                }
                start += fill;
                let joined = Binary::from_buffer(std::mem::take(&mut self.pending));
                let (prefix, failure) = utf8_to_latin1_fragment(joined);
                self.bytes.extend_from_slice(prefix.as_bytes());
                if let Some((_, rest)) = failure {
                    // Completion creates a tail item even when it is empty.
                    let tail = source.byte_slice(start, length - start);
                    return Some(Latin1BinaryRemainder::Chunks(List::from_array([
                        rest, tail,
                    ])));
                }
                split = true;
            }
            if start == length {
                return None;
            }

            let end = start + LATIN1_CHUNK_BYTES.min(length - start);
            split |= end < length;
            let (prefix, failure) = utf8_to_latin1_fragment(source.byte_slice(start, end - start));
            self.bytes.extend_from_slice(prefix.as_bytes());
            match failure {
                Some(("incomplete", rest)) => self.pending.extend_from_slice(rest.as_bytes()),
                Some((_, rest)) => {
                    return Some(if end < length {
                        let tail = source.byte_slice(end, length - end);
                        Latin1BinaryRemainder::Chunks(List::from_array([rest, tail]))
                    } else if split {
                        Latin1BinaryRemainder::Chunks(List::from_array([rest]))
                    } else {
                        Latin1BinaryRemainder::Binary(rest)
                    });
                }
                None => (),
            }
            start = end;
        }
    }
}

fn utf8_to_latin1_fragment(value: Binary) -> (Binary, Option<(&'static str, Binary)>) {
    let (valid, failure) = unicode_binary_prefix(value.clone());
    if valid.as_bytes().is_ascii() {
        return (valid, failure);
    }
    let text = std::str::from_utf8(valid.as_bytes()).expect("validated UTF-8 prefix");
    let mut bytes = Vec::with_capacity(text.len());
    for (offset, character) in text.char_indices() {
        let Ok(byte) = u8::try_from(character as u32) else {
            let rest = value.byte_slice(offset, value.byte_length() - offset);
            return (Binary::from_buffer(bytes), Some(("error", rest)));
        };
        bytes.push(byte);
    }
    (Binary::from_buffer(bytes), failure)
}

fn unicode_integer_prefix<T>(
    source: &List<T>,
    max: u32,
    scalar: impl Fn(&T) -> Option<u32>,
) -> (String, Option<List<T>>) {
    let mut text = String::with_capacity(source.len());
    for (index, value) in source.iter().enumerate() {
        let character = scalar(value)
            .filter(|&point| point <= max)
            .and_then(char::from_u32);
        let Some(character) = character else {
            return (text, source.drop_prefix(index));
        };
        text.push(character);
    }
    (text, None)
}
fn unicode_encodings(
    input: &'static str,
    output: &'static str,
) -> Result<(bool, bool), RuntimeError> {
    let mode = |encoding| match encoding {
        "latin1" => Some(true),
        "unicode" | "utf8" => Some(false),
        _ => None,
    };
    let source = mode(input);
    let destination = mode(output);
    if let (Some(source), Some(destination)) = (source, destination) {
        return Ok((source, destination));
    }

    let invalid = |encoding| !matches!(encoding, "latin1" | "unicode" | "utf8" | "utf16" | "utf32");
    match (invalid(input), invalid(output)) {
        (true, true) => Err(RuntimeError::BifArgument(
            "  * 2nd argument: not a valid encoding\n  * 3rd argument: not a valid encoding\n",
        )),
        (true, false) => Err(RuntimeError::BifArgument(
            "  * 2nd argument: not a valid encoding\n",
        )),
        (false, true) => Err(RuntimeError::BifArgument(
            "  * 3rd argument: not a valid encoding\n",
        )),
        (false, false) => Err(RuntimeError::UnsupportedUnicodeEncoding(
            if source.is_none() { input } else { output },
        )),
    }
}
