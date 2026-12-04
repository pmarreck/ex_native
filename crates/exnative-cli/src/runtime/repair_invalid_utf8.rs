fn repair_invalid_utf8(bytes: &[u8], replacement: &[u8]) -> Option<Vec<u8>> {
    let mut chunks = bytes.utf8_chunks();
    let first = chunks.next()?;
    if first.invalid().is_empty() {
        return None;
    }

    let mut output = Vec::with_capacity(bytes.len());
    output.extend_from_slice(first.valid().as_bytes());
    output.extend_from_slice(replacement);
    for chunk in chunks {
        output.extend_from_slice(chunk.valid().as_bytes());
        if !chunk.invalid().is_empty() {
            output.extend_from_slice(replacement);
        }
    }
    Some(output)
}
