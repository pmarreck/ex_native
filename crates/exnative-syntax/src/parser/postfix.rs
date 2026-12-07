//! What follows a primary expression: `.` accesses and calls, and bracket
//! access. `x[k]` quotes as `Access.get(x, k)` marked `from_brackets`,
//! `f.(args)` as a call of `{:., m, [f]}`, `Foo.{A, B}` with `:{}` as the
//! function name, and `expr.Alias` as an `__aliases__` led by the expression.

use super::{Parser, syntax, unsupported};
use crate::lexer::{Kind, Token};
use crate::parse::ParseError;
use crate::term::Term;

/// The function name an operator or reserved word gives after a `.`, as
/// Elixir's tokenizer treats them there (the operators it lists for `.`).
fn dot_name(kind: &Kind) -> Option<String> {
    const WORDS: &[&str] = &["when", "and", "or", "not", "in"];
    Some(match kind {
        Kind::Operator(operator)
            if crate::lexer::DOT_OPERATORS.contains(operator) || WORDS.contains(operator) =>
        {
            (*operator).to_owned()
        }
        Kind::Do => "do".to_owned(),
        Kind::End => "end".to_owned(),
        Kind::Fn => "fn".to_owned(),
        Kind::True => "true".to_owned(),
        Kind::False => "false".to_owned(),
        Kind::Nil => "nil".to_owned(),
        Kind::BlockKeyword(keyword) => (*keyword).to_owned(),
        _ => return None,
    })
}

impl Parser {
    /// A primary expression followed by any `.` accesses and bracket accesses.
    pub fn postfix_expression(&mut self) -> Result<Term, ParseError> {
        let term = self.primary()?;
        self.postfix(term)
    }

    /// One bracket access after `term`, if one follows: what an `@` inside
    /// another takes, Elixir's grammar giving each `@` one bracket argument
    /// of its own (`@@x [1] [2]` is `(@((@x)[1]))[2]`).
    pub(super) fn bracket_once(&mut self, term: Term) -> Result<Term, ParseError> {
        if !(self.at(&Kind::OpenBracket) && self.bracket_access_ahead(&term)) {
            return Ok(term);
        }
        if self.index == self.do_block_end || self.index == self.no_parens_end {
            return syntax(
                "an access after a `do` block or call arguments",
                self.peek(),
            );
        }
        self.bracket_access(term)
    }

    /// Any `.` accesses and bracket accesses after `term`.
    pub fn postfix(&mut self, mut term: Term) -> Result<Term, ParseError> {
        loop {
            // Elixir's grammar takes no access right after a `do` block's
            // `end` (`foo do 1 end.bar`), though it does after `fn ... end`,
            // nor after a call's arguments without parentheses, which reach
            // here only when the last one takes none (`f a, ..[y]`).
            if (self.index == self.do_block_end || self.index == self.no_parens_end)
                && (self.at(&Kind::Dot) || self.at(&Kind::OpenBracket))
            {
                return syntax(
                    "an access after a `do` block or call arguments",
                    self.peek(),
                );
            }
            if self.at(&Kind::Dot) {
                term = self.dot_access(term)?;
            } else if self.at(&Kind::OpenBracket) && self.bracket_access_ahead(&term) {
                term = self.bracket_access(term)?;
            } else {
                return Ok(term);
            }
        }
    }

    /// Whether the `[` here indexes `term`: always without a space before
    /// it; with one, unless a name precedes it (`foo [1]` passes a list) or
    /// the `end` of a `do` block (Elixir's grammar takes no access there,
    /// though it does after `fn ... end`).
    fn bracket_access_ahead(&self, term: &Term) -> bool {
        if !self.peek().space_before {
            return true;
        }
        match self.previous().kind {
            Kind::Identifier(_) => false,
            Kind::End => matches!(term, Term::Tuple(parts) if parts[0] == Term::atom("fn")),
            _ => true,
        }
    }

