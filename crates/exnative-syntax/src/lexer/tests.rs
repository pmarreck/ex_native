//! Unit tests of the tokenizer: token kinds, positions and spacing, the
//! placing of its errors, and how it reads names, charlists, escapes and
//! separators.

use super::messages::{ATOM_ENCODING, ATOM_LENGTH};
use super::{Kind, Token, tokenize, tokenize_with_warnings, warnings};
use crate::errors::Message;
use crate::parse::{Options, ParseError, string_to_quoted};

fn kinds(source: &str) -> Vec<Kind> {
    tokenize(source)
        .unwrap()
        .into_iter()
        .map(|token| token.kind)
        .collect()
}

#[test]
fn tokenizes_a_small_module() {
    assert_eq!(
        kinds("defmodule Hello do\n  def main(), do: IO.puts(\"hi\")\nend\n"),
        vec![
            Kind::Identifier("defmodule".into()),
            Kind::Alias("Hello".into()),
            Kind::Do,
            Kind::Separator {
                newlines: 1,
                count: 1,
                eol: true,
                semicolon: false,
                after_semicolon: 0
            },
            Kind::Identifier("def".into()),
            Kind::Identifier("main".into()),
            Kind::OpenParen,
            Kind::CloseParen,
            Kind::Comma,
            Kind::KeywordKey("do".into()),
            Kind::Alias("IO".into()),
            Kind::Dot,
            Kind::Identifier("puts".into()),
            Kind::OpenParen,
            Kind::String("hi".into()),
            Kind::CloseParen,
            Kind::Separator {
                newlines: 1,
                count: 1,
                eol: true,
                semicolon: false,
                after_semicolon: 0
            },
            Kind::End,
            Kind::Separator {
                newlines: 1,
                count: 1,
                eol: true,
                semicolon: false,
                after_semicolon: 0
            },
            Kind::Eof,
        ]
    );
}

#[test]
fn records_positions_and_spacing() {
    let tokens = tokenize("a  + b").unwrap();
    assert_eq!(
        (tokens[1].line, tokens[1].column, tokens[1].space_before),
        (1, 4, true)
    );
    assert_eq!((tokens[0].column, tokens[0].space_before), (1, false));
}

/// The line and column of the syntax error `source` gives.
fn error_at(source: &str) -> (usize, usize) {
    let Err(ParseError::Syntax(error)) = tokenize(source) else {
        panic!("no syntax error for {source:?}");
    };
    let (line, Some(column)) = error.position().unwrap() else {
        panic!("no column in {error}");
    };
    (line, column)
}

