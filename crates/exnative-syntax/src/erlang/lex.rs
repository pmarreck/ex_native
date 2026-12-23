//! Tokens borrow the source. Keep Erlang's one-based locations on
//! operators as well as identifiers, for diagnostics from later passes.
use super::{Result, Term};

#[derive(Clone, Copy, Debug)]
pub(super) struct Token<'a> {
    pub text: &'a str,
    pub(super) line: usize,
    pub(super) ends_form: bool,
    pub(super) header: Option<&'a str>,
    column: usize,
}

impl<'a> Token<'a> {
    pub(super) fn substitute(self, text: &'a str) -> Self {
        Self { text, ..self }
    }
    // Based integers use physical adjacency even after macro tokens
    // acquire the line and column of their invocation.
    pub fn adjacent(&self, other: Token<'_>, distance: usize) -> bool {
        self.text.as_ptr().wrapping_add(self.text.len() + distance) == other.text.as_ptr()
    }
    pub fn error(&self, problem: impl std::fmt::Display) -> String {
        let found = if self.text.is_empty() {
            "end of file"
        } else {
            self.text
        };
        let place = format!("{}:{}: {problem}, found {found}", self.line, self.column);
        match self.header {
            Some(path) => format!("{path}:{place}"),
            None => place,
        }
    }

    pub fn meta(&self) -> Term {
        Term::keywords(vec![
            ("line", Term::int(self.line as i64)),
            ("column", Term::int(self.column as i64)),
        ])
    }

    pub fn call(&self, name: &str, args: Vec<Term>) -> Term {
        Term::call(Term::atom(name), self.meta(), Term::list(args))
    }

    pub fn remote(&self, receiver: Term, function: &str, args: Vec<Term>) -> Term {
        Term::call(
            self.call(".", vec![receiver, Term::atom(function)]),
            self.meta(),
            Term::list(args),
        )
    }

    pub fn variable(&self) -> bool {
        matches!(self.text.as_bytes().first(), Some(b'A'..=b'Z' | b'_'))
    }

    pub fn atom(&self) -> Option<&'a str> {
        if self.text.starts_with('\'') {
            return self.text.get(1..self.text.len().checked_sub(1)?);
        }
        if !self.text.as_bytes().first()?.is_ascii_lowercase()
            || matches!(
                self.text,
                "after"
                    | "begin"
                    | "case"
                    | "try"
                    | "cond"
                    | "catch"
                    | "andalso"
                    | "orelse"
                    | "end"
                    | "fun"
                    | "if"
                    | "let"
                    | "of"
                    | "receive"
                    | "when"
                    | "bnot"
                    | "not"
                    | "div"
                    | "rem"
                    | "band"
                    | "and"
                    | "bor"
                    | "bxor"
                    | "bsl"
                    | "bsr"
                    | "or"
                    | "xor"
                    | "maybe"
                    | "else"
            )
        {
            return None;
        }
        Some(self.text)
    }
}

pub(super) fn tokens(mut input: &str) -> Result<Vec<Token<'_>>> {
    let mut result = Vec::new();
    let (mut line, mut column) = (1, 1);
    while let Some(&first) = input.as_bytes().first() {
        match first {
            b'\n' => {
                line += 1;
                column = 1;
                input = &input[1..];
                continue;
            }
            b' ' | b'\t' | b'\r' => {
                column += 1;
                input = &input[1..];
                continue;
            }
            b'%' => {
                let comment = input.split_once('\n').map_or(input, |(part, _)| part);
                column += comment.chars().count();
                input = &input[comment.len()..];
                continue;
            }
            _ => {}
        }
        let width = match first {
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => input
                .bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'@'))
                .count(),
            b'0'..=b'9' => input.bytes().take_while(u8::is_ascii_digit).count(),
            b'"' => super::strings::scan(input, |_| ())
                .map_err(|error| format!("{line}:{column}: {error}"))?,
            b'$' => super::strings::scan_char(input)
                .map(|(width, _)| width)
                .map_err(|error| format!("{line}:{column}: {error}"))?,
            b'\'' => {
                let end = input[1..]
                    .bytes()
                    .position(|c| c == first || matches!(c, b'\\' | b'\n'));
                let Some(end) = end.filter(|&n| input.as_bytes()[n + 1] == first) else {
                    return Err(format!(
                        "{line}:{column}: expected a closed, unescaped Erlang literal"
                    ));
                };
                end + 2
            }
            _ if first.is_ascii_punctuation() => [
                "...", "::", "=:=", "=/=", "->", "=<", ">=", "==", "/=", "++", "--", "||", "<-",
                "<<", ">>", ":=", "=>", "<=",
            ]
            .into_iter()
            .find(|op| input.starts_with(op))
            .map_or(1, str::len),
            _ => return Err(format!("{line}:{column}: unsupported Erlang token")),
        };
        let (text, rest) = input.split_at(width);
        let ends_form = text == "."
            && rest
                .as_bytes()
                .first()
                .is_none_or(|c| c.is_ascii_whitespace() || *c == b'%');
        result.push(Token {
            text,
            line,
            column,
            ends_form,
            header: None,
        });
        if let Some((prefix, last)) = text.rsplit_once('\n') {
            line += 1 + prefix.bytes().filter(|b| *b == b'\n').count();
            column = 1 + last.chars().count();
        } else {
            column += text.chars().count();
        }
        input = rest;
    }
    result.push(Token {
        text: "",
        ends_form: false,
        header: None,
        line,
        column,
    });
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boundaries_and_locations() {
        let tokens = tokens("% ignore ' and ->\nfoo_2(A) -> 'a%b' =/= A.").unwrap();
        assert_eq!(
            tokens.iter().map(|t| t.text).collect::<Vec<_>>(),
            ["foo_2", "(", "A", ")", "->", "'a%b'", "=/=", "A", ".", ""]
        );
        assert_eq!(tokens[5].atom(), Some("a%b"));
        assert_eq!(tokens[4].error("here"), "2:10: here, found ->");
        assert!(tokens[2].variable());
    }

    #[test]
    fn invalid_literals_stop_at_their_opening_quote() {
        for source in ["'open", "'a\\b'", "\"open", "\"a\nb\""] {
            assert!(tokens(source).unwrap_err().starts_with("1:1:"));
        }
    }
}
