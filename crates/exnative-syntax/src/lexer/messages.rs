// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the error messages of Elixir's
// lib/elixir/src/elixir_tokenizer.erl, lib/elixir/src/elixir_interpolation.erl
// and lib/elixir/unicode/tokenizer.ex.

//! The text of pinned Elixir's tokenizer errors, as its tokenizer, its
//! string interpolation and String.Tokenizer write them. The tokenizer
//! itself decides which error applies and where; this module holds only
//! Elixir's wording.

use super::identifier_tables as tables;

/// The message of most errors at a character (`unexpected_token/5`).
pub(super) const UNEXPECTED_TOKEN: &str = "unexpected token: ";

/// The message of an `end`, or another reserved word, out of place.
pub(super) const UNEXPECTED_RESERVED_WORD: &str = "unexpected reserved word: ";

/// The token of `unexpected_token/5`: the character, quoted or named as
/// `handle_char/1` names it, its column and its code point.
pub(super) fn unexpected_token(c: char, column: usize) -> String {
    let named = match c {
        '\0' => Some("null byte"),
        '\u{7}' => Some("alert"),
        '\u{8}' => Some("backspace"),
        '\u{7F}' => Some("delete"),
        '\u{1B}' => Some("escape"),
        '\u{C}' => Some("form feed"),
        '\n' => Some("newline"),
        '\r' => Some("carriage return"),
        ' ' => Some("space"),
        '\t' => Some("tab"),
        '\u{B}' => Some("vertical tab"),
        _ => None,
    };
    let what = named.map_or_else(|| format!("\"{c}\""), str::to_owned);
    format!(
        "{what} (column {column}, code point U+{})",
        code_point_field(c)
    )
}

/// A code point as Erlang's `~4.16.0B` writes it: four uppercase hex
/// digits, or `****` when it needs more, as `io_lib` fills a field too
/// narrow for its value with asterisks (so every character beyond U+FFFF).
fn code_point_field(c: char) -> String {
    match u32::from(c) {
        value @ 0..=0xFFFF => format!("{value:04X}"),
        _ => "****".to_owned(),
    }
}

/// `invalid_character_error/2`, for `c` in `what`.
pub(super) fn invalid_character(what: &str, c: char) -> String {
    format!(
        "invalid character \"{c}\" (code point U+{}) in {what}: ",
        code_point_field(c)
    )
}

/// An atom longer than 255 characters (from an identifier) or UTF-8 bytes
/// (from quoted text), `unsafe_to_atom/4`; the token is the atom's text.
pub(super) const ATOM_LENGTH: &str = "atom length must be less than system limit: ";

/// Quoted text whose escapes leave bytes that are not UTF-8, made an atom
/// (`unsafe_to_atom/4`); the token is the `UnicodeConversionError` message.
pub(super) const ATOM_ENCODING: &str = "invalid encoding in atom: ";

/// A backslash with nothing after it but, at most, a newline.
pub(super) const ESCAPE_AT_END: &str = "invalid escape \\ at end of file";

/// What an alias is, in the error for a character it may not hold.
pub(super) const ALIAS: &str = "alias (only ASCII characters, without punctuation, are allowed)";

/// A keyword whose `:` a space does not follow.
pub(super) const KEYWORD_WITHOUT_SPACE: &str = "keyword argument must be followed by space after: ";

/// A word Elixir reserves, as an atom or a keyword.
pub(super) const RESERVED_TOKEN: &str = "reserved token: ";

/// A float out of range or with a second exponent.
pub(super) const INVALID_FLOAT: &str = "invalid float number ";

/// An ASCII letter or `_` right after the number `text`; the token is the
/// character.
pub(super) fn after_number(c: char, text: &str) -> String {
    format!(
        "invalid character \"{c}\" after number {text}. If you intended to write a number, make sure to separate the number from the character (using comma, space, etc). If you meant to write a function name or a variable, note that identifiers in Elixir cannot start with numbers. Unexpected token: "
    )
}

/// A version control conflict marker; the token is the rest of its line.
pub(super) const VERSION_MARKER: &str =
    "found an unexpected version control marker, please resolve the conflicts: ";

/// A sigil name of more than one letter that starts lowercase.
pub(super) const SIGIL_NAME: &str = "invalid sigil name, it should be either a one-letter lowercase letter or an uppercase letter optionally followed by uppercase letters and digits, got: ";

/// A character that cannot open a sigil.
pub(super) const SIGIL_DELIMITER: &str = "invalid sigil delimiter: ";

/// The token of an invalid sigil delimiter `c` at `column`.
pub(super) fn sigil_delimiter(c: char, column: usize) -> String {
    format!(
        "\"{c}\" (column {column}, code point U+{}). The available delimiters are: //, ||, \"\", '', (), [], {{}}, <>",
        code_point_field(c)
    )
}

/// Interpolation in a function name after `.`; the token is the quote.
pub(super) const INTERPOLATION_IN_CALL: &str = "interpolation is not allowed when calling function/macro. Found interpolation in a call starting with: ";

