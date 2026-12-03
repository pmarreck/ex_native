fn string_myers_difference(
    left: Binary,
    right: Binary,
) -> Result<List<crate::ExnShared<(&'static str, Binary)>>, RuntimeError> {
    let left_clusters = checked_graphemes(left.as_bytes()).collect::<Result<Vec<_>, _>>()?;
    let right_clusters = checked_graphemes(right.as_bytes()).collect::<Result<Vec<_>, _>>()?;
    let script = list_myers(&left_clusters, &right_clusters, |a, b| a == b);
    Ok(List::from_values(script.into_iter().map(|(kind, clusters)| {
        let mut bytes = Vec::with_capacity(clusters.iter().map(|token| token.len()).sum());
        for cluster in clusters {
            bytes.extend_from_slice(cluster);
        }
        crate::ExnShared::new((kind, Binary::from_buffer(bytes)))
    })))
}
