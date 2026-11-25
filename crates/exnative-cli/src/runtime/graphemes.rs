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

fn grapheme_window(
    bytes: &[u8],
    (negative, index): (bool, usize),
    count: usize,
    clamp: bool,
) -> Option<(usize, usize)> {
    let index = if negative {
        match grapheme_length(bytes).checked_sub(index) {
            Some(index) => index,
            None if clamp => 0,
            None => return None,
        }
    } else {
        index
    };
    let mut clusters = graphemes(bytes);
    let start = clusters.by_ref().take(index).map(<[u8]>::len).sum();
    let width = clusters.take(count).map(<[u8]>::len).sum();
    Some((start, width))
}
