//! The tokens Elixir's tokenizer gives its parser, as the terms it gives
//! them (`{identifier, {Line, Column, Original}, Name}` and so on), built
//! from this crate's tokens for a parser on tables generated from
//! `elixir_parser.yrl` (decision 0013), whose actions read them.
//!
//! Elixir's tokenizer classifies some tokens by what follows them, and so
//! does this module: an identifier directly before `(` is a
//! `paren_identifier`, one before `do` a `do_identifier`; an operator
//! before `/` is an `identifier`. Newlines and `;` become `eol` and `;`
//! tokens as Elixir's tokenizer emits them: a newline after `,`, `;` or
//! another newline adds none, counted on that token instead, and binary
//! operators, `.`, `do` and a dot call drop a newline before them (its
//! `add_token_with_eol`), recording the newlines before them. `not in` is
//! one `in_op`, and the `{` of `%{` sits at the `%`, as there.

mod lint;
mod literals;
pub(crate) use lint::unicode_lint;

use crate::lexer::{self, DOT_OPERATORS, Kind, Token};
use crate::parse::ParseError;
use crate::term::Term;
use literals::{Source, literal, small};

/// A token being built: its category, position and the third element of
/// its location, then the elements after its location.
struct Tok {
    category: &'static str,
    line: usize,
    column: usize,
    extra: Term,
    rest: Vec<Term>,
}

impl Tok {
    fn term(self) -> Term {
        let location = Term::tuple(vec![
            Term::int(self.line as i64),
            Term::int(self.column as i64),
            self.extra,
        ]);
        let mut items = vec![Term::atom(self.category), location];
        items.extend(self.rest);
        Term::tuple(items)
    }

    /// A newline count of `,`, `;` or `eol`.
    fn count(&self) -> Option<i64> {
        match self.category {
            "," | ";" | "eol" => small(&self.extra),
            _ => None,
        }
    }
}

fn nil() -> Term {
    Term::atom("nil")
}

/// The category of an operator by its spelling.
fn operator_category(op: &str) -> Option<&'static str> {
    Some(match op {
        "=" => "match_op",
        "+" | "-" => "dual_op",
        "!" | "^" | "not" | "~~~" => "unary_op",
        "@" => "at_op",
        "&" => "capture_op",
        "..." => "ellipsis_op",
        ".." => "range_op",
        "//" => "ternary_op",
        "*" | "/" => "mult_op",
        "**" => "power_op",
        "++" | "--" | "+++" | "---" | "<>" => "concat_op",
        "in" | "not in" => "in_op",
        "^^^" => "xor_op",
        "|" => "pipe_op",
        "::" => "type_op",
        "=>" => "assoc_op",
        "->" => "stab_op",
        "when" => "when_op",
        "<-" | "\\\\" => "in_match_op",
        "||" | "|||" | "or" => "or_op",
        "&&" | "&&&" | "and" => "and_op",
        "==" | "!=" | "=~" | "===" | "!==" => "comp_op",
        "<" | ">" | "<=" | ">=" => "rel_op",
        "|>" | "<<<" | ">>>" | "<<~" | "~>>" | "<~" | "~>" | "<~>" | "<|>" => "arrow_op",
        _ => return None,
    })
}

/// Tokens Elixir's tokenizer adds with `add_token_with_eol`, dropping a
/// newline before them and recording the newlines; unary operators keep
/// the newline.
fn drops_newline(category: &str) -> bool {
    !matches!(
        category,
        "dual_op" | "unary_op" | "at_op" | "capture_op" | "ellipsis_op"
    ) && (category.ends_with("_op") || matches!(category, "." | "do"))
}

fn adjacent(token: Option<&Token>) -> Option<&Kind> {
    token
        .filter(|t| !t.space_before && !matches!(t.kind, Kind::Separator { .. } | Kind::Eof))
        .map(|t| &t.kind)
}

/// An identifier's category by what follows it: `(` or `[` directly, `do`
/// after horizontal space, or a `+` or `-` after space and directly
/// before an operand (`f -1`, which Elixir reads as a call). Elixir's
/// `handle_space_sensitive_tokens/5` looks only at the character after the
/// sign: anything but a space (`\s`, `\t`, `\r`, `\n`), the sign again, `/`,
/// `>` or `\`, so a comment there (`f -# note`) makes a call too.
fn identifier_category(next: Option<&Token>, source: &Source) -> &'static str {
    match adjacent(next) {
        Some(Kind::OpenParen) => return "paren_identifier",
        Some(Kind::OpenBracket) => return "bracket_identifier",
        _ => {}
    }
    let Some(next) = next else {
        return "identifier";
    };
    if next.kind == Kind::Do {
        return "do_identifier";
    }
    let Kind::Operator(sign @ ("+" | "-")) = next.kind else {
        return "identifier";
    };
    let operand = source.char_at(next.end).is_some_and(|c| {
        !matches!(c, ' ' | '\t' | '\r' | '\n' | '/' | '>' | '\\') && !sign.starts_with(c)
    });
    if next.space_before && operand {
        "op_identifier"
    } else {
        "identifier"
    }
}

