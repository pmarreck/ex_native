//! Words: identifiers, atom names and aliases, read as pinned Elixir's
//! String.Tokenizer reads them, beyond ASCII from its own Unicode data
//! (`identifier_tables.rs`, checked against String.Tokenizer for every code
//! point): which characters start and continue a word, each with the scripts
//! it belongs to, Elixir's normalization of MICRO SIGN at a word's start, and
//! its rule against identifiers that mix scripts. A word the NFC quick check
//! cannot pass as already normalized is put in NFC (`nfc.rs`), as Elixir
//! names it.

use super::identifier_tables as tables;

/// The scriptset bit of Latin.
const LATIN: u128 = 1;

/// The kind of a word, by its first character.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WordKind {
    /// An ASCII uppercase letter.
    Alias,
    /// A lowercase letter, `_`, or another letter that starts identifiers.
    Identifier,
    /// An uppercase letter beyond ASCII: a name only an atom may have.
    Atom,
}

#[derive(Debug, PartialEq)]
pub struct Word {
    pub kind: WordKind,
    /// The name, with Elixir's normalization applied.
    pub name: String,
    /// The number of source characters it takes.
    pub length: usize,
    /// Whether every letter is ASCII.
    pub ascii: bool,
    /// Whether it holds `@`.
    pub at: bool,
    /// Whether it ends with `?` or `!`.
    pub punctuation: bool,
}

#[derive(Debug, PartialEq)]
pub enum WordError {
    /// The first character starts no word.
    Empty,
    /// The character at `offset` starts or continues no word, where Elixir
    /// reports an unexpected token; `wrong` holds the word read so far and
    /// that character, as Elixir's tokenizer holds them.
    Unexpected { offset: usize, wrong: Vec<char> },
    /// Characters of different scripts that no `_` separates: the word, in
    /// NFC as Elixir names it.
    MixedScript(String),
}

fn lookup(table: &[(u32, u32, u8)], c: char) -> Option<u128> {
    let point = c as u32;
    let index = table.partition_point(|&(_, last, _)| last < point);
    let &(first, _, set) = table.get(index)?;
    (first <= point).then(|| tables::SCRIPTSETS[usize::from(set)])
}

/// The scriptset of a character beyond ASCII that starts or continues words.
fn class(c: char) -> Option<u128> {
    lookup(tables::START, c)
        .or_else(|| lookup(tables::UPPER, c))
        .or_else(|| lookup(tables::CONTINUE, c))
}

fn normalized(c: char) -> Option<(char, u128)> {
    let &(_, to, set) = tables::NORMALIZE_START
        .iter()
        .find(|&&(from, _, _)| from == c as u32)?;
    Some((char::from_u32(to)?, tables::SCRIPTSETS[usize::from(set)]))
}

/// Whether `c` can start a word.
pub fn starts(c: char) -> bool {
    c.is_ascii_alphabetic()
        || c == '_'
        || lookup(tables::UPPER, c).is_some()
        || lookup(tables::START, c).is_some()
        || normalized(c).is_some()
}

/// The scriptset Elixir gives a character inside a word, when checking that
/// each `_`-separated chunk keeps to one script.
pub(super) fn scriptset(c: char) -> u128 {
    if c.is_ascii_alphabetic() {
        LATIN
    } else if c == '_' || c.is_ascii_digit() {
        tables::TOP
    } else {
        class(c).unwrap_or(tables::TOP)
    }
}

/// The NFC quick check: no character marked No or Maybe, and combining
/// classes in canonical order, so NFC leaves the text as it is.
fn normalized_already(name: &str) -> bool {
    let mut last = 0;
    for c in name.chars() {
        let point = c as u32;
        let index = tables::NFC_NOT_YES.partition_point(|&(_, last)| last < point);
        if tables::NFC_NOT_YES
            .get(index)
            .is_some_and(|&(first, _)| first <= point)
        {
            return false;
        }
        let index = tables::COMBINING.partition_point(|&(_, last, _)| last < point);
        let class = match tables::COMBINING.get(index) {
            Some(&(first, _, class)) if first <= point => class,
            _ => 0,
        };
        if class != 0 && last > class {
            return false;
        }
        last = class;
    }
    true
}

