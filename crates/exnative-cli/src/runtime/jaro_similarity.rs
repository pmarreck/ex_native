// Match each cluster to the earliest unused position strictly within the
// pinned half-length window. Compare the matches in each side's own order.
fn jaro_similarity(left: &[&[u8]], right: &[&[u8]]) -> f64 {
    use std::collections::{HashMap, VecDeque};

    if left.is_empty() || right.is_empty() {
        return if left.is_empty() && right.is_empty() { 1.0 } else { 0.0 };
    }
    let mut positions: HashMap<&[u8], VecDeque<usize>> = HashMap::new();
    for (index, &cluster) in right.iter().enumerate() {
        positions.entry(cluster).or_default().push_back(index);
    }
    let distance = (left.len().max(right.len()) / 2).max(1);
    let mut left_matches = Vec::new();
    let mut right_matches = vec![None; right.len()];
    for (index, &cluster) in left.iter().enumerate() {
        let Some(indices) = positions.get_mut(cluster) else {
            continue;
        };
        if let Some(minimum) = index.checked_sub(distance) {
            while indices.front().is_some_and(|&known| known <= minimum) {
                indices.pop_front();
            }
        }
        if indices.front().is_some_and(|&known| known < index + distance) {
            let known = indices.pop_front().expect("a matching position");
            left_matches.push(cluster);
            right_matches[known] = Some(cluster);
        }
    }
    if left_matches.is_empty() {
        return 0.0;
    }
    let transpositions = left_matches
        .iter()
        .zip(right_matches.iter().flatten())
        .filter(|(left, right)| left != right)
        .count() as f64;
    let matches = left_matches.len() as f64;
    (matches / left.len() as f64
        + matches / right.len() as f64
        + (matches - transpositions / 2.0) / matches) / 3.0
}
