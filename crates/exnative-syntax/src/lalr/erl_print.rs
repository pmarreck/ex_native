// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: Copyright Ericsson AB 1996-2025. All Rights Reserved.
//
// Adapted into Rust by ExNative from pinned Erlang/OTP's
// lib/parsetools/include/yeccpre.hrl (yecctoken2string/1),
// lib/stdlib/src/io_lib.erl (writing atoms, strings, characters and
// binaries) and lib/stdlib/src/io_lib_pretty.erl (the layout of `~tp`).

//! The text yecc's parser gives the token it stops before, which Elixir's
//! "syntax error before: " errors carry: `yecctoken2string/1` of OTP's
//! yecc prologue, which writes a token's value, or the whole token, as
//! `io_lib:format("~tp", [Term])` does. That is `io_lib_pretty:print/2` at
//! column 1 with lines of 80 characters, which breaks a term that does not
//! fit across lines, and prints lists of Latin-1 characters as strings (the
//! printable range of a default Erlang runtime, which Elixir's is).
//!
//! The terms Elixir's tokens hold are atoms, integers, floats (a float
//! literal's token holds its value), binaries, lists and tuples. Floats are
//! written by `float.rs`, which is OTP's Ryu (`d2s_buffered_n`) adapted into
//! Rust, so they read exactly as OTP's do. A map, which no token
//! holds, makes `print` return `None`.

use crate::term::{Integer, Term};
use layout::{cind, pp};

mod float;
mod layout;

/// yecc's text for `token`, as `yecctoken2string/1` writes it (the
/// `erl_scan:text/1` it tries first fails on Elixir's locations).
pub(super) fn token_text(token: &Term) -> Option<String> {
    if let Term::Tuple(items) = token {
        match items.as_slice() {
            [Term::Atom(category), _, value] => match (category.as_str(), value) {
                ("atom" | "reserved_symbol", Term::Atom(name)) => return Some(write_atom(name)),
                ("integer", Term::Integer(n)) => return Some(decimal(n)),
                ("char", Term::Integer(Integer::Small(c))) if *c >= 0 => {
                    return u32::try_from(*c).ok().map(write_char);
                }
                ("string", Term::List { items, tail: None }) => {
                    return characters(items).map(|text| write_string(&text, '"'));
                }
                // The other clauses fail on these values, and yecc then
                // prints the whole token.
                ("atom" | "reserved_symbol" | "integer" | "char" | "string", _) => {}
                // `io_lib:write/1` of a float; another value there, and
                // `~s` of a variable name, are categories Elixir never emits.
                ("float", Term::Float(f)) => return Some(float::short(*f)),
                ("float" | "var", _) => return None,
                _ => return print(value),
            },
            [Term::Atom(category), _] => {
                return Some(match category.as_str() {
                    "dot" => "'.'".to_owned(),
                    "$end" => String::new(),
                    other => write_atom(other),
                });
            }
            _ => {}
        }
    }
    print(token)
}

/// `io_lib:format("~tp", [term])`.
pub fn print(term: &Term) -> Option<String> {
    let (col, ll) = (1, 80);
    if let Term::Atom(name) = term {
        return Some(write_atom(name));
    }
    let node = layout(term)?;
    let m = node.len;
    if node.len < ll - col && node.len <= m {
        return Some(write(&node));
    }
    let tind = [-1, 4]
        .into_iter()
        .find(|&ind| cind(&node, col, ll, m, ind, 0, 0).is_ok())
        .unwrap_or(1);
    Some(pp(
        &node,
        col,
        ll,
        m,
        tind,
        &" ".repeat((col - 1) as usize),
        0,
        0,
    ))
}

/// `print_length/7`'s intermediate form: what to write, with its length in
/// characters.
struct Node {
    shape: Shape,
    len: i64,
}

enum Shape {
    /// Written as it stands: an atom, a number, a string, a printable binary.
    Flat(String),
    List {
        items: Vec<Node>,
        tail: Option<Box<Node>>,
    },
    Tuple {
        tagged: bool,
        items: Vec<Node>,
    },
    /// A binary written as numbers: each byte, then any trailing bits as
    /// `VALUE:SIZE`.
    Bin {
        bytes: Vec<String>,
        bits: Option<(String, String)>,
    },
}

fn flat(text: String) -> Node {
    let len = text.chars().count() as i64;
    Node {
        shape: Shape::Flat(text),
        len,
    }
}

