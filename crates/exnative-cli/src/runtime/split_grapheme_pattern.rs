fn split_grapheme_pattern(
    source: &Binary,
    pattern: &Binary,
    parts: Option<usize>,
    trim: bool,
) -> List<Binary> {
    if pattern.byte_length() != 0 {
        return split_pattern(source, pattern, parts, trim);
    }
    split_graphemes(source, parts, trim, true)
}

fn split_graphemes(
    source: &Binary,
    parts: Option<usize>,
    trim: bool,
    leading: bool,
) -> List<Binary> {
    let boundaries = graphemes(source.as_bytes()).scan(0, |offset, grapheme| {
        *offset += grapheme.len();
        Some(*offset..*offset)
    });
    split_positions(
        source,
        leading.then_some(0..0).into_iter().chain(boundaries),
        parts,
        trim,
    )
}
