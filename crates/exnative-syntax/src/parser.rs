//! Quoted expressions from tokens, by precedence climbing over the operator
//! table in Elixir's operator reference. Only the plain metadata (line numbers)
//! is produced so far; constructs not written yet are reported as unsupported.

mod call;
mod clause;
mod container;
mod expr;
mod interpolation;
mod map;
mod postfix;

use crate::lexer::{Kind, Token};
use crate::parse::{Options, ParseError};
use crate::term::Term;

pub struct Parser {
    tokens: Vec<Token>,
    index: usize,
    /// Above zero while parsing the arguments of a call written without
    /// parentheses: a `do` block there belongs to the outer call.
    no_do_block: usize,
    /// True where expressions are separated by commas (container items, call
    /// arguments): a call without parentheses there must not take several
    /// arguments, since the comma would be ambiguous.
    strict: bool,
    /// True while reading a term that takes no arguments without
    /// parentheses (a map item without `=>`).
    no_call_arguments: bool,
    /// The index just past the `end` of the last `do` block, which no `.`
    /// or `[` may follow, nor `->` in a clause head.
    do_block_end: usize,
    /// The index just past the arguments of the last call without
    /// parentheses, which no `.` or `[` may follow either.
    no_parens_end: usize,
    /// How many brackets enclose the current position.
    nesting: usize,
    /// While reading a clause head, the nesting of the head itself: a `do`
    /// block there, outside any bracket, is an error in Elixir's grammar.
    head_nesting: Option<usize>,
    /// While reading a struct's name, its nesting: there, outside any
    /// bracket, `...` before `{` takes no operand, the braces being the
    /// struct's (`%...{}`, `%@...{}`).
    struct_name_nesting: Option<usize>,
    options: Options,
}

