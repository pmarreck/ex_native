fn binary_first_match_single(
    haystack: &[u8],
    needle: &[u8],
    start: usize,
    finish: usize,
) -> Option<(usize, usize)> {
    let finish = finish.min(haystack.len());
    if start >= finish || needle.is_empty() {
        return None;
    }
    let scope = &haystack[start..finish];
    if needle.len() > scope.len() {
        return None;
    }
    if needle.len() == 1 {
        let target = needle[0];
        return scope
            .iter()
            .position(|&byte| byte == target)
            .map(|offset| (start + offset, 1));
    }
    two_way_find(scope, needle).map(|offset| (start + offset, needle.len()))
}

fn binary_first_match(
    haystack: &[u8],
    needles: &[&[u8]],
    start: usize,
    finish: usize,
) -> Option<(usize, usize)> {
    let finish = finish.min(haystack.len());
    if start >= finish || needles.is_empty() {
        return None;
    }
    if needles.len() == 1 {
        return binary_first_match_single(haystack, needles[0], start, finish);
    }
    let scope = &haystack[start..finish];
    let mut first_bytes = [0u64; 4];
    let mut min_len = usize::MAX;
    let mut distinct = 0u8;
    let mut first_a = 0u8;
    let mut first_b = 0u8;

    for &needle in needles {
        let len = needle.len();
        if len == 0 {
            continue;
        }
        if len < min_len {
            min_len = len;
        }
        let lead = needle[0];
        let bucket = (lead >> 6) as usize;
        let mask = 1u64 << (lead & 63);
        if (first_bytes[bucket] & mask) == 0 {
            first_bytes[bucket] |= mask;
            match distinct {
                0 => {
                    first_a = lead;
                    distinct = 1;
                }
                1 => {
                    first_b = lead;
                    distinct = 2;
                }
                _ => {
                    distinct = 3;
                }
            }
        }
    }

    if min_len == usize::MAX || min_len > scope.len() {
        return None;
    }
    let max_pos = scope.len() - min_len;
    let mut pos = 0usize;

    while pos <= max_pos {
        match distinct {
            1 => {
                let skip = scope[pos..=max_pos]
                    .iter()
                    .position(|&byte| byte == first_a)?;
                pos += skip;
            }
            2 => {
                let skip = scope[pos..=max_pos]
                    .iter()
                    .position(|&byte| byte == first_a || byte == first_b)?;
                pos += skip;
            }
            _ => {
                while pos <= max_pos {
                    let byte = scope[pos];
                    if (first_bytes[(byte >> 6) as usize] & (1u64 << (byte & 63))) != 0 {
                        break;
                    }
                    pos += 1;
                }
                if pos > max_pos {
                    return None;
                }
            }
        }

        let tail = &scope[pos..];
        let lead = tail[0];
        let mut best = 0usize;
        for &needle in needles {
            let len = needle.len();
            if len > best && len <= tail.len() && needle[0] == lead && tail[..len] == *needle {
                best = len;
            }
        }
        if best > 0 {
            return Some((start + pos, best));
        }
        pos += 1;
    }
    None
}

fn two_way_find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    let m = needle.len();
    let max_pos = haystack.len() - m;
    let (crit_pos, period) = critical_factorization(needle);
    let first = needle[0];

    if needle[period..].starts_with(&needle[..crit_pos]) {
        let mut pos = 0usize;
        let mut memory = 0usize;
        while pos <= max_pos {
            if memory == 0 {
                let skip = haystack[pos..=max_pos]
                    .iter()
                    .position(|&byte| byte == first)?;
                pos += skip;
            }
            let mut i = crit_pos.max(memory);
            while i < m && needle[i] == haystack[pos + i] {
                i += 1;
            }
            if i < m {
                pos += i - crit_pos + 1;
                memory = 0;
                continue;
            }
            let mut j = crit_pos;
            while j > memory && needle[j - 1] == haystack[pos + j - 1] {
                j -= 1;
            }
            if j <= memory {
                return Some(pos);
            }
            pos += period;
            memory = m - period;
        }
    } else {
        let shift = crit_pos.max(m - crit_pos) + 1;
        let mut pos = 0usize;
        while pos <= max_pos {
            let skip = haystack[pos..=max_pos]
                .iter()
                .position(|&byte| byte == first)?;
            pos += skip;
            let mut i = crit_pos;
            while i < m && needle[i] == haystack[pos + i] {
                i += 1;
            }
            if i < m {
                pos += i - crit_pos + 1;
                continue;
            }
            if haystack[pos..pos + crit_pos] == needle[..crit_pos] {
                return Some(pos);
            }
            pos += shift;
        }
    }
    None
}

fn critical_factorization(needle: &[u8]) -> (usize, usize) {
    let (pos_a, period_a) = maximal_suffix(needle, false);
    let (pos_b, period_b) = maximal_suffix(needle, true);
    if pos_a >= pos_b {
        (pos_a, period_a)
    } else {
        (pos_b, period_b)
    }
}

fn maximal_suffix(needle: &[u8], reverse: bool) -> (usize, usize) {
    let mut left = 0usize;
    let mut right = 1usize;
    let mut offset = 0usize;
    let mut period = 1usize;
    while right + offset < needle.len() {
        let a = needle[right + offset];
        let b = needle[left + offset];
        if a == b {
            if offset + 1 == period {
                right += period;
                offset = 0;
            } else {
                offset += 1;
            }
        } else if (a < b) ^ reverse {
            right += offset + 1;
            offset = 0;
            period = right - left;
        } else {
            left = right;
            right = left + 1;
            offset = 0;
            period = 1;
        }
    }
    (left, period)
}

// All matches from left to right that do not overlap. Each search starts after the match
// before it, so this reads the haystack once.
fn binary_all_matches(
    haystack: &[u8],
    needles: &[&[u8]],
    start: usize,
    finish: usize,
) -> Vec<(usize, usize)> {
    all_matches(start, |from| {
        binary_first_match(haystack, needles, from, finish)
    })
}

fn binary_all_matches_single(
    haystack: &[u8],
    needle: &[u8],
    start: usize,
    finish: usize,
) -> Vec<(usize, usize)> {
    all_matches(start, |from| {
        binary_first_match_single(haystack, needle, from, finish)
    })
}

fn all_matches(
    start: usize,
    next: impl Fn(usize) -> Option<(usize, usize)>,
) -> Vec<(usize, usize)> {
    std::iter::successors(next(start), |(at, length)| next(at + length)).collect()
}
