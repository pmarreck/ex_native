fn split_words(source: &Binary) -> List<Binary> {
    let input = source.as_bytes();
    let mut words = Vec::new();
    let mut start = 0;
    let mut cursor = 0;
    while cursor < input.len() {
        let width = whitespace_width(&input[cursor..], false);
        if width == 0 {
            cursor += 1;
            continue;
        }
        if start < cursor {
            words.push(source.byte_slice(start, cursor - start));
        }
        cursor += width;
        start = cursor;
    }
    if start < input.len() {
        words.push(source.byte_slice(start, input.len() - start));
    }
    List::from_values(words.into_iter())
}
