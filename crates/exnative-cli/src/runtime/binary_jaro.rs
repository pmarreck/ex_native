enum JaroError {
    Grapheme,
    Malformed(Binary),
}

fn jaro_graphemes(text: &Binary) -> Result<Vec<&[u8]>, JaroError> {
    let bytes = text.as_bytes();
    let mut remaining = bytes;
    let mut clusters = Vec::new();
    loop {
        match binary_grapheme(remaining) {
            RawGrapheme::Empty => return Ok(clusters),
            RawGrapheme::BadArgument => return Err(JaroError::Grapheme),
            RawGrapheme::Invalid => {
                let offset = bytes.len() - remaining.len();
                return Err(JaroError::Malformed(
                    text.byte_slice(offset, remaining.len()),
                ));
            }
            RawGrapheme::Cluster { width, .. } => {
                let (cluster, rest) = remaining.split_at(width);
                clusters.push(cluster);
                remaining = rest;
            }
        }
    }
}

fn binary_jaro_similarity(left: &Binary, right: &Binary, public: bool) -> Result<f64, JaroError> {
    if public {
        if left.as_bytes() == right.as_bytes() {
            return Ok(1.0);
        }
        if left.as_bytes().is_empty() || right.as_bytes().is_empty() {
            return Ok(0.0);
        }
    }
    Ok(jaro_similarity(
        &jaro_graphemes(left)?,
        &jaro_graphemes(right)?,
    ))
}