/// Metadata entries in order, before they become a keyword list.
pub type Meta = Vec<(&'static str, Term)>;

pub fn unsupported<T>(what: &str, token: &Token) -> Result<T, ParseError> {
    Err(ParseError::Unsupported(format!(
        "{what} at {}:{}",
        token.line, token.column
    )))
}

/// Input Elixir's grammar rejects, at `token`.
pub fn syntax<T>(what: &str, token: &Token) -> Result<T, ParseError> {
    Err(ParseError::Syntax(format!(
        "{what} at {}:{}",
        token.line, token.column
    )))
}

/// A position's metadata: its line, and its column with `columns`.
pub fn position(options: Options, line: usize, column: usize) -> Meta {
    let mut meta = vec![("line", Term::int(line as i64))];
    if options.columns {
        meta.push(("column", Term::int(column as i64)));
    }
    meta
}

/// Whether `term` is `unquote_splicing` applied to one argument.
fn is_splice(term: &Term) -> bool {
    matches!(term, Term::Tuple(parts) if parts.len() == 3
        && parts[0] == Term::atom("unquote_splicing")
        && matches!(&parts[2], Term::List { items, tail: None } if items.len() == 1))
}

/// Whether a body is one call or variable that a block with metadata
/// would mark `parens:` under token metadata.
pub fn single_call(body: &[Term]) -> bool {
    matches!(body, [term @ Term::Tuple(parts)] if parts.len() == 3 && !is_splice(term))
}

/// Prepends `key: value` to the metadata of a call or variable (any
/// three-element tuple whose middle is a list); other terms are unchanged.
pub fn with_front(term: Term, key: &'static str, value: Term) -> Term {
    match term {
        Term::Tuple(mut parts)
            if parts.len() == 3 && matches!(parts[1], Term::List { tail: None, .. }) =>
        {
            if let Term::List { items, .. } = &mut parts[1] {
                items.insert(0, Term::tuple(vec![Term::atom(key), value]));
            }
            Term::Tuple(parts)
        }
        term => term,
    }
}

/// One expression as itself, several as a `__block__` with `meta`: empty at
/// the top level, the `do` line in a do block, the `(` line in parentheses.
pub fn block(mut expressions: Vec<Term>, meta: Term) -> Term {
    // A lone `unquote_splicing(x)` stays a block: it splices a block's contents.
    if expressions.len() == 1 && !is_splice(&expressions[0]) {
        return expressions.pop().unwrap();
    }
    Term::call(Term::atom("__block__"), meta, Term::list(expressions))
}

impl Parser {
    pub fn new(tokens: Vec<Token>, options: Options) -> Self {
        Self {
            tokens,
            index: 0,
            no_do_block: 0,
            strict: false,
            no_call_arguments: false,
            do_block_end: 0,
            no_parens_end: 0,
            nesting: 0,
            head_nesting: None,
            struct_name_nesting: None,
            options,
        }
    }

    /// The position of `token` as a keyword list.
    pub fn place(&self, token: &Token) -> Term {
        Term::keywords(self.position(token))
    }

    /// The position of `token` as entries, for metadata with more keys.
    pub fn position(&self, token: &Token) -> Meta {
        position(self.options, token.line, token.column)
    }

    pub fn token_metadata(&self) -> bool {
        self.options.token_metadata
    }

    pub fn peek(&self) -> &Token {
        &self.tokens[self.index.min(self.tokens.len() - 1)]
    }

    pub fn peek_at(&self, offset: usize) -> &Token {
        &self.tokens[(self.index + offset).min(self.tokens.len() - 1)]
    }

    /// The token before the current one (the current one at the start).
    pub fn previous(&self) -> &Token {
        &self.tokens[self.index.saturating_sub(1)]
    }

    pub fn advance(&mut self) -> Token {
        let token = self.peek().clone();
        if self.index < self.tokens.len() - 1 {
            self.index += 1;
        }
        token
    }

    pub fn at(&self, kind: &Kind) -> bool {
        &self.peek().kind == kind
    }

    pub fn expect(&mut self, kind: &Kind, what: &str) -> Result<Token, ParseError> {
        if self.at(kind) {
            return Ok(self.advance());
        }
        unsupported(&format!("expected {what}"), self.peek())
    }

    /// Skips separators where newlines carry no meaning, returning the
    /// newline count of the first (a bracket or operator records it), or 0.
    pub fn skip_newlines(&mut self) -> usize {
        let count = self.separator_newlines();
        while matches!(self.peek().kind, Kind::Separator { newlines, semicolon: false, .. } if newlines > 0)
        {
            self.advance();
        }
        count
    }

    /// Skips newlines (after an opening bracket or a binary operator) and
    /// returns how many Elixir's tokenizer keeps: none when a binary operator
    /// that cannot be unary follows them (`//` among them), as it drops the
    /// newlines before one.
    pub fn kept_newlines(&mut self) -> usize {
        let dropped = matches!(
            self.peek().kind,
            Kind::Separator {
                semicolon: false,
                ..
            }
        ) && matches!(self.peek_at(1).kind, Kind::Operator(operator) if expr::continues_line(operator));
        let count = self.skip_newlines();
        if dropped { 0 } else { count }
    }

    /// The newline count of a separator with newlines at the current
    /// position, without consuming it; 0 when there is none.
    pub fn separator_newlines(&self) -> usize {
        match self.peek().kind {
            Kind::Separator {
                newlines, count, ..
            } if newlines > 0 => count,
            _ => 0,
        }
    }

    /// `[newlines: count]` with token metadata when `count` is positive.
    pub fn newlines(&self, count: usize) -> Meta {
        if self.token_metadata() && count > 0 {
            return vec![("newlines", Term::int(count as i64))];
        }
        Vec::new()
    }

    /// A bracket pair's `newlines` (after the opening bracket) and `closing`,
    /// with token metadata.
    pub fn pair(&self, newlines: usize, close: &Token) -> Meta {
        let mut meta = self.newlines(newlines);
        if self.token_metadata() {
            meta.push(("closing", self.place(close)));
        }
        meta
    }

    /// With token metadata, marks the expression before a separator with
    /// `end_of_expression`: the separator's position, and its newline count
    /// when it starts with a newline. Calls and variables carry it, as in
    /// Elixir's `annotate_eoe`: a `->` node never itself, but on its second
    /// argument when it has exactly two (a clause's body).
    pub fn annotate_end_of_expression(&self, expression: Term) -> Term {
        let separator = self.peek();
        let Kind::Separator { count, .. } = separator.kind else {
            return expression;
        };
        if !self.token_metadata() {
            return expression;
        }
        let mut meta = vec![("newlines", Term::int(count as i64))];
        meta.extend(self.position(separator));
        let marker = Term::keywords(meta);
        match expression {
            Term::Tuple(mut parts) if parts.len() == 3 && parts[0] == Term::atom("->") => {
                if let Term::List { items, tail: None } = &mut parts[2]
                    && items.len() == 2
                {
                    let body = std::mem::replace(&mut items[1], Term::atom("nil"));
                    items[1] = with_front(body, "end_of_expression", marker);
                }
                Term::Tuple(parts)
            }
            expression => with_front(expression, "end_of_expression", marker),
        }
    }

    fn skip_separators(&mut self) {
        while matches!(self.peek().kind, Kind::Separator { .. }) {
            self.advance();
        }
    }

    /// Expressions separated by newlines or `;` until `stop` matches.
    pub fn expressions_until(&mut self, stop: fn(&Kind) -> bool) -> Result<Vec<Term>, ParseError> {
        let saved = std::mem::replace(&mut self.strict, false);
        let result = self.expression_sequence(stop);
        self.strict = saved;
        result
    }

    fn expression_sequence(&mut self, stop: fn(&Kind) -> bool) -> Result<Vec<Term>, ParseError> {
        let mut expressions = Vec::new();
        loop {
            self.skip_separators();
            if stop(&self.peek().kind) {
                return Ok(expressions);
            }
            let expression = self.expression()?;
            expressions.push(self.annotate_end_of_expression(expression));
            if !matches!(self.peek().kind, Kind::Separator { .. }) && !stop(&self.peek().kind) {
                return unsupported("expected the end of an expression", self.peek());
            }
        }
    }

    /// A whole source file.
    pub fn file(mut self) -> Result<Term, ParseError> {
        let expressions = self.expressions_until(|kind| *kind == Kind::Eof)?;
        // An empty program is a block positioned at 1:1.
        if expressions.is_empty() {
            return Ok(block(
                expressions,
                Term::keywords(position(self.options, 1, 1)),
            ));
        }
        Ok(block(expressions, Term::list(Vec::new())))
    }
}
