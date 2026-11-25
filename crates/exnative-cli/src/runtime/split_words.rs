fn split_words(source: &Binary) -> List<Binary> {
    let words = word_ranges(source.as_bytes())
        .map(|word| source.byte_slice(word.start, word.len()))
        .collect::<Vec<_>>();
    List::from_values(words.into_iter())
}