fn layout(term: &Term) -> Option<Node> {
    Some(match term {
        Term::Atom(name) => flat(write_atom(name)),
        Term::Integer(n) => flat(decimal(n)),
        Term::List { items, tail: None } if items.is_empty() => flat("[]".to_owned()),
        Term::List { items, tail: None } if printable_latin1(items) => {
            flat(write_string(&characters(items)?, '"'))
        }
        Term::List { items, tail } => {
            let items = items.iter().map(layout).collect::<Option<Vec<_>>>()?;
            let tail = match tail {
                Some(tail) => Some(Box::new(layout(tail)?)),
                None => None,
            };
            let len = list_length(&items, tail.as_deref());
            Node {
                shape: Shape::List { items, tail },
                len,
            }
        }
        Term::Tuple(items) if items.is_empty() => flat("{}".to_owned()),
        Term::Tuple(items) => {
            let tagged = matches!(items[0], Term::Atom(_)) && items.len() > 1;
            let items = items.iter().map(layout).collect::<Option<Vec<_>>>()?;
            let len = list_length(&items, None);
            Node {
                shape: Shape::Tuple { tagged, items },
                len,
            }
        }
        Term::Binary(bytes) if bytes.is_empty() => flat("<<>>".to_owned()),
        Term::Binary(bytes) => binary(bytes, None),
        Term::BitBinary { bytes, bits } => binary(bytes, Some(*bits)),
        Term::Float(f) => flat(float::short(*f)),
        Term::Map(_) => return None,
    })
}

fn list_length(items: &[Node], tail: Option<&Node>) -> i64 {
    let commas = items.len().saturating_sub(1) as i64;
    2 + items.iter().map(|item| item.len).sum::<i64>() + commas + tail.map_or(0, |t| 1 + t.len)
}

/// `print_length_binary/7` for list output: a string when every character
/// is printable in the Latin-1 range (with `/utf8` when it is UTF-8 beyond
/// ASCII), numbers otherwise. Bytes that are not UTF-8 are read as Latin-1
/// characters only when no character before them stops the reading, as
/// `printable_unicode_bin/3` reads them.
fn binary(bytes: &[u8], bits: Option<u8>) -> Node {
    if bits.is_none() {
        match std::str::from_utf8(bytes) {
            Ok(text) if text.chars().all(|c| printable_char(u32::from(c))) => {
                let s = write_string(&text.chars().collect::<Vec<_>>(), '"');
                return match text.len() == text.chars().count() {
                    true => flat(format!("<<{s}>>")),
                    false => flat(format!("<<{s}/utf8>>")),
                };
            }
            // Valid UTF-8 with a character outside Latin-1: numbers.
            Ok(_) => {}
            // Not UTF-8 where every character before prints: each byte a
            // Latin-1 character, if all print. A character that does not
            // print before that point makes numbers, as above.
            Err(error)
                if printable_prefix(&bytes[..error.valid_up_to()])
                    && bytes.iter().all(|&b| printable_char(u32::from(b))) =>
            {
                let chars: Vec<char> = bytes.iter().map(|&b| char::from(b)).collect();
                return flat(format!("<<{}>>", write_string(&chars, '"')));
            }
            Err(_) => {}
        }
    }
    let (whole, last) = match bits {
        Some(_) => bytes.split_at(bytes.len() - 1),
        None => (bytes, &[][..]),
    };
    let bytes: Vec<String> = whole.iter().map(|b| b.to_string()).collect();
    // The trailing bits as Erlang writes them: the value, then the size.
    let bits = bits.map(|size| ((last[0] >> (8 - size)).to_string(), size.to_string()));
    let body: i64 = bytes.iter().map(|b| b.len() as i64 + 1).sum::<i64>()
        + bits
            .as_ref()
            .map_or(0, |(v, s)| (v.len() + 1 + s.len()) as i64 + 1);
    // `<<` and `>>`, less the comma after the last piece.
    let len = 4 + body - 1;
    Node {
        shape: Shape::Bin { bytes, bits },
        len,
    }
}

fn atomic(node: &Node) -> bool {
    matches!(node.shape, Shape::Flat(_))
}

fn write(node: &Node) -> String {
    match &node.shape {
        Shape::Flat(text) => text.clone(),
        Shape::List { items, tail } => {
            let mut out = format!("[{}", join(items));
            if let Some(tail) = tail {
                out.push('|');
                out.push_str(&write(tail));
            }
            out + "]"
        }
        Shape::Tuple { items, .. } => format!("{{{}}}", join(items)),
        Shape::Bin { bytes, bits } => {
            let mut pieces = bytes.clone();
            if let Some((value, size)) = bits {
                pieces.push(format!("{value}:{size}"));
            }
            format!("<<{}>>", pieces.join(","))
        }
    }
}

fn join(items: &[Node]) -> String {
    items.iter().map(write).collect::<Vec<_>>().join(",")
}

/// Whether every character of `prefix`, valid UTF-8, prints.
fn printable_prefix(prefix: &[u8]) -> bool {
    std::str::from_utf8(prefix).is_ok_and(|text| text.chars().all(|c| printable_char(u32::from(c))))
}

/// Characters that print in a string in the Latin-1 printable range.
fn printable_char(c: u32) -> bool {
    matches!(c, 0x20..=0x7E | 0xA0..=0xFF | 0x0A | 0x0D | 0x09 | 0x0B | 0x08 | 0x0C | 0x1B)
}

/// `io_lib:printable_latin1_list/1` for a proper, non-empty list.
fn printable_latin1(items: &[Term]) -> bool {
    items.iter().all(|item| match item {
        Term::Integer(Integer::Small(c)) => u32::try_from(*c).is_ok_and(printable_char),
        _ => false,
    })
}