#[test]
fn places_tokenizer_errors_as_elixir_does() {
    // Each position is the one pinned Elixir's Code.string_to_quoted/2
    // reports. An unterminated string, atom or function name is placed at
    // its opening quote; a heredoc at its opening delimiter, and text
    // after that delimiter just past it; a sigil's contents at their
    // delimiter, and its name or delimiter at the `~`.
    let cases = [
        ("\"abc", (1, 1)),
        ("x \"abc", (1, 3)),
        (":\"abc", (1, 2)),
        ("a.\"abc", (1, 3)),
        ("\"\"\"\nabc", (1, 1)),
        ("x '''y\n'''", (1, 6)),
        ("~s(abc\ndef", (1, 3)),
        ("~s\"\"\"abc", (1, 6)),
        ("~s\"\"\"\nabc", (1, 3)),
        ("~sab", (1, 1)),
        ("~s\\", (1, 1)),
        // Escapes apply once the string is read: an unterminated string
        // comes first, then an error in an interpolation, and the escape
        // is placed after the quote of text, at the `:` of an atom and at
        // the quote of a function name.
        ("\"\\x", (1, 1)),
        ("\"a\\x#{1}\"", (1, 2)),
        ("\"\\x#{\"\\u\"}\"", (1, 7)),
        (":\"\\x\"", (1, 1)),
        ("a.'\\xg'", (1, 3)),
        // A quoted atom is never a keyword key.
        (":\"a\": 1", (1, 5)),
        // A character that starts no token, and a backslash at the end.
        ("x \\ y", (1, 3)),
        ("a\\", (1, 2)),
        ("x ~", (1, 3)),
        // A forbidden character in text is placed at the character, a
        // combining sequence counting one column, before a later
        // missing delimiter or invalid escape; in interpolated code it
        // is an unexpected character.
        ("\"ab\u{202A}", (1, 4)),
        ("x \"a\u{202A}\\x\"", (1, 5)),
        ("\"\"\"\nab\u{202A}\n\"\"\"", (2, 3)),
        ("\"e\u{301}\u{202A}\"", (1, 3)),
        ("~s(a\u{2028})", (1, 5)),
        (":\"a\u{202A}\"", (1, 4)),
        ("\"a#{1 \u{202A}}\"", (1, 7)),
        // An unexpected character in an identifier is placed counting
        // from where the token starts, the `:` of an atom.
        (":foo\u{1DC}", (1, 4)),
        ("foo\u{1DC}", (1, 4)),
        // An identifier that mixes scripts is placed at its last
        // character when Elixir can suggest a simpler spelling (Greek
        // alpha and Cyrillic a look Latin) and at its start otherwise
        // (Cyrillic de does not), counting an atom from its `:`.
        ("a\u{3B1}", (1, 2)),
        (":\u{430}bc", (1, 3)),
        ("x = a\u{434}", (1, 5)),
        (":a\u{434}", (1, 1)),
    ];
    for (source, at) in cases {
        assert_eq!(error_at(source), at, "{source:?}");
    }
    // A character literal may be a forbidden character.
    assert!(tokenize("?\u{202A}").is_ok());
    // At the end of the input Elixir drops an incomplete sigil.
    let tokens = tokenize("x ~s").unwrap();
    assert!(matches!(tokens[0].kind, Kind::Identifier(ref name) if name == "x"));
    assert!(tokens[1..].iter().all(|token| token.kind == Kind::Eof));
}

#[test]
fn reads_fn_after_a_dot_as_a_name_before_do() {
    // After a `.`, `fn` names a call, so a `do` after it opens a block
    // and Elixir reports its missing `end` (found by the enumeration:
    // `. fn do`); `do` right after the keyword `fn` is an error.
    let message = |source: &str| match tokenize(source) {
        Err(ParseError::Syntax(error)) => error.to_string(),
        other => panic!("no syntax error for {source:?}: {other:?}"),
    };
    assert_eq!(message(". fn do\n"), "missing terminator: end at 1:6");
    assert!(
        message("fn do\n").starts_with("unexpected reserved word: do"),
        "{}",
        message("fn do\n")
    );
}

#[test]
fn keeps_a_charlists_bytes_for_the_parser_to_read() {
    // As in Elixir, `'\xC3\xA9\u{e9}'` is the bytes C3 A9 C3 A9, which the
    // parser reads as UTF-8, [233, 233]. Bytes that are not UTF-8 tokenize:
    // Elixir's parser reports them (`build_list_string/2`).
    let tokens = tokenize("'\\xC3\\xA9\u{e9}'").unwrap();
    assert!(matches!(
        &tokens[0].kind,
        Kind::Charlist { bytes, parts, .. } if bytes == &[0xC3, 0xA9, 0xC3, 0xA9] && parts.is_empty()
    ));
    assert!(tokenize("'\\xFF'").is_ok());
}

/// The position, message and token of the error parsing `source`.
fn whole_error(source: &str) -> (usize, usize, String, String) {
    let Err(ParseError::Syntax(error)) = string_to_quoted(source, "nofile", Options::default())
    else {
        panic!("no syntax error for {source:?}");
    };
    let (line, Some(column)) = error.position().unwrap() else {
        panic!("no column in {error}");
    };
    let Message::Text(message) = &error.message else {
        panic!("a message with a suffix for {source:?}");
    };
    (line, column, message.clone(), error.token.clone())
}

