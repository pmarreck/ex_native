fn split_pattern(
    source: &Binary,
    pattern: &Binary,
    parts: Option<usize>,
    trim: bool,
) -> List<Binary> {
    let input = source.as_bytes();
    let delimiter = pattern.as_bytes();
    debug_assert!(!delimiter.is_empty());
    if let [byte] = delimiter {
        let matches = input
            .iter()
            .enumerate()
            .filter_map(|(index, candidate)| (candidate == byte).then_some(index..index + 1));
        return split_positions(source, matches, parts, trim);
    }
    if delimiter.len() > input.len() {
        return split_positions(source, std::iter::empty(), parts, trim);
    }

    // Retain the length of each reusable prefix when a byte does not match.
    let mut prefixes = vec![0; delimiter.len()];
    let mut matched = 0;
    for index in 1..delimiter.len() {
        while matched > 0 && delimiter[index] != delimiter[matched] {
            matched = prefixes[matched - 1];
        }
        if delimiter[index] == delimiter[matched] {
            matched += 1;
        }
        prefixes[index] = matched;
    }
    matched = 0;
    let matches = input.iter().enumerate().filter_map(|(index, &byte)| {
        while matched > 0 && byte != delimiter[matched] {
            matched = prefixes[matched - 1];
        }
        if byte == delimiter[matched] {
            matched += 1;
        }
        if matched == delimiter.len() {
            matched = 0;
            Some(index + 1 - delimiter.len()..index + 1)
        } else {
            None
        }
    });
    split_positions(source, matches, parts, trim)
}

fn split_positions(
    source: &Binary,
    mut matches: impl Iterator<Item = std::ops::Range<usize>>,
    parts: Option<usize>,
    trim: bool,
) -> List<Binary> {
    let mut result = Vec::new();
    let mut start = 0;
    while parts.is_none_or(|parts| result.len() + 1 < parts) {
        let Some(found) = matches.next() else {
            break;
        };
        if !trim || start < found.start {
            result.push(source.byte_slice(start, found.start - start));
        }
        start = found.end;
    }
    let end = source.byte_length();
    if !trim || start < end {
        let rest = if start == 0 {
            source.clone()
        } else {
            source.byte_slice(start, end - start)
        };
        result.push(rest);
    }
    List::from_values(result.into_iter())
}
