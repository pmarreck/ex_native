fn parse_charlist_float(bytes: Option<Vec<u8>>) -> Result<Float, RuntimeError> {
    let invalid = || {
        RuntimeError::RaisedArgument(
            b"errors were found at the given arguments:\n\n  * 1st argument: not a textual representation of a float\n".to_vec(),
        )
    };
    let mut bytes = bytes.ok_or_else(invalid)?;
    // The float BIF interprets a zero byte as the end of the text after
    // validating that every list item can be represented as a byte.
    if let Some(terminator) = bytes.iter().position(|&byte| byte == 0) {
        bytes.truncate(terminator);
    }

    let start = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let point = start + decimal_digits(&bytes[start..]);
    if point == start || !matches!(bytes.get(point), Some(b'.' | b',')) {
        return Err(invalid());
    }
    let fraction = point + 1;
    let exponent = fraction + decimal_digits(&bytes[fraction..]);
    if fraction == exponent {
        return Err(invalid());
    }
    match &bytes[exponent..] {
        [] => {}
        [b'e' | b'E', tail @ ..] => {
            let start = usize::from(matches!(tail.first(), Some(b'+' | b'-')));
            let digits = &tail[start..];
            if digits.is_empty() || decimal_digits(digits) != digits.len() {
                return Err(invalid());
            }
        }
        _ => return Err(invalid()),
    }
    bytes[point] = b'.';
    let value = std::str::from_utf8(&bytes)
        .ok()
        .and_then(|text| text.parse::<f64>().ok())
        .filter(|value| value.is_finite())
        .ok_or_else(invalid)?;
    Ok(Float(value.to_bits()))
}

fn decimal_digits(bytes: &[u8]) -> usize {
    bytes.iter().take_while(|byte| byte.is_ascii_digit()).count()
}
