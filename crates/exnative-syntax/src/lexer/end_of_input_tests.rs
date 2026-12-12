//! What the tokenizer reports where the input ends right after a token: a
//! `?` with no character after it, a keyword's `:` with no whitespace after
//! it, a delimiter left open after a comment, after a dot and a comment, or
//! after an incomplete sigil, and a sigil whose delimiter is a carriage
//! return, each as pinned Elixir reports it (found by comparing every input
//! of up to three characters with Elixir's parse: the character runs of
//! tests/parser/characters.lua).

use super::limits_tests::{described, error, field};
use super::messages::{SIGIL_DELIMITER, UNEXPECTED_TOKEN, sigil_delimiter};
use super::{Kind, tokenize};

/// Where the input `source` ends, as its missing terminator places it.
fn missing_at(source: &str) -> (usize, usize) {
    let error = error(source);
    (field(&error, "end_line"), field(&error, "end_column"))
}

/// Elixir's unexpected token `c` at `column` of the first line.
fn unexpected(c: char, column: usize) -> (usize, usize, String, String) {
    let code = u32::from(c);
    (
        1,
        column,
        UNEXPECTED_TOKEN.to_owned(),
        format!("\"{c}\" (column {column}, code point U+{code:04X})"),
    )
}

#[test]
fn reports_a_question_mark_that_ends_the_input_as_an_unexpected_token() {
    for (source, column) in [("?", 1), ("x = ?", 5), ("f(?", 3), ("[1, ?", 5)] {
        assert_eq!(described(source), unexpected('?', column), "{source:?}");
    }
    // `?\` there is the backslash, and `?` before a newline the newline.
    for (source, code) in [("x = ?\\", 92), ("x = ?\n", 10)] {
        let tokens = tokenize(source).unwrap();
        assert_eq!(
            tokens[2].kind,
            Kind::Integer(i64::from(code).into()),
            "{source:?}"
        );
    }
}

#[test]
fn reads_no_keyword_whose_colon_ends_the_input() {
    // A keyword's `:` needs whitespace after it; at the end of the input
    // the `:` stands alone, which Elixir rejects at its own column, after
    // a name, an alias, quoted text, an operator or a reserved word.
    for (source, column) in [
        ("a:", 2),
        ("x = a:", 6),
        ("A:", 2),
        ("a?:", 3),
        ("\"a\":", 4),
        ("'a':", 4),
        ("!:", 2),
        ("&&:", 3),
        ("do:", 3),
        ("when:", 5),
    ] {
        assert_eq!(described(source), unexpected(':', column), "{source:?}");
    }
    // Whitespace after it, a newline included, makes the keyword.
    for source in ["a: ", "a:\n", "a:\r\n", "\"a\":\t", "!: "] {
        let tokens = tokenize(source).unwrap();
        assert!(
            matches!(tokens[0].kind, Kind::KeywordKey(_)),
            "{source:?}: {:?}",
            tokens[0].kind
        );
    }
}

#[test]
fn ends_the_input_after_a_comment_at_its_hash() {
    // Elixir does not advance its column through a comment, so a delimiter
    // left open before one that ends the input is missing at its `#`, in
    // interpolated code too; a newline after the comment moves on.
    for (source, end) in [
        ("(# abc", (1, 2)),
        ("( # abc", (1, 3)),
        ("(1 # abc", (1, 4)),
        ("(x.y # c", (1, 6)),
        ("fn # c", (1, 4)),
        ("x do # c", (1, 6)),
        ("[1, # x\n# y", (2, 1)),
        ("\"#{( # c", (1, 6)),
        ("(# abc\n", (2, 1)),
        ("(\r\n# c", (2, 1)),
    ] {
        assert_eq!(missing_at(source), end, "{source:?}");
    }
}

#[test]
fn ends_the_input_after_a_dot_and_a_comment_at_column_one() {
    // Elixir's tokenize_dot/6 goes on after a comment at the first column,
    // expecting the newline that ends it, and the input may end there.
    for (source, end) in [
        ("(.#", (1, 1)),
        ("(. # c", (1, 1)),
        ("(x.# c", (1, 1)),
        ("(x. # c", (1, 1)),
        ("(.\n# c", (2, 1)),
        ("(.", (1, 3)),
    ] {
        assert_eq!(missing_at(source), end, "{source:?}");
    }
}

#[test]
fn ends_the_input_after_an_incomplete_sigils_name() {
    // Elixir drops a sigil the input ends in after its name, having read
    // the name.
    for (source, end) in [("(~a", (1, 4)), ("[~ABC", (1, 6)), ("{~Z9", (1, 5))] {
        assert_eq!(missing_at(source), end, "{source:?}");
    }
    assert!(tokenize("~a").is_ok());
}

#[test]
fn rejects_a_carriage_return_as_a_sigils_delimiter() {
    // Elixir rejects the delimiter before reading any text, so a CR before
    // no LF is no line break in a string there; the error sits at the `~`
    // and names the CR at its own column.
    for (source, column, at) in [
        ("~a\r", 1, 3),
        ("~A\rb", 1, 3),
        ("x = ~s\r", 5, 7),
        ("~a\r\n", 1, 3),
    ] {
        assert_eq!(
            described(source),
            (
                1,
                column,
                SIGIL_DELIMITER.to_owned(),
                sigil_delimiter('\r', at)
            ),
            "{source:?}"
        );
    }
}
