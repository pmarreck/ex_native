fn first_codepoint_length(bytes: &[u8]) -> Option<usize> {
    let width = match *bytes.first()? {
        0xc2..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf4 => 4,
        _ => return Some(1),
    };
    Some(
        if bytes
            .get(..width)
            .is_some_and(|prefix| std::str::from_utf8(prefix).is_ok())
        {
            width
        } else {
            1
        },
    )
}

fn split_codepoints(input: &Binary) -> Vec<Binary> {
    let bytes = input.as_bytes();
    let mut offset = 0;
    let mut result = Vec::new();
    while let Some(width) = first_codepoint_length(&bytes[offset..]) {
        result.push(input.byte_slice(offset, width));
        offset += width;
    }
    result
}