#[test]
fn reports_atoms_and_charlists_that_are_not_utf8_as_elixir_does() {
    // Elixir's errors, as Code.string_to_quoted/1 returns them: the atom's
    // at its `:`, the key's and the function name's at the quote, the
    // charlist's at its quote with the message alone.
    let atom = ATOM_ENCODING;
    assert_eq!(
        whole_error(":\"ab\\xFFcd\"\n"),
        (
            1,
            1,
            atom.into(),
            "invalid encoding starting at <<255, 99, 100>>".into()
        )
    );
    assert_eq!(
        whole_error(":'\\xFF'\n"),
        (
            1,
            1,
            atom.into(),
            "invalid encoding starting at <<255>>".into()
        )
    );
    assert_eq!(
        whole_error("[\"\\xFF\": 1]\n"),
        (
            1,
            2,
            atom.into(),
            "invalid encoding starting at <<255>>".into()
        )
    );
    assert_eq!(
        whole_error("a.\"b\\xE2\\x82\"\n"),
        (
            1,
            3,
            atom.into(),
            "incomplete encoding starting at <<226, 130>>".into()
        )
    );
    assert_eq!(
        whole_error("'a\\xE2\\x82'\n"),
        (
            1,
            1,
            "incomplete encoding starting at <<226, 130>>".into(),
            "'".into()
        )
    );
}

#[test]
fn limits_a_sigils_name_as_an_atom_once_its_contents_are_read() {
    // `sigil_` and a name of 250 letters is past the 255 an atom allows;
    // an unterminated sigil reports its contents first.
    let name = "A".repeat(250);
    assert_eq!(
        whole_error(&format!("~{name}(x)abc\n")),
        (1, 1, ATOM_LENGTH.into(), format!("sigil_{name}"))
    );
    assert!(
        string_to_quoted(
            &format!("~{}\"x\"\n", &name[1..]),
            "nofile",
            Options::default()
        )
        .is_ok()
    );
    let (_, _, message, _) = whole_error(&format!("~{name}(x\n"));
    assert!(message.starts_with("missing terminator"), "{message}");
}

#[test]
fn opens_no_heredoc_after_a_dot_or_colon() {
    // Elixir reads `"""` there as an empty name or atom and a quote.
    let tokens = tokenize("foo.\n\"\"\"x\"").unwrap();
    let first = tokens
        .iter()
        .find(|token| matches!(token.kind, Kind::String(_)));
    assert_eq!(
        first.map(|token| &token.kind),
        Some(&Kind::String(Vec::new()))
    );
    let tokens = tokenize(":\"\"\"x\"").unwrap();
    assert_eq!(tokens[0].kind, Kind::Atom(String::new()));
    // Elsewhere three quotes open a heredoc.
    let tokens = tokenize("\"\"\"\nx\n\"\"\"").unwrap();
    assert!(matches!(tokens[0].kind, Kind::String(ref text) if text == b"x\n"));
}

#[test]
fn reads_byte_escapes_as_bytes() {
    // `\xFF` is one byte, not a character: Elixir's `<<255>>`.
    let tokens = tokenize("\"a\\xFF\"").unwrap();
    assert_eq!(tokens[0].kind, Kind::String(vec![b'a', 0xFF]));
}

/// The separator between `a` and `b` in `source`.
fn separator(source: &str) -> Token {
    tokenize(source)
        .unwrap()
        .into_iter()
        .find(|token| matches!(token.kind, Kind::Separator { .. }))
        .unwrap()
}

#[test]
fn counts_separator_newlines_as_elixir_reports_them() {
    // Newlines after `a`: counted from the first.
    assert_eq!(
        separator("a\n\nb").kind,
        Kind::Separator {
            newlines: 2,
            count: 2,
            eol: true,
            semicolon: false,
            after_semicolon: 0
        }
    );
    // A comment line starts the count again.
    assert_eq!(
        separator("a\n# c\n\nb").kind,
        Kind::Separator {
            newlines: 3,
            count: 2,
            eol: true,
            semicolon: false,
            after_semicolon: 0
        }
    );
    // A `;`-led separator counts the newlines after it.
    assert_eq!(
        separator("a;\n\nb").kind,
        Kind::Separator {
            newlines: 2,
            count: 2,
            eol: false,
            semicolon: true,
            after_semicolon: 2
        }
    );
    assert_eq!(
        separator("a; b").kind,
        Kind::Separator {
            newlines: 0,
            count: 0,
            eol: false,
            semicolon: true,
            after_semicolon: 0
        }
    );
    // A newline-led separator stops counting at its `;`.
    assert_eq!(
        separator("a\n;\nb").kind,
        Kind::Separator {
            newlines: 2,
            count: 1,
            eol: true,
            semicolon: true,
            after_semicolon: 1
        }
    );
    // Newlines after the `;` count on their own too.
    assert_eq!(
        separator("a\n;\n\nb").kind,
        Kind::Separator {
            newlines: 3,
            count: 1,
            eol: true,
            semicolon: true,
            after_semicolon: 2
        }
    );
}

