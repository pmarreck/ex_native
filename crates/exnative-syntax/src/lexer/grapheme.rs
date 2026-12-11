//! Extended grapheme clusters as pinned OTP's `unicode_util:gc/1` finds them,
//! which Elixir uses to count columns inside strings. The rules follow OTP's
//! generated state machine (and so its Unicode version, in
//! `grapheme_tables.rs`), including its fast paths and its Indic rule, which
//! takes every consonant and virama of `IndicSyllabicCategory.txt`.

use super::grapheme_tables as tables;

fn within(table: &[(u32, u32)], c: char) -> bool {
    let point = c as u32;
    table
        .binary_search_by(|&(low, high)| {
            if high < point {
                std::cmp::Ordering::Less
            } else if low > point {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

fn is_control(c: char) -> bool {
    within(tables::CONTROL, c)
}

fn is_zwj(c: char) -> bool {
    c as u32 == tables::ZWJ
}

/// Extend, SpacingMark or ZWJ: what joins the cluster before it.
fn is_extend(c: char) -> bool {
    is_zwj(c) || within(tables::EXTEND, c)
}

fn is_pictographic(c: char) -> bool {
    within(tables::EXTENDED_PICTOGRAPHIC, c)
}

fn hangul_syllable(c: char) -> Option<bool> {
    let point = c as u32;
    (0xAC00..=0xD7A3)
        .contains(&point)
        .then(|| (point - 0xAC00).is_multiple_of(28))
}

fn is_lv(c: char) -> bool {
    hangul_syllable(c) == Some(true)
}

fn is_lvt(c: char) -> bool {
    hangul_syllable(c) == Some(false)
}

/// How many code points the first cluster of `chars` takes (0 when empty).
pub fn cluster_len(chars: &[char]) -> usize {
    match chars {
        [] => 0,
        [_] => 1,
        ['\r', '\n', ..] => 2,
        ['\r', ..] => 1,
        // OTP's fast path: two code points below 256 are two clusters.
        [first, second, ..] if (*first as u32) < 256 && (*second as u32) < 256 => 1,
        _ => first_cluster(chars),
    }
}

fn first_cluster(chars: &[char]) -> usize {
    let first = chars[0];
    let rest = &chars[1..];
    if is_control(first) {
        return 1;
    }
    if is_pictographic(first) {
        return 1 + pictographic(rest);
    }
    if (first as u32) < 256 {
        return 1 + extend(rest);
    }
    if within(tables::PREPEND, first) {
        return match rest.first() {
            None => 1,
            Some(&next) if is_control(next) => 1,
            Some(_) => 1 + cluster_len(rest),
        };
    }
    if within(tables::HANGUL_L, first) {
        return 1 + hangul_l(rest);
    }
    if within(tables::HANGUL_V, first) {
        return 1 + hangul_v(rest);
    }
    if within(tables::HANGUL_T, first) {
        return 1 + hangul_t(rest);
    }
    if is_lv(first) {
        return 1 + hangul_v(rest);
    }
    if is_lvt(first) {
        return 1 + hangul_t(rest);
    }
    if within(tables::REGIONAL_INDICATOR, first) {
        return match rest.first() {
            Some(&next) if within(tables::REGIONAL_INDICATOR, next) => 2 + extend(&rest[1..]),
            _ => 1 + extend(rest),
        };
    }
    if within(tables::INDIC_CONSONANT, first) {
        return 1 + indic(rest);
    }
    1 + extend(rest)
}

/// Following Extend, SpacingMark and ZWJ code points.
fn extend(chars: &[char]) -> usize {
    chars.iter().take_while(|&&c| is_extend(c)).count()
}

/// After a pictographic: extends, and a ZWJ followed by another pictographic.
fn pictographic(chars: &[char]) -> usize {
    let mut taken = 0;
    while let Some(&c) = chars.get(taken) {
        if is_zwj(c) {
            taken += 1;
            match chars.get(taken) {
                Some(&next) if is_pictographic(next) => taken += 1,
                _ => return taken,
            }
        } else if is_extend(c) {
            taken += 1;
        } else {
            return taken;
        }
    }
    taken
}

/// After Hangul L: more L, then V or an LV or LVT syllable, then extends.
fn hangul_l(chars: &[char]) -> usize {
    match chars.first() {
        Some(&c) if within(tables::HANGUL_L, c) => 1 + hangul_l(&chars[1..]),
        Some(&c) if within(tables::HANGUL_V, c) || is_lv(c) => 1 + hangul_v(&chars[1..]),
        Some(&c) if is_lvt(c) => 1 + hangul_t(&chars[1..]),
        _ => extend(chars),
    }
}

/// After Hangul V or LV: more V, then T, then extends.
fn hangul_v(chars: &[char]) -> usize {
    match chars.first() {
        Some(&c) if within(tables::HANGUL_V, c) => 1 + hangul_v(&chars[1..]),
        Some(&c) if within(tables::HANGUL_T, c) => 1 + hangul_t(&chars[1..]),
        _ => extend(chars),
    }
}

/// After Hangul T or LVT: more T, then extends.
fn hangul_t(chars: &[char]) -> usize {
    match chars.first() {
        Some(&c) if within(tables::HANGUL_T, c) => 1 + hangul_t(&chars[1..]),
        _ => extend(chars),
    }
}

/// After an Indic consonant: viramas, extends, and after a virama another
/// consonant.
fn indic(chars: &[char]) -> usize {
    let (mut taken, mut linked) = (0, false);
    while let Some(&c) = chars.get(taken) {
        if within(tables::INDIC_VIRAMA, c) {
            linked = true;
        } else if is_extend(c) {
        } else if linked && within(tables::INDIC_CONSONANT, c) {
            linked = false;
        } else {
            return taken;
        }
        taken += 1;
    }
    taken
}

/// The number of clusters in `chars`.
#[cfg(test)]
fn count(chars: &[char]) -> usize {
    let (mut index, mut clusters) = (0, 0);
    while index < chars.len() {
        index += cluster_len(&chars[index..]);
        clusters += 1;
    }
    clusters
}

/// Whether `c` is a Prepend code point, which joins the character after it
/// (any but a control character or a line break) into its cluster.
pub fn is_prepend(c: char) -> bool {
    within(tables::PREPEND, c)
}

#[cfg(test)]
mod tests {
    use super::count;

    fn clusters(text: &str) -> usize {
        count(&text.chars().collect::<Vec<_>>())
    }

    #[test]
    fn counts_clusters_as_unicode_util_gc_does() {
        assert_eq!(clusters("abc"), 3);
        assert_eq!(clusters("e\u{301}"), 1);
        assert_eq!(clusters("\r\n"), 1);
        // An emoji with a variation selector, and a ZWJ family.
        assert_eq!(clusters("\u{2602}\u{FE0F}x"), 2);
        assert_eq!(clusters("\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}"), 1);
        // A flag pairs two regional indicators; a third starts a new cluster.
        assert_eq!(clusters("\u{1F1FA}\u{1F1F8}\u{1F1FA}"), 2);
        // Hangul jamo compose: L V T, and a precomposed LV syllable with T.
        assert_eq!(clusters("\u{1100}\u{1161}\u{11A8}"), 1);
        assert_eq!(clusters("\u{AC00}\u{11A8}"), 1);
        // Devanagari: KA, VIRAMA, SSA forms one cluster.
        assert_eq!(clusters("\u{915}\u{94D}\u{937}"), 1);
        assert_eq!(clusters("\u{30A2}\u{30A4}"), 2);
    }
}
