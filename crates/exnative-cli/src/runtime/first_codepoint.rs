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

fn first_utf8_codepoint(bytes: &[u8]) -> Option<(u32, usize)> {
    let first = *bytes.first()?;
    if first.is_ascii() {
        return Some((u32::from(first), 1));
    }
    let width = first_codepoint_length(bytes)?;
    let text = std::str::from_utf8(&bytes[..width]).ok()?;
    Some((u32::from(text.chars().next()?), width))
}
