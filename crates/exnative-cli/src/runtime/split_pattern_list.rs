fn split_pattern_list(
    source: &Binary,
    patterns: &List<Binary>,
    parts: Option<usize>,
    trim: bool,
) -> Result<List<Binary>, RuntimeError> {
    if patterns.iter().any(|needle| needle.byte_length() == 0) {
        return Err(RuntimeError::BifArgument(
            if parts.is_none() || (parts == Some(2) && !trim) {
                "  * 2nd argument: not a valid pattern\n"
            } else {
                "  * 1st argument: not a valid pattern\n"
            },
        ));
    }
    match patterns.len() {
        0 => return Ok(split_positions(source, std::iter::empty(), parts, trim)),
        1 => {
            return Ok(split_pattern(
                source,
                patterns.iter().next().unwrap(),
                parts,
                trim,
            ));
        }
        _ => {}
    }
    let input = source.as_bytes();
    let mut start = 0;
    let matches = std::iter::from_fn(|| {
        for offset in start..input.len() {
            let longest = patterns
                .iter()
                .filter_map(|needle| {
                    let needle = needle.as_bytes();
                    input[offset..].starts_with(needle).then_some(needle.len())
                })
                .max();
            if let Some(length) = longest {
                start = offset + length;
                return Some(offset..start);
            }
        }
        None
    });
    Ok(split_positions(source, matches, parts, trim))
}
