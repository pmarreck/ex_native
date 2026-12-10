// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the bidi skeleton of Elixir's
// lib/elixir/unicode/security.ex and the order of suggestions in
// lib/elixir/src/elixir_tokenizer.erl.

//! Whether pinned Elixir's tokenizer can suggest a simpler spelling of an
//! identifier it rejects for mixing scripts, which decides where it places
//! the error (`suggest_simpler_unexpected_token_in_error/4`): at the
//! identifier's last character when it can, at its start otherwise. A
//! simpler spelling is the identifier's NFKC, when that is a valid word, or
//! its confusable skeleton (UTS #39 with Elixir's bidi skeleton), when that
//! is a valid word other than the identifier. The data comes from
//! `suggestion_tables.rs`; the parserNormalization check compares NFKC, the
//! skeleton and the placement of every identifier character with OTP's and
//! Elixir's own results. Only the skeleton decides a placement: a mixed-script
//! word whose NFKC is valid also has a valid skeleton, and a skeleton equal
//! to the word would mix scripts too. The other conditions decide Elixir's
//! message, which the parser does not reproduce yet.

use super::identifier_tables::UNICODE_VERSION as IDENTIFIER_UNICODE_VERSION;
use super::nfc::{self, same};
use super::suggestion_tables::{CONFUSABLES, CONFUSABLES_UNICODE_VERSION, DIRECTIONS, PROTOTYPES};
use super::word;

// The confusables and directions come from the same Elixir Unicode data as
// the identifier tables, or the build fails.
const _: () = assert!(same(
    CONFUSABLES_UNICODE_VERSION,
    IDENTIFIER_UNICODE_VERSION
));

/// Whether Elixir finds a simpler spelling of `wrong`, a mixed-script word
/// in NFC as Elixir names it.
pub(super) fn has_suggestion(wrong: &[char]) -> bool {
    suggestion(wrong).is_some()
}

/// Elixir's suggestion for `wrong` (`suggest_simpler_unexpected_token_in_error/4`):
/// its NFKC, when a word reads from it, or its confusable skeleton, when
/// a word other than `wrong` reads from it, as the text Elixir writes.
pub(super) fn suggestion(wrong: &[char]) -> Option<String> {
    let nfkc = nfc::nfkc(wrong);
    if word::word(&nfkc).is_ok() {
        return Some(suggest_change(
            "Elixir expects unquoted Unicode atoms, variables, and calls to use allowed codepoints and to be in NFC form.",
            wrong,
            "You could write the above in a compatible format that is accepted by Elixir:",
            &nfkc,
        ));
    }
    let simpler: Vec<char> = word::word(&skeleton(wrong)).ok()?.name.chars().collect();
    (simpler != wrong).then(|| {
        suggest_change(
            "Codepoint failed identifier tokenization, but a simpler form was found.",
            wrong,
            "You could write the above in a similar way that is accepted by Elixir:",
            &simpler,
        )
    })
}

/// `suggest_change/5`: the form Elixir got and the one it suggests, each
/// with its code points.
fn suggest_change(intro: &str, wrong: &[char], hint: &str, hinted: &[char]) -> String {
    let points = |chars: &[char]| -> String {
        chars
            .iter()
            .map(|&c| format!(" 0x{:05X}", u32::from(c)))
            .collect()
    };
    let text = |chars: &[char]| chars.iter().collect::<String>();
    format!(
        "{intro}\n\nGot:\n\n    \"{}\" (code points{})\n\nHint: {hint}\n\n    \"{}\" (code points{})\n\nSee https://hexdocs.pm/elixir/unicode-syntax.html for more information.",
        text(wrong),
        points(wrong),
        text(hinted),
        points(hinted)
    )
}

