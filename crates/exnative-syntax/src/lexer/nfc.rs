//! Unicode Normalization Form C (UAX #15), which pinned Elixir's tokenizer
//! applies to a word that is not ASCII through pinned OTP's
//! `unicode:characters_to_nfc_list/1`: canonical decomposition, canonical
//! ordering of combining characters, then canonical composition. The
//! decompositions come from OTP's Unicode data (`nfc_tables.rs`), the
//! combining classes from the identifier tables, and Hangul syllables follow
//! their algorithm. The parserNormalization check compares the result with
//! OTP's function.

use super::identifier_tables::{COMBINING, NFC_UNICODE_VERSION};
use super::nfc_tables::{CANONICAL, UNICODE_VERSION};
use super::suggestion_tables::{
    DECOMPOSED, DECOMPOSITIONS, UNICODE_VERSION as NFKD_UNICODE_VERSION,
};
use std::sync::OnceLock;

// The decompositions and the quick check data come from one OTP Unicode
// version, or the build fails; so do the compatibility decompositions.
const _: () = assert!(same(UNICODE_VERSION, NFC_UNICODE_VERSION));
const _: () = assert!(same(UNICODE_VERSION, NFKD_UNICODE_VERSION));

pub(super) const fn same(left: &str, right: &str) -> bool {
    let (left, right) = (left.as_bytes(), right.as_bytes());
    if left.len() != right.len() {
        return false;
    }
    let mut index = 0;
    while index < left.len() {
        if left[index] != right[index] {
            return false;
        }
        index += 1;
    }
    true
}

const S_BASE: u32 = 0xAC00;
const L_BASE: u32 = 0x1100;
const V_BASE: u32 = 0x1161;
const T_BASE: u32 = 0x11A7;
const L_COUNT: u32 = 19;
const V_COUNT: u32 = 21;
const T_COUNT: u32 = 28;
const N_COUNT: u32 = V_COUNT * T_COUNT;
const S_COUNT: u32 = L_COUNT * N_COUNT;

/// The NFC of `text`.
pub fn nfc(text: &str) -> String {
    let mut points = Vec::with_capacity(text.len());
    for c in text.chars() {
        decompose(u32::from(c), &mut points);
    }
    reorder(&mut points);
    compose(&points)
        .into_iter()
        .map(|point| char::from_u32(point).expect("NFC of characters is characters"))
        .collect()
}

/// The NFD of `chars`: canonical decomposition, then canonical ordering.
pub(super) fn nfd(chars: &[char]) -> Vec<char> {
    let mut points = Vec::with_capacity(chars.len());
    for &c in chars {
        decompose(u32::from(c), &mut points);
    }
    reorder(&mut points);
    characters(points)
}

/// The NFKC of `chars`, as pinned OTP's `unicode:characters_to_nfkc_list/1`
/// computes it: compatibility decomposition, canonical ordering, canonical
/// composition.
pub fn nfkc(chars: &[char]) -> Vec<char> {
    let mut points = Vec::with_capacity(chars.len());
    for &c in chars {
        let point = u32::from(c);
        match DECOMPOSITIONS.binary_search_by_key(&point, |&(point, ..)| point) {
            Ok(index) => {
                let (_, offset, length) = DECOMPOSITIONS[index];
                let start = offset as usize;
                points.extend_from_slice(&DECOMPOSED[start..start + usize::from(length)]);
            }
            // Hangul syllables and characters with no decomposition.
            Err(_) => decompose(point, &mut points),
        }
    }
    reorder(&mut points);
    characters(compose(&points))
}

fn characters(points: Vec<u32>) -> Vec<char> {
    points
        .into_iter()
        .map(|point| char::from_u32(point).expect("normal forms of characters are characters"))
        .collect()
}

/// The canonical combining class of `point`.
pub(super) fn class(point: u32) -> u8 {
    let index = COMBINING.partition_point(|&(_, last, _)| last < point);
    match COMBINING.get(index) {
        Some(&(first, _, class)) if first <= point => class,
        _ => 0,
    }
}

