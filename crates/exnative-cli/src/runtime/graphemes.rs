const _: () = assert!(
    unicode_segmentation::UNICODE_VERSION.0 == 16 && unicode_segmentation::UNICODE_VERSION.1 == 0
);

fn graphemes(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    use unicode_segmentation::UnicodeSegmentation;

    bytes.utf8_chunks().flat_map(|chunk| {
        chunk
            .valid()
            .graphemes(true)
            .map(str::as_bytes)
            .chain(chunk.invalid().chunks(1))
    })
}

fn grapheme_length(bytes: &[u8]) -> usize {
    if bytes.is_ascii() {
        bytes.len() - bytes.windows(2).filter(|pair| *pair == b"\r\n").count()
    } else {
        graphemes(bytes).count()
    }
}
