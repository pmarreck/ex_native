#[derive(Debug, PartialEq, Eq)]
pub(super) enum ParseSmallError {
    InvalidText,
    Overflow,
}

pub(super) fn integer_radix(value: i64) -> Option<u32> {
    (2..=36).contains(&value).then_some(value as u32)
}

pub(super) fn parse_small(text: &[u8], radix: u32) -> Result<i64, ParseSmallError> {
    let text = std::str::from_utf8(text).map_err(|_| ParseSmallError::InvalidText)?;
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    if digits.is_empty() || !digits.bytes().all(|digit| (digit as char).is_digit(radix)) {
        return Err(ParseSmallError::InvalidText);
    }
    i64::from_str_radix(text, radix).map_err(|_| ParseSmallError::Overflow)
}
