// KeyError.blame/2, which Elixir's top-level error report applies through
// Exception.blame/3 before formatting the banner, so the hint appears there
// but not in a rescued exception's message. For a missing atom key in a
// term whose keys are all atoms, it suggests up to five keys whose Jaro
// similarity to the missing key is at least 0.77.
impl RuntimeError {
    fn blame_hint(&self) -> String {
        match self {
            Self::MapKey {
                key,
                keys: Some(keys),
                ..
            } => key_error_hint(key, keys),
            Self::KeyStruct(error) => error.blame_hint(),
            Self::Source(failure) => failure.cause.blame_hint(),
            _ => String::new(),
        }
    }
}

// The available keys come in the term's order. Elixir stably sorts the
// suggestions by similarity, keeps five, and stably sorts those by key; the
// same results come from stable insertion into at most five slots.
fn key_error_hint(missing: &str, available: &[&'static str]) -> String {
    let mut best: Vec<(f64, &str)> = Vec::with_capacity(6);
    for &key in available {
        let distance = jaro_distance(missing, key);
        if distance >= 0.77 {
            let at = best.iter().position(|&(known, _)| known < distance).unwrap_or(best.len());
            best.insert(at, (distance, key));
            best.truncate(5);
        }
    }
    if best.is_empty() {
        return String::new();
    }
    // Atoms order by their text, codepoint by codepoint, which is the byte
    // order of their UTF-8 names.
    let mut suggestions: Vec<&str> = Vec::with_capacity(best.len());
    for (_, key) in best {
        let at = suggestions
            .iter()
            .position(|known| known.as_bytes() > key.as_bytes())
            .unwrap_or(suggestions.len());
        suggestions.insert(at, key);
    }
    let mut hint = String::from("\nDid you mean:\n\n");
    for key in suggestions {
        hint.push_str("    * ");
        hint.push_str(&inspect_atom(key));
        hint.push('\n');
    }
    hint
}

// String.jaro_distance/2, which delegates to OTP's string:jaro_similarity/2
// after its equal and empty cases.
fn jaro_distance(left: &str, right: &str) -> f64 {
    if left == right {
        1.0
    } else if left.is_empty() || right.is_empty() {
        0.0
    } else {
        jaro_similarity(&hint_graphemes(left), &hint_graphemes(right))
    }
}

// string:jaro_similarity/2 over grapheme clusters. Each cluster of the left
// string looks for an unused equal cluster of the right string strictly
// inside a window that starts at (-distance, distance) and moves one place
// per left cluster; OTP drops indices it skips, which the window has
// already passed.
fn jaro_similarity(left: &[&[u8]], right: &[&[u8]]) -> f64 {
    let (left_len, right_len) = (left.len(), right.len());
    if left_len == 0 || right_len == 0 {
        return if left_len == right_len { 1.0 } else { 0.0 };
    }
    let mut positions: Vec<(&[u8], std::collections::VecDeque<usize>)> = Vec::new();
    for (index, &cluster) in right.iter().enumerate() {
        match positions.iter_mut().find(|(known, _)| *known == cluster) {
            Some((_, indices)) => indices.push_back(index),
            None => positions.push((cluster, std::collections::VecDeque::from([index]))),
        }
    }
    let distance = std::cmp::max(1, std::cmp::max(left_len, right_len) / 2) as isize;
    let (mut min, mut max) = (-distance, distance);
    let mut left_matches = Vec::new();
    let mut right_matches: Vec<Option<&[u8]>> = vec![None; right_len];
    for &cluster in left {
        if let Some((_, indices)) = positions.iter_mut().find(|(known, _)| *known == cluster) {
            let mut found = None;
            for (offset, &index) in indices.iter().enumerate() {
                let signed = index as isize;
                if min < signed && signed < max {
                    found = Some(offset);
                    break;
                }
                if signed >= max {
                    break;
                }
            }
            if let Some(offset) = found {
                let index = indices[offset];
                indices.drain(..=offset);
                left_matches.push(cluster);
                right_matches[index] = Some(cluster);
            }
        }
        min += 1;
        max += 1;
    }
    if left_matches.is_empty() {
        return 0.0;
    }
    // OTP pairs the matches of each side in position order.
    let transpositions = left_matches
        .iter()
        .zip(right_matches.iter().flatten())
        .filter(|(left, right)| left != right)
        .count();
    let (matches, transpositions) = (left_matches.len() as f64, transpositions as f64);
    (matches / left_len as f64 + matches / right_len as f64 + (matches - transpositions / 2.0) / matches) / 3.0
}

// Grapheme clusters of an atom name. An ASCII name's clusters are its bytes,
// except that "\r\n" is one cluster.
fn hint_graphemes(name: &str) -> Vec<&[u8]> {
    let bytes = name.as_bytes();
    if !bytes.is_ascii() {
        /*exn:unicode atom graphemes*/
    }
    let mut clusters = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let width = if bytes[index..].starts_with(b"\r\n") { 2 } else { 1 };
        clusters.push(&bytes[index..index + width]);
        index += width;
    }
    clusters
}

impl KeyStructError {
    fn blame_hint(&self) -> String {
        match (&self.message, self.key_atom, &self.keys) {
            (None, Some(key), Some(keys)) => key_error_hint(key, keys),
            _ => String::new(),
        }
    }
}
