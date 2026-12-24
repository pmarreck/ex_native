//! The tokens of generated Rust that matter for finding items: names,
//! punctuation and literals. Comments are kept apart.

use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Kind {
    Name,
    /// A lifetime, label, number, character or string.
    Other,
    Text,
    Mark(u8),
}

#[derive(Clone, Debug)]
pub(super) struct Token {
    pub kind: Kind,
    pub range: Range<usize>,
}

pub(super) struct Tokens {
    pub tokens: Vec<Token>,
    pub comments: Vec<Range<usize>>,
}

/// Reads the whole source once: O(bytes).
pub(super) fn read(source: &str) -> Tokens {
    let bytes = source.as_bytes();
    let (mut tokens, mut comments) = (Vec::new(), Vec::new());
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let start = at;
        if byte.is_ascii_whitespace() {
            at += 1;
            continue;
        }
        if byte == b'/' && matches!(bytes.get(at + 1), Some(b'/' | b'*')) {
            at = if bytes[at + 1] == b'/' {
                line_end(bytes, at)
            } else {
                block_comment(bytes, at)
            };
            comments.push(start..at);
            continue;
        }
        let text = matches!(byte, b'"' | b'b' | b'c' | b'r')
            .then(|| string(bytes, at))
            .flatten();
        let kind = if let Some(end) = text {
            at = end;
            Kind::Text
        } else if byte == b'\'' {
            at = quote(source, at);
            Kind::Other
        } else if byte.is_ascii_digit() {
            at = word_end(bytes, at);
            Kind::Other
        } else if is_word(byte) {
            if bytes[at..].starts_with(b"r#") {
                at += 2;
            }
            at = word_end(bytes, at);
            Kind::Name
        } else {
            at += 1;
            Kind::Mark(byte)
        };
        tokens.push(Token {
            kind,
            range: start..at,
        });
    }
    Tokens { tokens, comments }
}

/// The bytes of a name or a number, also outside of ASCII.
const WORD: [bool; 256] = {
    let mut word = [false; 256];
    let mut byte = 0;
    while byte < 256 {
        let ascii = byte as u8;
        word[byte] = ascii.is_ascii_alphanumeric() || ascii == b'_' || !ascii.is_ascii();
        byte += 1;
    }
    word
};

fn is_word(byte: u8) -> bool {
    WORD[usize::from(byte)]
}

fn word_end(bytes: &[u8], at: usize) -> usize {
    at + bytes[at..]
        .iter()
        .take_while(|&&byte| is_word(byte))
        .count()
}

fn line_end(bytes: &[u8], at: usize) -> usize {
    at + bytes[at..]
        .iter()
        .take_while(|&&byte| byte != b'\n')
        .count()
}

fn block_comment(bytes: &[u8], start: usize) -> usize {
    let (mut at, mut depth) = (start, 0);
    while at < bytes.len() {
        if bytes[at..].starts_with(b"/*") {
            depth += 1;
            at += 2;
        } else if bytes[at..].starts_with(b"*/") {
            depth -= 1;
            at += 2;
            if depth == 0 {
                break;
            }
        } else {
            at += 1;
        }
    }
    at
}

/// The end of the string literal that starts here, with its prefix.
fn string(bytes: &[u8], start: usize) -> Option<usize> {
    let prefix = bytes[start..]
        .iter()
        .take(2)
        .take_while(|byte| matches!(byte, b'b' | b'c' | b'r'))
        .count();
    let mut at = start + prefix;
    if prefix > 0 && bytes[at - 1] == b'r' {
        let hashes = bytes[at..].iter().take_while(|&&byte| byte == b'#').count();
        at += hashes;
        if bytes.get(at) != Some(&b'"') {
            return None;
        }
        at += 1;
        while at < bytes.len() {
            let closing = bytes[at] == b'"'
                && bytes[at + 1..]
                    .iter()
                    .take_while(|&&byte| byte == b'#')
                    .count()
                    >= hashes;
            at += 1;
            if closing {
                return Some(at + hashes);
            }
        }
        return Some(at);
    }
    if bytes.get(at) != Some(&b'"') {
        return None;
    }
    at += 1;
    while at < bytes.len() && bytes[at] != b'"' {
        at += if bytes[at] == b'\\' { 2 } else { 1 };
    }
    Some(at + 1)
}

/// The end of a character literal, or of the quote of a lifetime or label
/// with its name.
fn quote(source: &str, start: usize) -> usize {
    let bytes = source.as_bytes();
    let mut characters = source[start + 1..].chars();
    let first = characters.next();
    if first == Some('\\') {
        let mut at = start + 3;
        while at < bytes.len() && bytes[at] != b'\'' {
            at += 1;
        }
        return at + 1;
    }
    if characters.next() == Some('\'') {
        return start + 2 + first.map_or(0, char::len_utf8);
    }
    word_end(bytes, start + 1)
}
