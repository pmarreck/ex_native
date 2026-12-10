//! Operators: their spellings, the operator atoms (`:+`, `:%{}`), and the
//! rules that make an operator a keyword key (`==: x`) or a name (`&+/2`).

use super::Scanner;
use crate::errors::SyntaxError;
use crate::lexer::{Kind, warnings};
use crate::parse::ParseError;

/// Operators by spelling, longest first so the first prefix match wins.
const OPERATORS: &[&str] = &[
    "^^^", "~~~", "===", "!==", "<<<", ">>>", "<<~", "~>>", "<~>", "|||", "&&&", "+++", "---",
    "...", "<|>", "==", "!=", "=~", "<=", ">=", "&&", "||", "|>", "<>", "++", "--", "..", "::",
    "->", "<-", "=>", "\\\\", "**", "<~", "~>", "//", "+", "-", "*", "/", "=", "<", ">", "!", "^",
    "&", "|", "@",
];

/// The operator names an atom may take after `:` without quotes, longest
/// first as Elixir's tokenizer tries them: the special forms, then three-,
/// two- and one-character operators. `:::` is the atom `::`.
const ATOM_OPERATORS: &[(&str, &str)] = &[
    ("<<>>", "<<>>"),
    ("..//", "..//"),
    ("%{}", "%{}"),
    ("{}", "{}"),
    ("%", "%"),
    ("~~~", "~~~"),
    ("===", "==="),
    ("!==", "!=="),
    ("&&&", "&&&"),
    ("|||", "|||"),
    ("<<<", "<<<"),
    (">>>", ">>>"),
    ("~>>", "~>>"),
    ("<<~", "<<~"),
    ("<~>", "<~>"),
    ("<|>", "<|>"),
    ("^^^", "^^^"),
    ("+++", "+++"),
    ("---", "---"),
    ("...", "..."),
    ("==", "=="),
    ("=~", "=~"),
    ("!=", "!="),
    ("<=", "<="),
    (">=", ">="),
    ("&&", "&&"),
    ("||", "||"),
    ("|>", "|>"),
    ("~>", "~>"),
    ("<~", "<~"),
    ("<-", "<-"),
    ("\\\\", "\\\\"),
    ("++", "++"),
    ("--", "--"),
    ("<>", "<>"),
    ("**", "**"),
    ("->", "->"),
    ("..", ".."),
    ("@", "@"),
    ("!", "!"),
    ("^", "^"),
    ("&", "&"),
    ("+", "+"),
    ("-", "-"),
    ("*", "*"),
    ("/", "/"),
    ("<", "<"),
    (">", ">"),
    ("=", "="),
    ("|", "|"),
    (".", "."),
];

/// Reserved words that are operators.
pub(super) const WORD_OPERATORS: &[&str] = &["when", "and", "or", "not", "in"];

/// The operators Elixir's tokenizer reads as a function name after `.`, in
/// its three-, two- and one-character groups; others (`<<`, `//`, `=>`) are
/// not names there, and their first character is.
pub(crate) const DOT_OPERATORS: &[&str] = &[
    "~~~", "===", "!==", "&&&", "|||", "<<<", ">>>", "~>>", "<<~", "<~>", "<|>", "^^^", "+++",
    "---", "==", "=~", "!=", "<=", ">=", "&&", "||", "|>", "~>", "<~", "<-", "\\\\", "++", "--",
    "<>", "**", "::", "@", "!", "^", "&", "+", "-", "*", "/", "<", ">", "=", "|",
];

