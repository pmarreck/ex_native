fn split_grapheme_pattern(
    source: &Binary,
    pattern: &Binary,
    parts: Option<usize>,
    trim: bool,
) -> Result<List<Binary>, RuntimeError> {
    if pattern.byte_length() != 0 {
        return Ok(split_pattern(source, pattern, parts, trim));
    }
    split_grapheme_parts(source, parts, trim, true)
}

fn split_grapheme_parts(
    source: &Binary,
    parts: Option<usize>,
    trim: bool,
    leading: bool,
) -> Result<List<Binary>, RuntimeError> {
    let malformed = std::cell::Cell::new(false);
    let boundaries =
        checked_graphemes(source.as_bytes()).scan(0, |offset, grapheme| match grapheme {
            Ok(grapheme) => {
                *offset += grapheme.len();
                Some(*offset..*offset)
            }
            Err(_) => {
                malformed.set(true);
                None
            }
        });
    let result = split_positions(
        source,
        leading.then_some(0..0).into_iter().chain(boundaries),
        parts,
        trim,
    );
    if malformed.get() {
        Err(RuntimeError::BifArgument(""))
    } else {
        Ok(result)
    }
}
