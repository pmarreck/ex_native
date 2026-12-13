//! The tokenizer's errors for an atom past Elixir's length limit, a
//! backslash at the end of the input, a character beyond U+FFFF and an
//! unterminated interpolation, each as pinned Elixir reports it (found by
//! the character mutation seeds 161 to 200), for code interpolated in a
//! quoted name after a dot (character seed 765), and for an alias holding
//! characters NFC composes (character seed 1064).

use super::messages::{ALIAS, ATOM_LENGTH, ESCAPE_AT_END, INTERPOLATION_IN_CALL};
use super::tokenize;
use crate::errors::{Message, SyntaxError};
use crate::parse::ParseError;
use crate::term::{Integer, Term};

pub(super) fn error(source: &str) -> SyntaxError {
    match tokenize(source) {
        Err(ParseError::Syntax(error)) => error,
        other => panic!("no syntax error for {source:?}: {other:?}"),
    }
}

pub(super) fn field(error: &SyntaxError, name: &str) -> usize {
    error
        .meta
        .iter()
        .find_map(|(key, value)| match value {
            Term::Integer(Integer::Small(value)) if *key == name => usize::try_from(*value).ok(),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no {name} in {error:?}"))
}

/// The error's line, column, message and token.
pub(super) fn described(source: &str) -> (usize, usize, String, String) {
    let error = error(source);
    let Message::Text(message) = &error.message else {
        panic!("a message in two parts for {source:?}");
    };
    (
        field(&error, "line"),
        field(&error, "column"),
        message.clone(),
        error.token.clone(),
    )
}

// The wording is Elixir's, in messages.rs; the corpus cases compare it
// with pinned Elixir's own errors.
const LIMIT: &str = ATOM_LENGTH;

#[test]
fn rejects_atoms_past_the_length_limit() {
    let a = |n: usize| "a".repeat(n);
    // An identifier's atom may hold 255 characters, whatever their bytes;
    // the error sits where the word starts, the `:` of an atom.
    for (source, column, token) in [
        (format!("x = :{}", a(256)), 5, a(256)),
        (format!("x = {}", a(256)), 5, a(256)),
        (format!("x = {}", "A".repeat(256)), 5, "A".repeat(256)),
        (format!("[{}: 1]", a(256)), 2, a(256)),
    ] {
        assert_eq!(
            described(&source),
            (1, column, LIMIT.to_owned(), token),
            "{source:?}"
        );
    }
    for source in [
        format!("x = :{}", a(255)),
        format!("x = {}", a(255)),
        format!("x = {}", "é".repeat(200)),
    ] {
        assert!(tokenize(&source).is_ok(), "{source:?}");
    }
    // Quoted text counts its UTF-8 bytes: at the `:` of an atom, the quote
    // of a keyword key and the quote of a function name.
    let e128 = "é".repeat(128);
    for (source, column, token) in [
        (format!("x = :\"{}\"", a(256)), 5, a(256)),
        (format!("x = :\"{e128}\""), 5, e128.clone()),
        (format!("x = :'{}'", a(256)), 5, a(256)),
        (format!("[\"{}\": 1]", a(256)), 2, a(256)),
        (format!("x.\"{}\"()", a(256)), 3, a(256)),
        (format!("x.\"{}\"", a(256)), 3, a(256)),
    ] {
        assert_eq!(
            described(&source),
            (1, column, LIMIT.to_owned(), token),
            "{source:?}"
        );
    }
    assert!(tokenize(&format!("x = :\"{}\"", a(255))).is_ok());
}

#[test]
fn reports_a_backslash_at_the_end_of_the_input() {
    let at_end = ESCAPE_AT_END.to_owned();
    for source in ["x \\", "x \\\n", "x \\\r\n"] {
        assert_eq!(
            described(source),
            (1, 3, at_end.clone(), String::new()),
            "{source:?}"
        );
    }
    // A space after it makes it an unexpected token.
    let (_, _, message, token) = described("x \\ \n");
    assert_eq!(
        (message.as_str(), token.as_str()),
        ("unexpected token: ", "\"\\\" (column 3, code point U+005C)")
    );
}

#[test]
fn writes_code_points_beyond_u_ffff_as_erlang_does() {
    // `~4.16.0B` fills a field too narrow for its value with asterisks.
    assert_eq!(described("x 👾").3, "\"👾\" (column 3, code point U+****)");
    assert_eq!(described("x ☃").3, "\"☃\" (column 3, code point U+2603)");
}

#[test]
fn ends_an_unterminated_interpolation_at_its_hash() {
    let missing = |what: &str| {
        format!("missing interpolation terminator: \"}}\" (for {what} starting at line 1)")
    };
    for (source, end, what) in [
        ("\"abc #{x", (1, 6), "string"),
        ("\"abc #{x\ny", (1, 6), "string"),
        ("\"\"\"\nabc #{x\n", (2, 5), "heredoc"),
    ] {
        let error = error(source);
        assert_eq!(
            (field(&error, "end_line"), field(&error, "end_column")),
            end,
            "{source:?}"
        );
        assert_eq!(error.message, Message::Text(missing(what)), "{source:?}");
    }
    // A delimiter opened in the code and left open is missing first.
    let error = error("\"abc #{(x");
    assert_eq!(
        error.message,
        Message::Text("missing terminator: )".to_owned())
    );
    let place = ["line", "column", "end_line", "end_column"].map(|name| field(&error, name));
    assert_eq!(place, [1, 8, 1, 10]);
}

#[test]
fn reads_code_interpolated_after_a_dot_afresh() {
    // Elixir tokenizes the code of an interpolation afresh, so the `.`
    // before a quoted function name or atom is not a `.` before the code:
    // a quote there opens a string, not another function name.
    for (source, quote, column) in [
        ("a.\"b#{\"\n", '"', 7),
        ("a.\"b#{'\n", '\'', 7),
        ("a.'b#{\"\n", '"', 7),
        ("a.:\"b#{\"\n", '"', 8),
    ] {
        let error = error(source);
        assert_eq!(
            error.message,
            Message::Text(format!(
                "missing terminator: {quote} (for string starting at line 1)"
            )),
            "{source:?}"
        );
        assert_eq!(
            (field(&error, "line"), field(&error, "column")),
            (1, column),
            "{source:?}"
        );
    }
    // And `<<` there opens a binary, not an operator named after the dot,
    // so the name's interpolation is the error, at its quote.
    assert_eq!(
        described("a.\"b#{<<x>>}\"\n"),
        (1, 3, INTERPOLATION_IN_CALL.to_owned(), "\"".to_owned())
    );
}

#[test]
fn names_an_alias_by_its_nfc() {
    // Elixir puts a word that is not all ASCII letters in NFC before it
    // rejects it as an alias, so the character it names and the token are
    // the composed ones: Ị (U+1ECA) from I and U+0323, é from e and
    // U+0301. Digits and punctuation still come first.
    let alias = |c: char, code: &str| {
        format!("invalid character \"{c}\" (code point U+{code}) in {ALIAS}: ")
    };
    for (source, column, message, token) in [
        (
            "x = I\u{323}\u{307}\n",
            5,
            alias('\u{1eca}', "1ECA"),
            "\u{1eca}\u{307}",
        ),
        ("Ae\u{301}x\n", 1, alias('\u{e9}', "00E9"), "A\u{e9}x"),
        ("A\u{301}\n", 1, alias('\u{c1}', "00C1"), "\u{c1}"),
        ("A1e\u{301}\n", 1, alias('1', "0031"), "A1\u{e9}"),
        ("Foo?\n", 1, alias('?', "003F"), "Foo?"),
    ] {
        assert_eq!(
            described(source),
            (1, column, message, token.to_owned()),
            "{source:?}"
        );
    }
}
