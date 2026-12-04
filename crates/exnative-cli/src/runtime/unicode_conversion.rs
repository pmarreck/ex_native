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

fn utf8_to_latin1(value: Binary) -> (Binary, Option<(&'static str, Binary)>) {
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