/// The characters of a list of integers, if every one is a character.
fn characters(items: &[Term]) -> Option<Vec<char>> {
    items
        .iter()
        .map(|item| match item {
            Term::Integer(Integer::Small(c)) => u32::try_from(*c).ok().and_then(char::from_u32),
            _ => None,
        })
        .collect()
}

/// `io_lib:write_atom/1`: quoted unless it starts with a lowercase letter
/// (Latin-1 included) and holds only name characters, and is not a
/// reserved word of pinned OTP (with its `maybe` and `else` features on).
fn write_atom(name: &str) -> String {
    const RESERVED: &[&str] = &[
        "after", "begin", "case", "try", "cond", "catch", "andalso", "orelse", "end", "fun", "if",
        "let", "of", "receive", "when", "bnot", "not", "div", "rem", "band", "and", "bor", "bxor",
        "bsl", "bsr", "or", "xor", "maybe", "else",
    ];
    let lower = |c: char| c.is_ascii_lowercase() || ('ß'..='ÿ').contains(&c) && c != '÷';
    let name_char = |c: char| {
        lower(c)
            || c.is_ascii_uppercase()
            || ('À'..='Þ').contains(&c) && c != '×'
            || c.is_ascii_digit()
            || c == '_'
            || c == '@'
    };
    let mut chars = name.chars();
    let bare = chars.next().is_some_and(lower) && chars.all(name_char);
    if bare && !RESERVED.contains(&name) {
        name.to_owned()
    } else {
        write_string(&name.chars().collect::<Vec<_>>(), '\'')
    }
}

/// `io_lib:write_string/2`: `quote`, the characters with control
/// characters below 160 escaped, then `quote`.
fn write_string(chars: &[char], quote: char) -> String {
    let mut out = String::from(quote);
    for &c in chars {
        string_char(c, Some(quote), &mut out);
    }
    out.push(quote);
    out
}

/// `io_lib:write_char/1`.
fn write_char(c: u32) -> String {
    match char::from_u32(c) {
        Some(' ') => "$\\s".to_owned(),
        Some(c) => {
            let mut out = String::from("$");
            string_char(c, None, &mut out);
            out
        }
        None => format!("${c}"),
    }
}

fn string_char(c: char, quote: Option<char>, out: &mut String) {
    match c {
        c if Some(c) == quote => {
            out.push('\\');
            out.push(c);
        }
        '\\' => out.push_str("\\\\"),
        ' '..='~' => out.push(c),
        c if u32::from(c) >= 0xA0 => out.push(c),
        '\n' => out.push_str("\\n"),
        '\r' => out.push_str("\\r"),
        '\t' => out.push_str("\\t"),
        '\u{0B}' => out.push_str("\\v"),
        '\u{08}' => out.push_str("\\b"),
        '\u{0C}' => out.push_str("\\f"),
        '\u{1B}' => out.push_str("\\e"),
        '\u{7F}' => out.push_str("\\d"),
        c => {
            let c = u32::from(c);
            out.push_str(&format!("\\{}{}{}", c >> 6, (c >> 3) & 7, c & 7));
        }
    }
}

/// An integer in decimal.
fn decimal(n: &Integer) -> String {
    match n {
        Integer::Small(n) => n.to_string(),
        Integer::Big {
            negative,
            magnitude,
        } => {
            let mut digits = Vec::new();
            let mut number = magnitude.clone();
            while number.iter().any(|&b| b != 0) {
                let mut remainder = 0u32;
                for byte in number.iter_mut().rev() {
                    let value = (remainder << 8) | u32::from(*byte);
                    *byte = (value / 10) as u8;
                    remainder = value % 10;
                }
                digits.push(char::from(b'0' + remainder as u8));
            }
            if digits.is_empty() {
                digits.push('0');
            }
            let sign = if *negative { "-" } else { "" };
            format!("{sign}{}", digits.iter().rev().collect::<String>())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::print;
    use crate::term::Term;

    #[test]
    fn prints_binaries_as_otp_does() {
        // Each text is pinned OTP's io_lib:format("~tp", [Binary]).
        let cases: [(&[u8], &str); 7] = [
            // A character that does not print stops the reading before the
            // bytes that are not UTF-8 are reached.
            (&[215, 182, 161], "<<215,182,161>>"),
            (&[217, 179, 248], "<<217,179,248>>"),
            (&[97, 215, 182], "<<97,215,182>>"),
            // Bytes that are not UTF-8 after characters that print: each
            // byte a Latin-1 character.
            (&[97, 98, 99, 255], "<<\"abcÿ\">>"),
            (&[195, 169, 255], "<<\"Ã©ÿ\">>"),
            (&[233], "<<\"é\">>"),
            (&[195, 169], "<<\"é\"/utf8>>"),
        ];
        for (bytes, text) in cases {
            assert_eq!(
                print(&Term::Binary(bytes.to_vec())).as_deref(),
                Some(text),
                "{bytes:?}"
            );
        }
    }
}