/// The tokens of `source`, as Elixir's tokenizer gives them to its parser.
pub fn elixir_tokens(source: &str) -> Result<Vec<Term>, ParseError> {
    let (tokens, _) = lexer::tokenize_noting_graphemes(source)?;
    from_tokens(&tokens, source)
}

/// The lexer's `tokens` of `source` as the terms Elixir's tokenizer gives.
pub(crate) fn from_tokens(tokens: &[Token], source: &str) -> Result<Vec<Term>, ParseError> {
    build(tokens, &Source::new(source))
}

/// The tokens of `tokens`, which end with `Kind::Eof`, as terms.
fn build(tokens: &[Token], source: &Source) -> Result<Vec<Term>, ParseError> {
    let mut out: Vec<Tok> = Vec::new();
    // The `in` of a `not in` already emitted.
    let mut skip = false;
    for (i, token) in tokens.iter().enumerate() {
        if std::mem::take(&mut skip) {
            continue;
        }
        let next = tokens.get(i + 1);
        let previous = i.checked_sub(1).map(|p| &tokens[p].kind);
        let at = |category: &'static str, extra: Term, rest: Vec<Term>| Tok {
            category,
            line: token.line,
            column: token.column,
            extra,
            rest,
        };
        // Elixir's `previous_was_eol`: the newlines a `,`, `;` or `eol`
        // just before records, if any.
        let newlines_before = |out: &[Tok]| match out.last().and_then(Tok::count) {
            Some(n) if n > 0 => Term::int(n),
            _ => nil(),
        };
        let original = || source.charlist(token.start, token.end);
        let tok = match &token.kind {
            Kind::Eof => break,
            Kind::Separator {
                newlines,
                count,
                eol,
                semicolon,
                after_semicolon,
            } => {
                let last = out
                    .last_mut()
                    .filter(|t| matches!(t.category, "," | ";" | "eol"));
                match (eol, last) {
                    (true, Some(last)) => {
                        let merged = last.count().unwrap_or(0) + *newlines as i64;
                        let merged = merged
                            - if *semicolon {
                                *after_semicolon as i64
                            } else {
                                0
                            };
                        last.extra = Term::int(merged);
                    }
                    (true, None) => out.push(at("eol", Term::int(*count as i64), vec![])),
                    (false, _) => {}
                }
                if *semicolon {
                    let (line, column) = if *eol {
                        source.semicolon_after(token.line).ok_or_else(|| {
                            ParseError::Unsupported(format!(
                                "a `;` not found at {}:{}",
                                token.line, token.column
                            ))
                        })?
                    } else {
                        (token.line, token.column)
                    };
                    let count = if *eol { *after_semicolon } else { *count };
                    out.push(Tok {
                        category: ";",
                        line,
                        column,
                        extra: Term::int(count as i64),
                        rest: vec![],
                    });
                }
                continue;
            }
            // An identifier records its (normalized) name; an operator or a
            // word operator read as a name before `/` records nothing,
            // unless after `.` (`&or/2`, `&../0`, but `Kernel.or/2`).
            Kind::Identifier(name) => {
                let operator = operator_category(name).is_some() || name == "..//";
                let dot_name = previous == Some(&Kind::Dot)
                    && (DOT_OPERATORS.contains(&name.as_str())
                        || name.chars().all(|c| c.is_ascii_alphabetic()));
                let extra = match operator && !dot_name {
                    true => nil(),
                    false => literals::charlist(name),
                };
                at(
                    identifier_category(next, source),
                    extra,
                    vec![Term::atom(name)],
                )
            }
            // After `.`, a name: an operator Elixir lists for `.`, a word
            // operator, a reserved word or a quoted name (`Kernel.+(1, 2)`,
            // `x.in(y)`, `a.do`, `m."f"()`); `..` and `...` stay operators.
            Kind::Operator(op)
                if previous == Some(&Kind::Dot)
                    && (DOT_OPERATORS.contains(op)
                        || op.chars().all(|c| c.is_ascii_alphabetic())) =>
            {
                at(
                    identifier_category(next, source),
                    original(),
                    vec![Term::atom(op)],
                )
            }
            Kind::Do
            | Kind::End
            | Kind::Fn
            | Kind::True
            | Kind::False
            | Kind::Nil
            | Kind::BlockKeyword(_)
                if previous == Some(&Kind::Dot) =>
            {
                let name: String = source.text(token.start, token.end);
                at(
                    identifier_category(next, source),
                    original(),
                    vec![Term::atom(&name)],
                )
            }
            Kind::String(_) | Kind::Interpolated { .. } | Kind::Charlist { .. }
                if previous == Some(&Kind::Dot) =>
            {
                let quote = source.char_at(token.start).unwrap_or('"');
                let name = match &token.kind {
                    Kind::String(bytes) => String::from_utf8_lossy(bytes).into_owned(),
                    Kind::Charlist { codes, .. } => {
                        codes.iter().filter_map(|&c| char::from_u32(c)).collect()
                    }
                    _ => {
                        return Err(ParseError::Unsupported(format!(
                            "an interpolated call name at {}:{}",
                            token.line, token.column
                        )));
                    }
                };
                at(
                    identifier_category(next, source),
                    Term::int(quote as i64),
                    vec![Term::atom(&name)],
                )
            }
            Kind::Operator("not") if next.is_some_and(|n| n.kind == Kind::Operator("in")) => {
                skip = true;
                let token_in = next.unwrap();
                // `not` records the newlines before it, as a word operator;
                // `in` follows `not`, so it records none.
                let in_location = Term::tuple(vec![
                    Term::int(token_in.line as i64),
                    Term::int(token_in.column as i64),
                    nil(),
                ]);
                let extra = newlines_before(&out);
                if out.last().is_some_and(|t| t.category == "eol") {
                    out.pop();
                }
                at("in_op", extra, vec![Term::atom("not in"), in_location])
            }
            // Before `/` on its line, an operator Elixir's tokenizer reads
            // through `handle_op` or `handle_unary_op` is a name (`&+/2`);
            // `=>`, `//` and `&` have clauses of their own.
            Kind::Operator(op)
                if !matches!(*op, "=>" | "//" | "&")
                    && next.is_some_and(|n| n.kind == Kind::Operator("/")) =>
            {
                at("identifier", nil(), vec![Term::atom(op)])
            }
            Kind::Operator(op) => {
                let category = operator_category(op).ok_or_else(|| {
                    ParseError::Unsupported(format!(
                        "the operator {op} at {}:{}",
                        token.line, token.column
                    ))
                })?;
                // Word operators come through Elixir's keyword path, which
                // records the newlines before them, `not` included.
                let word = op.chars().all(|c| c.is_ascii_alphabetic());
                let extra = match drops_newline(category) || word {
                    true => newlines_before(&out),
                    false => nil(),
                };
                at(category, extra, vec![Term::atom(op)])
            }
            Kind::CaptureInt => at("capture_int", nil(), vec![Term::atom("&")]),
            Kind::OpenParen => at("(", nil(), vec![]),
            Kind::OpenBracket => at("[", nil(), vec![]),
            Kind::OpenBits => at("<<", nil(), vec![]),
            Kind::OpenBrace if previous == Some(&Kind::Percent) && !token.space_before => {
                let percent = &tokens[i - 1];
                Tok {
                    category: "{",
                    line: percent.line,
                    column: percent.column,
                    extra: nil(),
                    rest: vec![],
                }
            }
            Kind::OpenBrace => at("{", nil(), vec![]),
            Kind::CloseParen => at(")", newlines_before(&out), vec![]),
            Kind::CloseBracket => at("]", newlines_before(&out), vec![]),
            Kind::CloseBrace => at("}", newlines_before(&out), vec![]),
            Kind::CloseBits => at(">>", newlines_before(&out), vec![]),
            Kind::Comma => at(",", Term::int(0), vec![]),
            Kind::Percent => match adjacent(next) {
                Some(Kind::OpenBrace) => at("%{}", nil(), vec![]),
                _ => at("%", nil(), vec![]),
            },
            Kind::Dot => {
                // The lexer drops a newline before `.`; Elixir counts it
                // on a `,` just before (`,\n.`), as a newline after `,`.
                let comma = i
                    .checked_sub(1)
                    .map(|p| &tokens[p])
                    .filter(|p| p.kind == Kind::Comma);
                if let (Some(comma), Some(last)) = (comma, out.last_mut())
                    && token.line > comma.end_line
                    && last.category == ","
                {
                    let count = last.count().unwrap_or(0) + (token.line - comma.end_line) as i64;
                    last.extra = Term::int(count);
                }
                // Elixir skips spaces and newlines after a `.` (the lexer
                // drops the newlines), so `f . ()` calls `f` as `f.()` does.
                match next.map(|t| &t.kind) {
                    Some(Kind::OpenParen) => at("dot_call_op", nil(), vec![Term::atom(".")]),
                    _ => at(".", nil(), vec![]),
                }
            }
            Kind::Do => at("do", nil(), vec![]),
            Kind::End => at("end", nil(), vec![]),
            Kind::Fn => at("fn", nil(), vec![]),
            Kind::True => at("true", nil(), vec![]),
            Kind::False => at("false", nil(), vec![]),
            Kind::Nil => at("nil", nil(), vec![]),
            Kind::BlockKeyword(word) => at("block_identifier", nil(), vec![Term::atom(word)]),
            kind => {
                let (category, extra, rest) =
                    literal(kind, token, source, &|tokens| build(tokens, source))?;
                at(category, extra, rest)
            }
        };
        if drops_newline(tok.category) && out.last().is_some_and(|t| t.category == "eol") {
            out.pop();
        }
        out.push(tok);
    }
    Ok(out.into_iter().map(Tok::term).collect())
}
