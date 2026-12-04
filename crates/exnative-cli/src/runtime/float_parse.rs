fn decimal_digits(bytes: &[u8], start: usize) -> usize {
    start
        + bytes[start..]
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count()
}

fn decimal_sign(bytes: &[u8]) -> usize {
    usize::from(matches!(bytes.first(), Some(b'+' | b'-')))
}

fn decimal_exponent(bytes: &[u8], end: usize) -> usize {
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let exponent = end + 1;
        let digits = exponent + decimal_sign(&bytes[exponent..]);
        let consumed = decimal_digits(bytes, digits);
        if consumed > digits {
            return consumed;
        }
    }
    end
}

fn finite_decimal(bytes: &[u8]) -> Option<Float> {
    let value: f64 = std::str::from_utf8(bytes).ok()?.parse().ok()?;
    value.is_finite().then_some(Float(value.to_bits()))
}

fn parse_float(bytes: &[u8]) -> Option<(Float, usize)> {
    let start = decimal_sign(bytes);
    let mut end = decimal_digits(bytes, start);
    if end == start {
        return None;
    }
    if bytes.get(end) == Some(&b'.') && bytes.get(end + 1).is_some_and(u8::is_ascii_digit) {
        end = decimal_digits(bytes, end + 1);
    }
    let end = decimal_exponent(bytes, end);
    Some((finite_decimal(&bytes[..end])?, end))
}

fn parse_strict_float(bytes: &[u8]) -> Option<Float> {
    // The pinned BIFs treat a zero byte as the end of the text. Callers
    // converting a charlist validate every list element before parsing.
    let text = bytes.split(|&byte| byte == 0).next()?;
    let start = decimal_sign(text);
    let point = decimal_digits(text, start);
    let separator = *text.get(point)?;
    if point == start || !matches!(separator, b'.' | b',') {
        return None;
    }
    let fraction = point + 1;
    let end = decimal_digits(text, fraction);
    if end == fraction || decimal_exponent(text, end) != text.len() {
        return None;
    }
    if separator == b',' {
        let mut normal = text.to_vec();
        normal[point] = b'.';
        finite_decimal(&normal)
    } else {
        finite_decimal(text)
    }
}
