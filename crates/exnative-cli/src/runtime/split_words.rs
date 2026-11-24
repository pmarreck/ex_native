fn word_separator_width(bytes: &[u8]) -> usize {
    // String.Break splits on Unicode White_Space except the three no-break
    // spaces. It matches encoded bytes even when the surrounding text is invalid.
    match bytes {
        [b'\t'..=b'\r' | b' ', ..] => 1,
        [0xc2, 0x85, ..] => 2,
        [0xe1, 0x9a, 0x80, ..]
        | [0xe2, 0x80, 0x80..=0x86 | 0x88..=0x8a | 0xa8 | 0xa9, ..]
        | [0xe2, 0x81, 0x9f, ..]
        | [0xe3, 0x80, 0x80, ..] => 3,
        _ => 0,
    }
}

fn split_words(source: &Binary) -> List<Binary> {
    let input = source.as_bytes();
    let mut words = Vec::new();
    let mut start = 0;
    let mut cursor = 0;
    while cursor < input.len() {
        let width = word_separator_width(&input[cursor..]);
        if width == 0 {
            cursor += 1;
            continue;
        }
        if start < cursor {
            words.push(source.byte_slice(start, cursor - start));
        }
        cursor += width;
        start = cursor;
    }
    if start < input.len() {
        words.push(source.byte_slice(start, input.len() - start));
    }
    List::from_values(words.into_iter())
}
