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