impl Scanner<'_> {
    /// The operator at the current position, starting with `c`.
    pub(super) fn operator(
        &mut self,
        c: char,
        line: usize,
        column: usize,
    ) -> Result<Kind, ParseError> {
        // `..//` before `/` names the range step operator (`&..///3`);
        // anywhere else Elixir's tokenizer rejects it (`a..//b`: a step
        // follows the range's right side, `a..b//c`).
        if self.starts_with("..//") {
            if self.peek(self.after_spaces(4)) != Some('/') {
                return unexpected_token('.', line, column);
            }
            for _ in 0..4 {
                self.advance();
            }
            return Ok(Kind::Identifier("..//".to_owned()));
        }
        if c == '&' && self.peek(1).is_some_and(|next| next.is_ascii_digit()) {
            self.advance();
            return Ok(Kind::CaptureInt);
        }
        for operator in OPERATORS {
            if self.starts_with(operator) {
                for _ in 0..operator.chars().count() {
                    self.advance();
                }
                if let Some(message) = warnings::too_many_of_same_char(operator, self.peek(0)) {
                    self.note_warning(line, column, message);
                }
                // `==: x` is a keyword pair (though not `=>:` or `//:`, which
                // Elixir's tokenizer reads apart); `&+/2` names the operator.
                if !matches!(*operator, "=>" | "//") && self.keyword_colon() {
                    return Ok(Kind::KeywordKey(operator.to_string()));
                }
                // `&` before `//` stays the capture operator (`&//2`).
                let capture_of_slash = *operator == "&" && {
                    let slash = self.after_spaces(0);
                    self.peek(self.after_spaces(slash + 1)) == Some('/')
                };
                // `=>` and `//` are never names (`&=>/2` and `x ///2` are
                // errors, `=>//x` an arrow before a unary `//`).
                if self.slash_follows() && !capture_of_slash && !matches!(*operator, "=>" | "//") {
                    return Ok(Kind::Identifier(operator.to_string()));
                }
                if let Some(deprecation) = warnings::deprecated_operator(operator) {
                    self.note_warning(line, column, deprecation);
                }
                return Ok(Kind::Operator(operator));
            }
        }
        // A `:` that starts no atom, keyword or operator here (`: 1`, `:1`,
        // `:[]`) is an error at the `:`, as Elixir's tokenizer reports it.
        if c == ':' {
            return unexpected_token(':', line, column);
        }
        // Any other character starts no token: Elixir reports it as an
        // unexpected token at its own column (as do the suggestions it adds
        // for a character with a simpler NFKC or confusable form).
        unexpected_token(c, line, column)
    }

    /// The operator atom after the `:` at the current position: how it is
    /// written (without the `:`) and the atom's name.
    pub(super) fn operator_atom(&self) -> Option<(&'static str, &'static str)> {
        if self.starts_with(":::") {
            return Some(("::", "::"));
        }
        ATOM_OPERATORS.iter().copied().find(|(written, _)| {
            written
                .chars()
                .enumerate()
                .all(|(index, c)| self.peek(index + 1) == Some(c))
        })
    }

    /// Whether `/` follows, after any spaces: an operator there is named, as
    /// in a capture (`&+/2`), not applied.
    pub(super) fn slash_follows(&self) -> bool {
        self.peek(self.after_spaces(0)) == Some('/')
    }

    /// The offset after horizontal whitespace from `start`, line
    /// continuations (a backslash before a newline) included.
    fn after_spaces(&self, start: usize) -> usize {
        let mut index = start;
        loop {
            match (self.peek(index), self.peek(index + 1), self.peek(index + 2)) {
                (Some(' ' | '\t'), _, _) => index += 1,
                (Some('\\'), Some('\n'), _) => index += 2,
                (Some('\\'), Some('\r'), Some('\n')) => index += 3,
                _ => return index,
            }
        }
    }
}

/// `unexpected_token/5` of Elixir's tokenizer: "unexpected token: " and
/// the character, quoted or named, its column and its code point.
pub(crate) fn unexpected_token<T>(c: char, line: usize, column: usize) -> Result<T, ParseError> {
    Err(ParseError::Syntax(SyntaxError {
        token: crate::lexer::messages::unexpected_token(c, column),
        ..SyntaxError::new(line, Some(column), crate::lexer::messages::UNEXPECTED_TOKEN)
    }))
}