/// Text after a heredoc's opening delimiter; the token is the delimiter.
pub(super) const HEREDOC_HEADER: &str =
    "heredoc allows only whitespace characters followed by a new line after opening ";

/// `\x` without two hexadecimal digits.
pub(super) const HEX_ESCAPE: &str =
    "invalid hex escape character, expected \\xHH where H is a hexadecimal digit";

/// `\u` without four digits or one to six in braces.
pub(super) const UNICODE_ESCAPE: &str =
    "invalid Unicode escape character, expected \\uHHHH or \\u{H*} where H is a hexadecimal digit";

/// `\u` digits, as written, that name no character.
pub(super) fn code_point(digits: &str) -> String {
    format!("invalid or reserved Unicode code point \\u{{{digits}}}")
}

/// What the tokenizer appends to an escape's message; the token is `\x` or
/// `\u`.
pub(super) const SYNTAX_ERROR_AFTER: &str = ". Syntax error after: ";

/// A bidirectional formatting control or a line break other than LF and
/// CRLF in a string or a comment: the message, its suffix in a string, and
/// the token, the character's escaped form.
pub(super) fn forbidden(c: char, in_string: bool) -> (String, Option<String>, String) {
    let token = format!("\\u{:04X}", u32::from(c));
    let what = match c {
        '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' => "bidirectional formatting character",
        _ => "line break character",
    };
    let place = if in_string { "string" } else { "comment" };
    let suffix = in_string.then(|| {
        format!(". If you want to use such character, use it in its escaped {token} form instead")
    });
    (format!("invalid {what} in {place}: "), suffix, token)
}

/// The input ended before `closing`.
pub(super) fn missing_terminator(closing: &str) -> String {
    format!("missing terminator: {closing}")
}

/// The input ended inside an interpolation.
pub(super) const MISSING_INTERPOLATION_TERMINATOR: &str = "missing interpolation terminator: \"}\"";

/// What `interpolation_format/7` appends: which text began where.
pub(super) fn starting_at(what: &str, line: usize) -> String {
    format!(" (for {what} starting at line {line})")
}

/// `(` right after the alias `alias`; the token is `(`.
pub(super) fn alias_paren(alias: &str) -> String {
    format!(
        "unexpected ( after alias {alias}. Function names and identifiers in Elixir start with lowercase characters or underscore. For example:\n\n    hello_world()\n    _starting_with_underscore()\n    numb3rs_are_allowed()\n    may_finish_with_question_mark?()\n    may_finish_with_exclamation_mark!()\n\nUnexpected token: "
    )
}

/// `%` and a space before `{`; the token is `{`.
pub(super) const MAP_SPACE: &str = "unexpected space between % and {\n\nIf you want to define a map, write %{...}, with no spaces.\nIf you want to define a struct, write %StructName{...}.\n\nSyntax error before: ";

/// `%(` or `%[`; the token is the two characters.
pub(super) const MAP_EXPECTED: &str = "expected %{ to define a map, got: ";

/// The hint for an `end` closing nothing, from the `end` on `line`
/// indented deeper than its `do`.
pub(super) fn end_hint(line: usize) -> String {
    format!(
        "\nhint: the \"end\" on line {line} may not have a matching \"do\" defined before it (based on indentation)"
    )
}

/// The hint for a missing terminator, from the `opener` on `line` that a
/// later one of the same kind, indented no deeper, followed.
pub(super) fn opener_hint(opener: &str, closer: &str, line: usize) -> String {
    format!(
        "\nhint: it looks like the \"{opener}\" on line {line} does not have a matching \"{closer}\""
    )
}

/// The message of an identifier that mixes scripts within a chunk.
pub(super) const MIXED_SCRIPT: &str = "invalid mixed-script identifier found: ";

/// Where Elixir points when it has no simpler spelling to suggest.
pub(super) const UNICODE_SYNTAX: &str =
    "\nSee https://hexdocs.pm/elixir/unicode-syntax.html for more information.";

/// The suffix of a mixed-script error: the scripts of each character of
/// `word` (its NFC), as `scriptset` gives them; a character in every
/// script lists none.
pub(super) fn mixed_script(word: &[char], scriptset: impl Fn(char) -> u128) -> String {
    let text: String = word.iter().collect();
    let breakdown: String = word
        .iter()
        .map(|&c| {
            let set = scriptset(c);
            let scripts = if set == tables::TOP {
                String::new()
            } else {
                let names: Vec<&str> = (0..tables::SCRIPT_NAMES.len())
                    .filter(|&bit| set >> bit & 1 == 1)
                    .map(|bit| tables::SCRIPT_NAMES[bit])
                    .collect();
                format!(" {{{}}}", names.join(","))
            };
            format!("  \\u{:04X} {c}{scripts}\n", u32::from(c))
        })
        .collect();
    format!(
        "\n\nMixed-script identifiers are not supported for security reasons. '{text}' is made of the following scripts:\n\n{breakdown}\nCharacters in identifiers from different scripts must be separated by underscore (_).\n"
    )
}
