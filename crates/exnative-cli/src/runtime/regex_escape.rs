fn regex_escape(value: Binary) -> Binary {
    match escape_regex_bytes(value.as_bytes()) {
        Some(escaped) => Binary::from_buffer(escaped),
        None => value,
    }
}