/// The confusable skeleton of `chars` as Elixir computes it: NFD, then each
/// character's prototype in visual order (the bidi skeleton), then NFD.
pub fn skeleton(chars: &[char]) -> Vec<char> {
    let decomposed = nfc::nfd(chars);
    let ordered =
        if decomposed.len() >= 2 && decomposed.iter().any(|&c| direction(c) == Direction::Rtl) {
            unbidify(&decomposed)
        } else {
            decomposed
        };
    let prototypes: Vec<char> = ordered.into_iter().flat_map(prototype).collect();
    nfc::nfd(&prototypes)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Direction {
    Ltr,
    Rtl,
    Neutral,
    WeakNumber,
}

/// The direction Elixir's String.Tokenizer gives a character of an
/// identifier.
fn direction(c: char) -> Direction {
    if c.is_ascii_digit() {
        return Direction::WeakNumber;
    }
    let point = u32::from(c);
    let index = DIRECTIONS.partition_point(|&(_, last, _)| last < point);
    match DIRECTIONS.get(index) {
        Some(&(first, _, true)) if first <= point => Direction::Rtl,
        Some(&(first, _, false)) if first <= point => Direction::Neutral,
        _ => Direction::Ltr,
    }
}

/// The name of the direction `String.Tokenizer.dir/1` gives a character.
pub(crate) fn direction_name(c: char) -> &'static str {
    match direction(c) {
        Direction::Ltr => "ltr",
        Direction::Rtl => "rtl",
        Direction::Neutral => "neutral",
        Direction::WeakNumber => "weak_number",
    }
}

/// The prototype of a character: what confusables.txt maps it to, or itself.
fn prototype(c: char) -> Vec<char> {
    let point = u32::from(c);
    match CONFUSABLES.binary_search_by_key(&point, |&(point, ..)| point) {
        Ok(index) => {
            let (_, offset, length) = CONFUSABLES[index];
            let start = offset as usize;
            PROTOTYPES[start..start + usize::from(length)]
                .iter()
                .map(|&point| char::from_u32(point).expect("prototypes are characters"))
                .collect()
        }
        Err(_) => vec![c],
    }
}

/// `chars` in visual order: spans of right-to-left characters reversed,
/// with neutral characters joining the span after them and numbers the span
/// before them (Elixir's simplification of the bidi algorithm for text with
/// no explicit formatting characters, UTS #39 section 4). Lists are kept
/// most recent first, as in Elixir's reduction.
fn unbidify(chars: &[char]) -> Vec<char> {
    let mut neutrals: Vec<char> = Vec::new();
    let mut part_direction = Direction::Ltr;
    let mut part: Vec<char> = Vec::new();
    let mut acc: Vec<char> = Vec::new();
    for &c in chars {
        match direction(c) {
            Direction::WeakNumber => {
                part = [vec![c], std::mem::take(&mut neutrals), part].concat();
            }
            Direction::Neutral => neutrals.insert(0, c),
            d if d == part_direction => {
                part = [vec![c], std::mem::take(&mut neutrals), part].concat();
            }
            Direction::Ltr => {
                // A left-to-right character ends a right-to-left span, which
                // joins the output reversed.
                let reversed: Vec<char> = part.iter().rev().copied().collect();
                acc = [reversed, acc].concat();
                part = [vec![c], std::mem::take(&mut neutrals)].concat();
                part_direction = Direction::Ltr;
            }
            Direction::Rtl => {
                acc = [
                    std::mem::take(&mut neutrals),
                    std::mem::take(&mut part),
                    acc,
                ]
                .concat();
                part = vec![c];
                part_direction = Direction::Rtl;
            }
        }
    }
    let last = [neutrals, part].concat();
    let mut out: Vec<char> = acc.into_iter().rev().collect();
    match part_direction {
        Direction::Rtl => out.extend(last),
        _ => out.extend(last.into_iter().rev()),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chars(text: &str) -> Vec<char> {
        text.chars().collect()
    }

    #[test]
    fn finds_a_suggestion_where_elixir_does() {
        // Pinned Elixir places these at the identifier's last character,
        // having found a simpler spelling: Cyrillic and Greek letters that
        // look Latin.
        assert!(has_suggestion(&chars("a\u{430}")));
        assert!(has_suggestion(&chars("a\u{3b1}")));
        assert!(has_suggestion(&chars("\u{430}dmin")));
        // And these at its start: no Latin look-alike for Cyrillic DE, and
        // a Hebrew letter is its own prototype.
        assert!(!has_suggestion(&chars("a\u{434}")));
        assert!(!has_suggestion(&chars("a\u{434}_b")));
        assert!(!has_suggestion(&chars("a\u{5d0}")));
    }

    #[test]
    fn reverses_right_to_left_spans() {
        // Two Hebrew letters after a Latin one read right to left; a digit
        // after them stays with their span.
        let (alef, bet) = ('\u{5d0}', '\u{5d1}');
        assert_eq!(unbidify(&['a', alef, bet]), vec!['a', bet, alef]);
        assert_eq!(unbidify(&[alef, bet, '1']), vec!['1', bet, alef]);
    }
}
