fn trim_pattern(
    text: Binary,
    pattern: &Binary,
    leading: bool,
    trailing: bool,
) -> Result<Binary, RuntimeError> {
    let pattern = pattern.as_bytes();
    if pattern.is_empty() {
        return Err(RuntimeError::RaisedArgument(
            b"cannot use an empty string as the match to replace".to_vec(),
        ));
    }
    let bytes = text.as_bytes();
    let (mut start, mut end) = (0, bytes.len());
    if leading {
        while bytes[start..end].starts_with(pattern) {
            start += pattern.len();
        }
    }
    if trailing {
        while bytes[start..end].ends_with(pattern) {
            end -= pattern.len();
        }
    }
    if start == 0 && end == bytes.len() {
        Ok(text)
    } else {
        Ok(text.byte_slice(start, end - start))
    }
}
