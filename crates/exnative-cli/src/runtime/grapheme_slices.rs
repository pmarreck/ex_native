fn split_graphemes(input: &Binary) -> Result<Vec<Binary>, RuntimeError> {
    let mut offset = 0;
    checked_graphemes(input.as_bytes())
        .map(|grapheme| {
            let grapheme = grapheme?;
            let piece = input.byte_slice(offset, grapheme.len());
            offset += grapheme.len();
            Ok(piece)
        })
        .collect()
}

fn first_grapheme_length(bytes: &[u8]) -> Result<Option<usize>, RuntimeError> {
    checked_graphemes(bytes)
        .next()
        .transpose()
        .map(|part| part.map(<[u8]>::len))
}

fn reverse_graphemes(input: &Binary) -> Result<Binary, RuntimeError> {
    let bytes = input.as_bytes();
    let mut result = Vec::with_capacity(bytes.len());
    let mut run = 0;
    for cluster in checked_graphemes(bytes) {
        let cluster = cluster?;
        if let [byte] = cluster
            && !byte.is_ascii()
        {
            // An invalid byte stays in place between the two reversed runs.
            result[run..].reverse();
            result.push(*byte);
            run = result.len();
        } else {
            result.extend(cluster.iter().rev());
        }
    }
    result[run..].reverse();
    Ok(Binary::from_buffer(result))
}