    fn dot_access(&mut self, term: Term) -> Result<Term, ParseError> {
        let dot = self.advance();
        let name = self.advance();
        match name.kind.clone() {
            // An atom cannot lead an alias (`:foo.Bar`).
            Kind::Alias(_) if matches!(term, Term::Atom(_)) => {
                syntax("an atom before an alias", &name)
            }
            Kind::Alias(segment) => Ok(self.dot_alias(term, &dot, &name, segment)),
            // After a `.`, an operator or a reserved word is a function name.
            kind if dot_name(&kind).is_some() => {
                let function = dot_name(&kind).unwrap();
                let callee = Term::call(
                    Term::atom("."),
                    self.place(&dot),
                    Term::list(vec![term, Term::Atom(function)]),
                );
                self.call_after_name(callee, &name, true)
            }
            Kind::String(_) | Kind::Charlist { .. } => {
                // `Mod."name"(...)` and `Mod.'name'(...)`: a quoted function
                // name, which must be text without interpolation.
                let function = match name.kind.clone() {
                    Kind::String(bytes) => String::from_utf8(bytes).ok(),
                    Kind::Charlist { codes, parts, .. } if parts.is_empty() => {
                        codes.into_iter().map(char::from_u32).collect()
                    }
                    _ => None,
                };
                let Some(function) = function else {
                    return unsupported("a quoted function name that is not plain text", &name);
                };
                let callee = Term::call(
                    Term::atom("."),
                    self.place(&dot),
                    Term::list(vec![term, Term::Atom(function)]),
                );
                self.call_after_name(callee, &name, true)
            }
            Kind::Identifier(function) => {
                let callee = Term::call(
                    Term::atom("."),
                    self.place(&dot),
                    Term::list(vec![term, Term::Atom(function)]),
                );
                self.call_after_name(callee, &name, true)
            }
            // Elixir drops spaces after `.`, so `x. (1)` is `x.(1)`.
            Kind::OpenParen => {
                let (args, mut meta) = self.call_arguments(&Kind::CloseParen, "`)`", true)?;
                meta.extend(self.position(&dot));
                let callee = Term::call(Term::atom("."), self.place(&dot), Term::list(vec![term]));
                let mut call = Term::call(callee, Term::keywords(meta), Term::list(args));
                // A second argument list calls its result, as after a named
                // call (`x.()()`), positioned at the `.` too.
                if self.at(&Kind::OpenParen) {
                    self.advance();
                    let (args, mut meta) = self.call_arguments(&Kind::CloseParen, "`)`", true)?;
                    meta.extend(self.position(&dot));
                    call = Term::call(call, Term::keywords(meta), Term::list(args));
                }
                // Like a named call with parentheses, it may take a `do` block.
                self.attach_do_block(call)
            }
            Kind::OpenBrace => {
                let (aliases, mut meta) = self.call_arguments(&Kind::CloseBrace, "`}`", false)?;
                meta.extend(self.position(&dot));
                let callee = Term::call(
                    Term::atom("."),
                    self.place(&dot),
                    Term::list(vec![term, Term::atom("{}")]),
                );
                Ok(Term::call(
                    callee,
                    Term::keywords(meta),
                    Term::list(aliases),
                ))
            }
            _ => unsupported("this kind of `.` access", &name),
        }
    }

    /// `Alias.Segment` extends the alias, updating its `last` segment with
    /// token metadata; `expr.Segment` starts an alias led by the expression,
    /// positioned at the `.`.
    fn dot_alias(&self, term: Term, dot: &Token, name: &Token, segment: String) -> Term {
        match term {
            Term::Tuple(mut parts) if parts.len() == 3 && parts[0] == Term::atom("__aliases__") => {
                if self.token_metadata()
                    && let Term::List { items, .. } = &mut parts[1]
                {
                    for item in items.iter_mut() {
                        if let Term::Tuple(pair) = item
                            && pair[0] == Term::atom("last")
                        {
                            pair[1] = self.place(name);
                        }
                    }
                }
                let Term::List { items, .. } = &mut parts[2] else {
                    unreachable!()
                };
                items.push(Term::Atom(segment));
                Term::Tuple(parts)
            }
            term => {
                let mut meta = Vec::new();
                if self.token_metadata() {
                    meta.push(("last", self.place(name)));
                }
                meta.extend(self.position(dot));
                Term::call(
                    Term::atom("__aliases__"),
                    Term::keywords(meta),
                    Term::list(vec![term, Term::Atom(segment)]),
                )
            }
        }
    }

    fn bracket_access(&mut self, term: Term) -> Result<Term, ParseError> {
        let open = self.advance();
        // One key, or keyword pairs as one keyword-list key (`k[a: 1]`).
        let contents = self.items(&Kind::CloseBracket, "`]`")?;
        let (newlines, close) = (contents.newlines, contents.close);
        let key = match (contents.plain, contents.items.len()) {
            (0, 0) => return syntax("brackets with no key", &open),
            (0, _) => Term::list(contents.items),
            (1, 1) => contents.items.into_iter().next().unwrap(),
            _ => return syntax("brackets with several keys", &open),
        };
        let mut meta = vec![("from_brackets", Term::atom("true"))];
        meta.extend(self.pair(newlines, &close));
        meta.extend(self.position(&open));
        let marked = Term::keywords(meta);
        let get = Term::call(
            Term::atom("."),
            marked.clone(),
            Term::list(vec![Term::atom("Elixir.Access"), Term::atom("get")]),
        );
        Ok(Term::call(get, marked, Term::list(vec![term, key])))
    }

    /// `<<items>>`, with keyword pairs after other items gathered into one
    /// list item (`<<a, k: 1>>`), as in a tuple; alone they are an error.
    pub fn bitstring(&mut self, open: &Token) -> Result<Term, ParseError> {
        let mut contents = self.items(&Kind::CloseBits, "`>>`")?;
        if contents.plain == 0 && !contents.items.is_empty() {
            return syntax("a keyword list inside a bitstring", open);
        }
        if contents.plain < contents.items.len() {
            let pairs = contents.items.split_off(contents.plain);
            contents.items.push(Term::list(pairs));
        }
        let mut meta = self.pair(contents.newlines, &contents.close);
        meta.extend(self.position(open));
        Ok(Term::call(
            Term::atom("<<>>"),
            Term::keywords(meta),
            Term::list(contents.items),
        ))
    }
}
