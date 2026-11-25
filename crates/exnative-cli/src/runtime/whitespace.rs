fn whitespace_width(bytes: &[u8], include_nonbreaking: bool) -> usize {
    // String.Break matches the Unicode White_Space UTF-8 byte sequences.
    // Word splitting excludes the three spaces with a <noBreak> decomposition.
    match bytes {
        [b'\t'..=b'\r' | b' ', ..] => 1,
        [0xc2, 0x85, ..] => 2,
        [0xc2, 0xa0, ..] if include_nonbreaking => 2,
        [0xe2, 0x80, 0x87 | 0xaf, ..] if include_nonbreaking => 3,
        [0xe1, 0x9a, 0x80, ..]
        | [0xe2, 0x80, 0x80..=0x86 | 0x88..=0x8a | 0xa8 | 0xa9, ..]
        | [0xe2, 0x81, 0x9f, ..]
        | [0xe3, 0x80, 0x80, ..] => 3,
        _ => 0,
    }
}

fn word_ranges(input: &[u8]) -> impl Iterator<Item = std::ops::Range<usize>> {
    let mut cursor = 0;
    std::iter::from_fn(move || {
        while cursor < input.len() {
            let width = whitespace_width(&input[cursor..], false);
            if width == 0 {
                break;
            }
            cursor += width;
        }
        let start = cursor;
        while cursor < input.len() {
            let width = whitespace_width(&input[cursor..], false);
            if width != 0 {
                let end = cursor;
                cursor += width;
                return Some(start..end);
            }
            cursor += 1;
        }
        (start < cursor).then_some(start..cursor)
    })
}
