impl Binary {
    fn byte_slice(&self, offset: usize, len: usize) -> Self {
        let (source, start) = match self {
            Self::Literal(bytes) => return Self::Literal(&bytes[offset..offset + len]),
            Self::Owned(_) => (self.clone(), offset * 8),
            Self::Slice(slice) => (slice.source.clone(), slice.start + offset * 8),
        };
        Self::Slice(std::rc::Rc::new(BinarySlice {
            source,
            start,
            len,
            packed: std::cell::OnceCell::new(),
        }))
    }
}

fn split_graphemes(input: &Binary) -> Vec<Binary> {
    let mut offset = 0;
    graphemes(input.as_bytes())
        .map(|grapheme| {
            let piece = input.byte_slice(offset, grapheme.len());
            offset += grapheme.len();
            piece
        })
        .collect()
}

fn first_grapheme_length(bytes: &[u8]) -> Option<usize> {
    use unicode_segmentation::UnicodeSegmentation;

    if bytes.is_empty() {
        return None;
    }
    // Expand the prefix only while the first cluster could still continue.
    let mut limit = bytes.len().min(64);
    loop {
        let prefix = &bytes[..limit];
        let (text, complete) = match std::str::from_utf8(prefix) {
            Ok(text) => (text, limit == bytes.len()),
            Err(error) => {
                let text = std::str::from_utf8(&prefix[..error.valid_up_to()])
                    .expect("validated prefix");
                (text, error.error_len().is_some() || limit == bytes.len())
            }
        };
        let Some(first) = text.graphemes(true).next() else {
            return Some(1);
        };
        if first.len() < text.len() || complete {
            return Some(first.len());
        }
        limit = limit.saturating_mul(2).min(bytes.len());
    }
}
