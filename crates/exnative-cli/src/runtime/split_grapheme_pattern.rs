fn split_grapheme_pattern(
    source: &Binary,
    pattern: &Binary,
    parts: Option<usize>,
    trim: bool,
) -> List<Binary> {
    if pattern.byte_length() != 0 {
        return split_pattern(source, pattern, parts, trim);
    }
    let boundaries = graphemes(source.as_bytes()).scan(0, |offset, grapheme| {
        *offset += grapheme.len();
        Some(*offset..*offset)
    });
    split_positions(source, std::iter::once(0..0).chain(boundaries), parts, trim)
}
