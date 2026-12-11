// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from Elixir's
// lib/elixir/src/elixir_tokenizer.erl, lib/elixir/src/elixir_interpolation.erl
// and lib/elixir/unicode/tokenizer.ex.

//! The warnings of Elixir's tokenizer: their text, and when quotes around
//! a name are not needed.

pub(crate) const SINGLE_QUOTED_ATOM: &str =
    "single quotes around atoms are deprecated. Use double quotes instead";
pub(crate) const SINGLE_QUOTED_CALL: &str =
    "single quotes around calls are deprecated. Use double quotes instead";
pub(crate) const SINGLE_QUOTED_KEYWORD: &str =
    "single quotes around keywords are deprecated. Use double quotes instead";
pub(crate) const SINGLE_QUOTED_CHARLIST: &str = "using single-quoted strings to represent charlists is deprecated.\nUse ~c\"\" if you indeed want a charlist or use \"\" instead.\nYou may run \"mix format --migrate\" to change all single-quoted\nstrings to use the ~c sigil and fix this warning.";
pub(crate) const SINGLE_QUOTED_HEREDOC: &str = "single-quoted string represent charlists. Use ~c''' if you indeed want a charlist or use \"\"\" instead";

/// `is_unnecessary_quote/2`: whether quoted text, as written, is a name
/// that needs no quotes: what `String.Tokenizer.tokenize/1` reads whole as
/// an identifier of ASCII letters only, without `@`. That is a lowercase
/// letter or `_`, then letters, digits and `_`, and at most one `!` or `?`,
/// last.
pub(crate) fn unquoted_name(raw: &str) -> bool {
    let mut chars = raw.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_lowercase() || first == '_') {
        return false;
    }
    let rest: Vec<char> = chars.collect();
    let body = match rest.last() {
        Some('!' | '?') => &rest[..rest.len() - 1],
        _ => &rest[..],
    };
    body.iter().all(|c| c.is_ascii_alphanumeric() || *c == '_')
}

/// The atom `::` written `:::`.
pub(crate) const TRIPLE_COLON_ATOM: &str =
    "atom ::: must be written between quotes, as in :\"::\", to avoid ambiguity";

/// `maybe_warn_too_many_of_same_char/5`: one of `&&&`, `|||`, `^^^`, `+++`
/// and `---` directly before its own character, as in `&&&&`.
pub(crate) fn too_many_of_same_char(operator: &str, next: Option<char>) -> Option<String> {
    let first = operator.chars().next()?;
    let tripled = matches!(operator, "&&&" | "|||" | "^^^" | "+++" | "---");
    (tripled && next == Some(first)).then(|| {
        format!(
            "found \"{operator}\" followed by \"{first}\", please use a space between \"{operator}\" and the next \"{first}\""
        )
    })
}

/// `maybe_heredoc_warn/4`: a heredoc line indented less than the closing
/// delimiter (`quote` three times).
pub(crate) fn outdented_heredoc(quote: char) -> String {
    let marker = quote.to_string().repeat(3);
    format!(
        "outdented heredoc line. The contents inside the heredoc should be indented at the same level as the closing {marker}. The following is forbidden:\n\n    def text do\n      \"\"\"\n    contents\n      \"\"\"\n    end\n\nInstead make sure the contents are indented as much as the heredoc closing:\n\n    def text do\n      \"\"\"\n      contents\n      \"\"\"\n    end\n\nThe current heredoc line is indented too little"
    )
}

/// `extract/8` of `elixir_interpolation`: an uppercase sigil's closing
/// delimiter `close` escaped with a backslash, as in `~S(a\)b)`. Heredoc
/// sigils are not warned of.
pub(crate) fn escaped_uppercase_sigil_delimiter(close: char) -> String {
    format!(
        "using \\{close} to escape the closing of an uppercase sigil is deprecated, please use another delimiter or a lowercase sigil instead"
    )
}

/// The deprecation Elixir's tokenizer gives an operator it still reads,
/// unless it names the operator (before `/`) or is a keyword.
pub(crate) fn deprecated_operator(operator: &str) -> Option<&'static str> {
    match operator {
        "~~~" => Some("~~~ is deprecated. Use Bitwise.bnot/1 instead for clarity"),
        "^^^" => Some(
            "^^^ is deprecated. It is typically used as xor but it has the wrong precedence, use Bitwise.bxor/2 instead",
        ),
        "<|>" => Some("<|> is deprecated. Use another pipe-like operator"),
        _ => None,
    }
}

