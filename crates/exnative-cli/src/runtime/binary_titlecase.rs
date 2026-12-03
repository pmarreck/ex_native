fn binary_titlecase(text: &Binary) -> Option<Binary> {
    let bytes = text.as_bytes();
    if bytes.is_empty() {
        return Some(text.clone());
    }
    let (point, width) = first_utf8_codepoint(bytes)?;
    let point = char::from_u32(point).expect("validated UTF-8 codepoint");
    let mut scalar = [0; 4];
    let Some(mapped) = titlecase_mapping(point, &mut scalar) else {
        return Some(text.clone());
    };
    let tail = &bytes[width..];
    let mut output = Vec::with_capacity(mapped.len() + tail.len());
    output.extend_from_slice(mapped.as_bytes());
    output.extend_from_slice(tail);
    Some(Binary::from_buffer(output))
}
