fn replace_prefix(source: Binary, prefix: Binary, replacement: Binary) -> Binary {
    let Some(tail) = source.as_bytes().strip_prefix(prefix.as_bytes()) else {
        return source;
    };
    if replacement.byte_length() == 0 {
        return source.byte_slice(prefix.byte_length(), tail.len());
    }
    if tail.is_empty() {
        return replacement;
    }
    let mut combined = replacement.as_bytes().to_vec();
    combined.extend_from_slice(tail);
    Binary::from_buffer(combined)
}