/// The errors for a carriage return after `?` and after `?\`, whose token
/// is `\u000D` (a carriage return is valid only before a line feed, and not
/// there either).
pub(crate) const BARE_CR: &str = "invalid bare carriage return after ?, use ?\\r instead: ";
pub(crate) const BARE_CR_AFTER_BACKSLASH: &str =
    "invalid bare carriage return after ?\\, use ?\\r instead: ";

/// `elixir_interpolation:unescape_map/1` on a character.
pub(crate) fn unescape_map(c: char) -> char {
    match c {
        '0' => '\0',
        'a' => '\u{7}',
        'b' => '\u{8}',
        'd' => '\u{7f}',
        'e' => '\u{1b}',
        'f' => '\u{c}',
        'n' => '\n',
        'r' => '\r',
        's' => ' ',
        't' => '\t',
        'v' => '\u{b}',
        c => c,
    }
}

/// `handle_char/1`: a character with an escape of its own, its escape and
/// its name.
fn control_character(c: char) -> Option<(&'static str, &'static str)> {
    Some(match c {
        '\0' => ("\\0", "null byte"),
        '\u{7}' => ("\\a", "alert"),
        '\u{8}' => ("\\b", "backspace"),
        '\u{7f}' => ("\\d", "delete"),
        '\u{1b}' => ("\\e", "escape"),
        '\u{c}' => ("\\f", "form feed"),
        '\n' => ("\\n", "newline"),
        '\r' => ("\\r", "carriage return"),
        ' ' => ("\\s", "space"),
        '\t' => ("\\t", "tab"),
        '\u{b}' => ("\\v", "vertical tab"),
        _ => return None,
    })
}

/// The warning for `?` before a character that has an escape of its own.
pub(crate) fn character_after_question_mark(c: char) -> Option<String> {
    let (escape, name) = control_character(c)?;
    Some(format!(
        "found ? followed by code point 0x{:X} ({name}), please use ?{escape} instead",
        u32::from(c)
    ))
}

/// The warning for `?\` before a character `unescape_map/1` leaves alone:
/// one with an escape of its own, or an ASCII letter, whose escape means
/// nothing.
pub(crate) fn character_after_backslash(c: char) -> Option<String> {
    if let Some((escape, name)) = control_character(c) {
        return Some(format!(
            "found ?\\ followed by code point 0x{:X} ({name}), please use ?{escape} instead",
            u32::from(c)
        ));
    }
    c.is_ascii_alphabetic()
        .then(|| format!("unknown escape sequence ?\\{c}, use ?{c} instead"))
}

/// `maybe_warn_for_ambiguous_bang_before_equals/6`: the warning for a name
/// (`what`, an atom with its `:`, or an identifier), as written, that ends
/// in `!` or `?` directly before `=`.
pub(crate) fn ambiguous_before_equals(what: &str, written: &str) -> Option<String> {
    let last = written
        .chars()
        .last()
        .filter(|last| matches!(last, '!' | '?'))?;
    let stem = &written[..written.len() - 1];
    Some(format!(
        "found {what} \"{written}\", ending with \"{last}\", followed by =. It is unclear if you mean \"{stem} {last}=\" or \"{written} =\". Please add a space before or after {last} to remove the ambiguity"
    ))
}

pub(crate) fn needless_atom_quotes(name: &str) -> String {
    format!(
        "found quoted atom \"{name}\" but the quotes are not required. Atoms made exclusively of ASCII letters, numbers, underscores, beginning with a letter or underscore, and optionally ending with ! or ? do not require quotes"
    )
}

pub(crate) fn needless_keyword_quotes(name: &str) -> String {
    format!(
        "found quoted keyword \"{name}\" but the quotes are not required. Note that keywords are always atoms, even when quoted. Similar to atoms, keywords made exclusively of ASCII letters, numbers, and underscores and not beginning with a number do not require quotes"
    )
}

pub(crate) fn needless_call_quotes(name: &str) -> String {
    format!(
        "found quoted call \"{name}\" but the quotes are not required. Calls made exclusively of Unicode letters, numbers, and underscores and not beginning with a number do not require quotes"
    )
}

#[cfg(test)]
mod tests {
    use super::unquoted_name;

    #[test]
    fn names_that_need_no_quotes() {
        for name in ["a", "_", "_a1", "abc_D9", "ok?", "go!"] {
            assert!(unquoted_name(name), "{name}");
        }
        for name in [
            "", "A", "1a", "a b", "a-b", "a?b", "a??", "a@b", "é", "a\\n", "?",
        ] {
            assert!(!unquoted_name(name), "{name}");
        }
    }
}