/// Appends the full canonical decomposition of `point`.
fn decompose(point: u32, out: &mut Vec<u32>) {
    if (S_BASE..S_BASE + S_COUNT).contains(&point) {
        let index = point - S_BASE;
        out.push(L_BASE + index / N_COUNT);
        out.push(V_BASE + (index % N_COUNT) / T_COUNT);
        if !index.is_multiple_of(T_COUNT) {
            out.push(T_BASE + index % T_COUNT);
        }
        return;
    }
    match CANONICAL.binary_search_by_key(&point, |&(point, ..)| point) {
        Ok(index) => {
            let (_, first, second, _) = CANONICAL[index];
            decompose(first, out);
            if second != 0 {
                decompose(second, out);
            }
        }
        Err(_) => out.push(point),
    }
}

/// Sorts each run of combining characters by class, keeping the order of
/// equal classes.
fn reorder(points: &mut [u32]) {
    let mut start = 0;
    while start < points.len() {
        if class(points[start]) == 0 {
            start += 1;
            continue;
        }
        let end = start
            + points[start..]
                .iter()
                .take_while(|&&point| class(point) != 0)
                .count();
        points[start..end].sort_by_key(|&point| class(point));
        start = end;
    }
}

/// Composes each character with the last starter before it when no
/// character between them blocks it: one of class 0 or of a class at least
/// its own.
fn compose(points: &[u32]) -> Vec<u32> {
    let mut out: Vec<u32> = Vec::with_capacity(points.len());
    let mut starter = None;
    // The class of the last character kept after the starter, if any.
    let mut last: Option<u8> = None;
    for &point in points {
        let class = class(point);
        if let Some(index) = starter {
            let blocked = last.is_some_and(|last| last == 0 || last >= class);
            if !blocked && let Some(composite) = pair(out[index], point) {
                out[index] = composite;
                continue;
            }
        }
        if class == 0 {
            starter = Some(out.len());
            last = None;
        } else {
            last = Some(class);
        }
        out.push(point);
    }
    out
}

/// The primary composite of `first` and `second`, if any.
fn pair(first: u32, second: u32) -> Option<u32> {
    if (L_BASE..L_BASE + L_COUNT).contains(&first) && (V_BASE..V_BASE + V_COUNT).contains(&second) {
        return Some(S_BASE + ((first - L_BASE) * V_COUNT + (second - V_BASE)) * T_COUNT);
    }
    // OTP takes U+11A7 (T_BASE, which UAX #15 leaves out) as a trailing
    // consonant too, so an LV syllable absorbs it unchanged; Elixir uses
    // OTP's NFC, and so does the parser.
    if (S_BASE..S_BASE + S_COUNT).contains(&first)
        && (first - S_BASE).is_multiple_of(T_COUNT)
        && (T_BASE..T_BASE + T_COUNT).contains(&second)
    {
        return Some(first + (second - T_BASE));
    }
    static COMPOSITIONS: OnceLock<Vec<(u32, u32, u32)>> = OnceLock::new();
    let compositions = COMPOSITIONS.get_or_init(|| {
        let mut pairs: Vec<_> = CANONICAL
            .iter()
            .filter(|&&(.., composes)| composes)
            .map(|&(point, first, second, _)| (first, second, point))
            .collect();
        pairs.sort_unstable();
        pairs
    });
    compositions
        .binary_search_by_key(&(first, second), |&(first, second, _)| (first, second))
        .ok()
        .map(|index| compositions[index].2)
}

#[cfg(test)]
mod tests {
    use super::nfc;

    #[test]
    fn composes_reorders_and_decomposes() {
        // c + COMBINING CEDILLA composes to ç; ANGSTROM SIGN (a singleton)
        // becomes Å; marks of classes 230 and 220 sort by class first.
        assert_eq!(nfc("c\u{327}"), "\u{e7}");
        assert_eq!(nfc("\u{212b}"), "\u{c5}");
        assert_eq!(nfc("a\u{301}\u{316}"), "\u{e1}\u{316}");
        // Hangul jamo compose into one syllable.
        assert_eq!(nfc("\u{1100}\u{1161}\u{11a8}"), "\u{ac01}");
        // A mark of the same class blocks the second from composing.
        assert_eq!(nfc("a\u{301}\u{301}"), "\u{e1}\u{301}");
    }
}
