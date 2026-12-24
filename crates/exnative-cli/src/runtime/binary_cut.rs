// The parts of a binary before, between and after matches, which are in order and do not
// overlap. They share the bytes of the source.
fn binary_split_at(source: &Binary, found: &[(usize, usize)]) -> List<Binary> {
    let mut parts = Vec::with_capacity(found.len() + 1);
    let mut from = 0;
    for &(at, length) in found {
        parts.push(source.byte_slice(from, at - from));
        from = at + length;
    }
    parts.push(source.byte_slice(from, source.byte_length() - from));
    List::from_values(parts.into_iter())
}

// The binary with each match replaced.
fn binary_replace_at(source: &Binary, found: &[(usize, usize)], replacement: &[u8]) -> Binary {
    if found.is_empty() {
        return source.clone();
    }
    let bytes = source.as_bytes();
    let removed: usize = found.iter().map(|&(_, length)| length).sum();
    let added = found.len() * replacement.len();
    let mut result = Vec::with_capacity(bytes.len() - removed + added);
    let mut from = 0;
    for &(at, length) in found {
        result.extend_from_slice(&bytes[from..at]);
        result.extend_from_slice(replacement);
        from = at + length;
    }
    result.extend_from_slice(&bytes[from..]);
    Binary::from_buffer(result)
}
