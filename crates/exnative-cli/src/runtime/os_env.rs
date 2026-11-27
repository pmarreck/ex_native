// The environment variable named by these characters, as raw bytes. The
// characters must be Unicode scalar values without NUL or "=", reported in
// the order of precedence of BEAM's os:getenv/1.
fn os_environment_value(
    name: impl Iterator<Item = Option<u32>>,
) -> Result<Option<Vec<u8>>, RuntimeError> {
    let mut text = String::new();
    for point in name {
        let Some(character) = point.and_then(char::from_u32) else {
            return Err(RuntimeError::BifArgument(
                "  * 1st argument: invalid characters\n",
            ));
        };
        text.push(character);
    }
    if text.contains('\0') {
        return Err(RuntimeError::BifArgument(
            "  * 1st argument: \"\\0\" characters is not allowed in environment variable names or values\n",
        ));
    }
    if text.contains('=') {
        return Err(RuntimeError::BifArgument(
            "  * 1st argument: \"=\" characters is not allowed in environment variable names\n",
        ));
    }
    if text.is_empty() {
        return Ok(None);
    }
    Ok(std::env::var_os(&text).map(std::ffi::OsString::into_encoded_bytes))
}

// A value that is valid UTF-8 decodes to its characters and any other value
// to its bytes, as BEAM's file name decoding does.
fn os_environment_characters(bytes: &[u8]) -> Vec<u32> {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.chars().map(u32::from).collect(),
        Err(_) => bytes.iter().map(|&byte| u32::from(byte)).collect(),
    }
}
