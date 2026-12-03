fn split_pattern_list(
    source: &Binary,
    patterns: &List<Binary>,
    parts: Option<usize>,
    trim: bool,
) -> Result<List<Binary>, RuntimeError> {
    validate_split_needles(patterns, parts.is_none() || (parts == Some(2) && !trim))?;
    Ok(split_valid_pattern_list(source, patterns, parts, trim))
}

fn validate_split_needles(patterns: &List<Binary>, direct: bool) -> Result<(), RuntimeError> {
    if patterns.iter().any(|needle| needle.byte_length() == 0) {
        return Err(RuntimeError::BifArgument(if direct {
            "  * 2nd argument: not a valid pattern\n"
        } else {
            "  * 1st argument: not a valid pattern\n"
        }));
    }
    Ok(())
}

fn split_valid_pattern_list(
    source: &Binary,
    patterns: &List<Binary>,
    parts: Option<usize>,
    trim: bool,
) -> List<Binary> {
    match patterns.len() {
        0 => return split_positions(source, std::iter::empty(), parts, trim),
        1 => {
            return split_pattern(source, patterns.iter().next().unwrap(), parts, trim);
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
    split_positions(source, matches, parts, trim)
}