/// The word at the start of `chars`.
pub fn word(chars: &[char]) -> Result<Word, WordError> {
    let &head = chars.first().ok_or(WordError::Empty)?;
    let (kind, first, mut ascii, mut set) = if head.is_ascii_uppercase() {
        (WordKind::Alias, head, true, LATIN)
    } else if head.is_ascii_lowercase() {
        (WordKind::Identifier, head, true, LATIN)
    } else if head == '_' {
        (WordKind::Identifier, head, true, tables::TOP)
    } else if let Some(set) = lookup(tables::UPPER, head) {
        (WordKind::Atom, head, false, set)
    } else if let Some(set) = lookup(tables::START, head) {
        (WordKind::Identifier, head, false, set)
    } else if let Some((to, set)) = normalized(head) {
        (WordKind::Identifier, to, false, set)
    } else {
        return Err(WordError::Empty);
    };
    let mut name = String::from(first);
    let (mut at, mut punctuation, mut length) = (false, false, 1);
    while let Some(&c) = chars.get(length) {
        match c {
            // `?` and `!` end a word.
            '?' | '!' => {
                name.push(c);
                length += 1;
                punctuation = true;
                break;
            }
            '@' => at = true,
            c if c.is_ascii_alphabetic() => set &= LATIN,
            c if c == '_' || c.is_ascii_digit() => {}
            c if c.is_ascii() => break,
            c => {
                ascii = false;
                match (class(c), normalized(c)) {
                    (Some(class), _) => set &= class,
                    (None, Some((to, class))) => {
                        name.push(to);
                        set &= class;
                        length += 1;
                        continue;
                    }
                    (None, None) => {
                        let mut wrong: Vec<char> = name.chars().collect();
                        wrong.push(c);
                        return Err(WordError::Unexpected {
                            offset: length,
                            wrong,
                        });
                    }
                }
            }
        }
        name.push(c);
        length += 1;
    }
    if !ascii {
        if !normalized_already(&name) {
            // Elixir names the word by its NFC; its scripts are those of
            // the characters as written, and the chunks are checked in NFC.
            name = super::nfc::nfc(&name);
        }
        // A word may mix scripts only across `_`, each chunk keeping to one.
        let single =
            |chunk: &str| chunk.chars().fold(tables::TOP, |set, c| set & scriptset(c)) != 0;
        if set == 0 && !name.split('_').all(single) {
            return Err(WordError::MixedScript(name));
        }
    }
    Ok(Word {
        kind,
        name,
        length,
        ascii,
        at,
        punctuation,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Result<Word, WordError> {
        word(&text.chars().collect::<Vec<_>>())
    }

    #[test]
    fn reads_words_as_string_tokenizer_does() {
        let caf = read("caf\u{e9} + 1").unwrap();
        assert_eq!(
            (caf.kind, caf.name.as_str(), caf.length, caf.ascii),
            (WordKind::Identifier, "caf\u{e9}", 4, false)
        );
        let atom = read("\u{c9}clair").unwrap();
        assert_eq!(
            (atom.kind, atom.name.as_str()),
            (WordKind::Atom, "\u{c9}clair")
        );
        let alias = read("Foo.Bar").unwrap();
        assert_eq!(
            (alias.kind, alias.name.as_str(), alias.length),
            (WordKind::Alias, "Foo", 3)
        );
        let asked = read("ok?x").unwrap();
        assert_eq!((asked.name.as_str(), asked.punctuation), ("ok?", true));
        // MICRO SIGN becomes GREEK SMALL LETTER MU.
        assert_eq!(read("\u{b5}s").unwrap().name, "\u{3bc}s");
    }

    #[test]
    fn rejects_what_string_tokenizer_rejects() {
        assert_eq!(read("1a"), Err(WordError::Empty));
        // A character that continues no word, right after one.
        assert_eq!(
            read("a\u{2192}b"),
            Err(WordError::Unexpected {
                offset: 1,
                wrong: vec!['a', '\u{2192}']
            })
        );
        // Latin and Cyrillic in one chunk mix scripts; across `_` they may.
        assert_eq!(
            read("a\u{430}"),
            Err(WordError::MixedScript("a\u{430}".to_owned()))
        );
        assert!(read("a_\u{430}").is_ok());
        // A combining mark composes with the letter before, under NFC, and
        // the length stays that of the characters as written.
        let composed = read("e\u{301}").unwrap();
        assert_eq!((composed.name.as_str(), composed.length), ("\u{e9}", 2));
    }
}
