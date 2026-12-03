fn binary_capitalize(
    text: &Binary,
    turkic: bool,
    downcase: impl FnOnce(&Binary, &[u8]) -> Binary,
) -> Result<Binary, RuntimeError> {
    let bytes = text.as_bytes();
    let (head, width, prefix) = if bytes.first() == Some(&b'i') {
        let title = if turkic { "İ" } else { "I" };
        (Binary::Literal(title.as_bytes()), 1, &bytes[..1])
    } else {
        match binary_grapheme(bytes) {
            RawGrapheme::Empty => return Ok(text.clone()),
            RawGrapheme::BadArgument => return Err(RuntimeError::BifArgument("")),
            RawGrapheme::Invalid => (text.byte_slice(0, 1), 1, &bytes[..0]),
            RawGrapheme::Cluster { width, .. } => (
                binary_titlecase(&text.byte_slice(0, width)).expect("validated grapheme prefix"),
                width,
                &bytes[..width],
            ),
        }
    };
    if width == bytes.len() {
        return Ok(head);
    }
    let tail = downcase(&text.byte_slice(width, bytes.len() - width), prefix);
    let mut result = Vec::with_capacity(head.byte_length() + tail.byte_length());
    result.extend_from_slice(head.as_bytes());
    result.extend_from_slice(tail.as_bytes());
    Ok(Binary::from_buffer(result))
}
