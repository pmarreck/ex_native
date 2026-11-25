#[derive(Debug, PartialEq, Eq)]
pub(super) enum ParseSmallError {
    InvalidText,
    Overflow,
}

pub(super) fn integer_radix(value: i64) -> Option<u32> {
    (2..=36).contains(&value).then_some(value as u32)
}

pub(super) fn digit_prefix(bytes: &[u8], radix: u32) -> Option<usize> {
    let sign = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let digits = bytes[sign..]
        .iter()
        .take_while(|&&digit| (digit as char).is_digit(radix))
        .count();
    (digits != 0).then_some(sign + digits)
}

pub(super) fn parse_small(text: &[u8], radix: u32) -> Result<i64, ParseSmallError> {
    if digit_prefix(text, radix) != Some(text.len()) {
        return Err(ParseSmallError::InvalidText);
    }
    let text = std::str::from_utf8(text).expect("validated ASCII digits");
    i64::from_str_radix(text, radix).map_err(|_| ParseSmallError::Overflow)
}
