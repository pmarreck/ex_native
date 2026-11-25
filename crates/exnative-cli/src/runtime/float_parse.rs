fn decimal_digits(bytes: &[u8], start: usize) -> usize {
    start
        + bytes[start..]
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count()
}

fn parse_float(bytes: &[u8]) -> Option<(Float, usize)> {
    let start = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let mut end = decimal_digits(bytes, start);
    if end == start {
        return None;
    }
    if bytes.get(end) == Some(&b'.') && bytes.get(end + 1).is_some_and(u8::is_ascii_digit) {
        end = decimal_digits(bytes, end + 1);
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let exponent = end + 1;
        let digits = exponent + usize::from(matches!(bytes.get(exponent), Some(b'+' | b'-')));
        let consumed = decimal_digits(bytes, digits);
        if consumed > digits {
            end = consumed;
        }
    }
    let value: f64 = std::str::from_utf8(&bytes[..end]).ok()?.parse().ok()?;
    value.is_finite().then_some((Float(value.to_bits()), end))
}
