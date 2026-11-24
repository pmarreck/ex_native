trait AppendUtf8 {
    fn append_utf8(&self, bytes: &mut Vec<u8>) -> Result<(), String>;
}

impl AppendUtf8 for Binary {
    fn append_utf8(&self, bytes: &mut Vec<u8>) -> Result<(), String> {
        bytes.extend_from_slice(self.as_bytes());
        Ok(())
    }
}

impl AppendUtf8 for i64 {
    fn append_utf8(&self, bytes: &mut Vec<u8>) -> Result<(), String> {
        let character = u32::try_from(*self).ok().and_then(char::from_u32)
            .ok_or_else(|| invalid_codepoint(bytes, self))?;
        let mut encoded = [0; 4];
        bytes.extend_from_slice(character.encode_utf8(&mut encoded).as_bytes());
        Ok(())
    }
}

impl AppendUtf8 for () {
    fn append_utf8(&self, _bytes: &mut Vec<u8>) -> Result<(), String> {
        Ok(())
    }
}

impl<T: AppendUtf8> AppendUtf8 for List<T> {
    fn append_utf8(&self, bytes: &mut Vec<u8>) -> Result<(), String> {
        for item in self.iter() {
            item.append_utf8(bytes)?;
        }
        Ok(())
    }
}

fn invalid_codepoint(bytes: &[u8], value: &impl std::fmt::Display) -> String {
    match validate_text(bytes) {
        Err(earlier) => earlier,
        Ok(_) => format!("invalid code point {value}"),
    }
}

fn validate_text(bytes: &[u8]) -> Result<&str, String> {
    std::str::from_utf8(bytes).map_err(|error| {
        let failure = if error.error_len().is_none() { "incomplete" } else { "invalid" };
        let rest = &bytes[error.valid_up_to()..];
        let mut values: Vec<_> = rest.iter().take(50).map(u8::to_string).collect();
        if rest.len() > 50 {
            values.push("...".into());
        }
        format!("{failure} encoding starting at <<{}>>", values.join(", "))
    })
}

fn chardata_to_binary(value: &impl AppendUtf8, io: bool) -> Result<Binary, RuntimeError> {
    let mut bytes = Vec::new();
    value.append_utf8(&mut bytes).and_then(|()| validate_text(&bytes).map(|_| ()))
        .map_err(|message| if io { RuntimeError::InvalidChardata } else { RuntimeError::UnicodeConversion(message) })?;
    Ok(Binary::Owned(bytes.into()))
}

fn binary_to_charlist<T>(value: Binary, codepoint: impl Fn(char) -> T) -> Result<List<T>, RuntimeError> {
    let text = validate_text(value.as_bytes()).map_err(RuntimeError::UnicodeConversion)?;
    let chars: Vec<_> = text.chars().map(codepoint).collect();
    Ok(List::from_values(chars.into_iter()))
}
