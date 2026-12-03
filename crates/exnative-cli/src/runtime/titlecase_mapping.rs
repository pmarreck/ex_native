fn titlecase_mapping(point: char, scalar: &mut [u8; 4]) -> Option<&str> {
    if let Ok(index) = TITLECASE_SCALARS.binary_search_by_key(&point, |&(key, _)| key) {
        Some(TITLECASE_SCALARS[index].1.encode_utf8(scalar))
    } else {
        let index = TITLECASE_EXPANSIONS
            .binary_search_by_key(&point, |&(key, _)| key)
            .ok()?;
        Some(TITLECASE_EXPANSIONS[index].1)
    }
}
