fn checked_graphemes(bytes: &[u8]) -> impl Iterator<Item = Result<&[u8], RuntimeError>> {
    let mut remaining = bytes;
    std::iter::from_fn(move || {
        let width = match binary_grapheme(remaining) {
            RawGrapheme::Empty => return None,
            RawGrapheme::Invalid => 1,
            RawGrapheme::BadArgument => {
                remaining = &[];
                return Some(Err(RuntimeError::BifArgument("")));
            }
            RawGrapheme::Cluster { width, .. } => width,
        };
        let (cluster, rest) = remaining.split_at(width);
        remaining = rest;
        Some(Ok(cluster))
    })
}

fn checked_grapheme_length(bytes: &[u8]) -> Result<usize, RuntimeError> {
    if bytes.is_ascii() {
        return Ok(bytes.len() - bytes.windows(2).filter(|pair| *pair == b"\r\n").count());
    }
    checked_graphemes(bytes).try_fold(0, |length, cluster| cluster.map(|_| length + 1))
}

fn checked_grapheme_window(
    bytes: &[u8],
    (negative, index): (bool, usize),
    count: usize,
    clamp: bool,
) -> Result<Option<(usize, usize)>, RuntimeError> {
    let index = if negative {
        match checked_grapheme_length(bytes)?.checked_sub(index) {
            Some(index) => index,
            None if clamp => 0,
            None => return Ok(None),
        }
    } else {
        index
    };
    let total = |length, part: Result<&[u8], RuntimeError>| part.map(|part| length + part.len());
    let mut clusters = checked_graphemes(bytes);
    let start = clusters.by_ref().take(index).try_fold(0, total)?;
    let width = clusters.take(count).try_fold(0, total)?;
    Ok(Some((start, width)))
}
