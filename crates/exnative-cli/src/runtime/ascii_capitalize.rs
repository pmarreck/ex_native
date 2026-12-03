fn ascii_capitalize(text: &Binary) -> Binary {
    let mut bytes = text.as_bytes().to_vec();
    if let Some((first, tail)) = bytes.split_first_mut() {
        first.make_ascii_uppercase();
        tail.make_ascii_lowercase();
    }
    Binary::from_buffer(bytes)
}