#[test]
fn positions_the_newline_after_a_comment_at_its_hash() {
    let token = separator("a  # note\nb");
    assert_eq!((token.line, token.column), (1, 4));
    let token = separator("a\nb");
    assert_eq!((token.line, token.column), (1, 2));
}

#[test]
fn counts_string_columns_in_grapheme_clusters() {
    // `e` with a combining acute accent is one column, so `x` is at 8
    // (counting code points would put it at 9).
    let tokens = tokenize("f(\"e\u{301}\", x)").unwrap();
    let x = tokens
        .iter()
        .find(|token| token.kind == Kind::Identifier("x".into()))
        .unwrap();
    assert_eq!(x.column, 8);
}

#[test]
fn applies_a_backslash_a_prepend_character_takes_as_elixir_does() {
    // A Prepend character (U+0600) takes the backslash after it into its
    // grapheme cluster, so Elixir reads what follows as if no backslash came
    // before; the backslash then escapes it when Elixir unescapes the text.
    // The values are pinned Elixir's.
    let string = |source: &str| match &tokenize(source).unwrap()[0].kind {
        Kind::String(text) => String::from_utf8(text.clone()).unwrap(),
        other => panic!("{source:?} gave {other:?}"),
    };
    assert_eq!(string("\"x\u{600}\\n\""), "x\u{600}\n");
    assert_eq!(string("\"x\u{600}\\x41\""), "x\u{600}A");
    assert_eq!(string("\"x\u{600}\\u{41}\""), "x\u{600}A");
    assert_eq!(string("\"x\u{600}\\q\""), "x\u{600}q");
    assert_eq!(string("\"x\u{600}\\\u{301}\""), "x\u{600}\u{301}");
    assert_eq!(string("\"x\u{600}\\\ny\""), "x\u{600}y");
    assert_eq!(string("\"x\u{600}\\\r\ny\""), "x\u{600}y");
    // Before the closing quote the backslash escapes nothing.
    assert_eq!(string("\"x\u{600}\\\""), "x\u{600}\\");
    // Elixir reads an escaped quote as the quote, which it escapes.
    assert_eq!(string("\"x\u{600}\\\\\"y\""), "x\u{600}\"y");
    // It escapes another backslash, and what follows is text.
    assert_eq!(string("\"x\u{600}\\\\n\""), "x\u{600}\\n");
    assert_eq!(string("\"x\u{600}\\\\#{1}\""), "x\u{600}\\#{1}");
    assert_eq!(string("\"x\u{600}\\\\\ny\""), "x\u{600}\\\ny");
    assert_eq!(string("\"x\u{600}\\\\\r\ny\""), "x\u{600}\\\r\ny");
}

#[test]
fn warns_of_an_escaped_closing_delimiter_in_an_uppercase_sigil() {
    let warned = |source: &str| {
        tokenize_with_warnings(source)
            .unwrap()
            .1
            .into_iter()
            .map(|warning| (warning.line, warning.column, warning.message))
            .collect::<Vec<_>>()
    };
    // At the backslash, as Elixir places it; a lowercase sigil escapes its
    // closing delimiter without one.
    assert_eq!(
        warned("v = ~S(x\\))"),
        vec![(1, Some(9), warnings::escaped_uppercase_sigil_close(')'))]
    );
    assert_eq!(
        warned("~S|a\\|b|"),
        vec![(1, Some(5), warnings::escaped_uppercase_sigil_close('|'))]
    );
    assert!(warned("v = ~s(x\\))").is_empty());
}
