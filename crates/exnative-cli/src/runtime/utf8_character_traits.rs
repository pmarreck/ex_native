fn printable_utf8(mut bytes: &[u8], mut limit: usize) -> bool {
    while limit != 0 && !bytes.is_empty() {
        let Some((point, width)) = first_utf8_codepoint(bytes) else {
            return false;
        };
        if !char::from_u32(point).is_some_and(printable_codepoint) {
            return false;
        }
        bytes = &bytes[width..];
        limit -= 1;
    }
    true
}

fn chunk_utf8(text: &Binary, printable: bool) -> Vec<Binary> {
    let mut chunks = Vec::new();
    let bytes = text.as_bytes();
    let mut start = 0;
    let mut offset = 0;
    let mut previous = None;
    while offset < bytes.len() {
        let (width, current) = match first_utf8_codepoint(&bytes[offset..]) {
            Some((point, width)) => (
                width,
                !printable || char::from_u32(point).is_some_and(printable_codepoint),
            ),
            None => (1, false),
        };
        if previous.is_some_and(|value| value != current) {
            chunks.push(text.byte_slice(start, offset - start));
            start = offset;
        }
        previous = Some(current);
        offset += width;
    }
    if start < offset {
        chunks.push(text.byte_slice(start, offset - start));
    }
    chunks
}
