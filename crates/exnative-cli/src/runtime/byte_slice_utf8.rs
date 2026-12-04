fn byte_slice_utf8(input: Binary, (negative, offset): (bool, usize), count: usize) -> Binary {
    let bytes = input.as_bytes();
    let offset = if negative {
        bytes.len().saturating_sub(offset)
    } else {
        offset.min(bytes.len())
    };
    let continuation = |byte: u8| (0x80..=0xbf).contains(&byte);
    let skipped = bytes[offset..]
        .iter()
        .take_while(|&&byte| continuation(byte))
        .count();
    let start = offset + skipped;
    let end = start.saturating_add(count).min(bytes.len());
    let slice = &bytes[start..end];
    let trailing = slice
        .iter()
        .rev()
        .take_while(|&&byte| continuation(byte))
        .count();
    let Some(lead) = slice.len().checked_sub(trailing + 1) else {
        return Binary::Literal(&[]);
    };
    let width = utf8_sequence_width(slice[lead]);
    let length = match width {
        1 => lead + 1,
        width if width == trailing + 1 => slice.len(),
        _ => lead,
    };
    input.byte_slice(start, length)
}
