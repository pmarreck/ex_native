//! Names: words as Elixir's String.Tokenizer reads them, identifiers and
//! the keyword colon after them, and the warning for a name ending in `!`
//! or `?` directly before `=`.

use super::*;

impl Scanner<'_> {
    /// The word at the current position, read as Elixir's String.Tokenizer
    /// reads it (see `word.rs`): letters, digits and underscores, `@`, and a
    /// final `?` or `!`; the caller checks what it accepts.
    pub(super) fn word(&mut self, line: usize, column: usize) -> Result<Word, ParseError> {
        match word::word(&self.chars[self.position..]) {
            // The atom it makes may be at most 255 characters long.
            Ok(word) => {
                for _ in 0..word.length {
                    self.advance();
                }
                atom_from_identifier(&word.name, line, column).map(|()| word)
            }
            Err(WordError::Empty) => unsupported("this character", line, column),
            // Elixir suggests a simpler spelling of the word read so far,
            // or of the character alone, at that character, and otherwise
            // reports the character as an unexpected token.
            Err(WordError::Unexpected { offset, wrong }) => {
                let at = column + offset;
                let last = [wrong[wrong.len() - 1]];
                match crate::lexer::suggestion::suggestion(&wrong)
                    .or_else(|| crate::lexer::suggestion::suggestion(&last))
                {
                    Some(text) => Err(ParseError::Syntax(SyntaxError {
                        token: text,
                        ..SyntaxError::new(line, Some(at), "unexpected token: ")
                    })),
                    None => operator::unexpected_token(last[0], line, at),
                }
            }
            // Elixir places it at the word's last character when it can
            // suggest a simpler spelling, and at its start otherwise.
            Err(WordError::MixedScript(name)) => {
                let wrong: Vec<char> = name.chars().collect();
                let at = if crate::lexer::suggestion::has_suggestion(&wrong) {
                    column + wrong.len() - 1
                } else {
                    column
                };
                // Elixir follows its breakdown of the scripts with the
                // suggestion, or else a pointer to more information.
                let more = crate::lexer::suggestion::suggestion(&wrong)
                    .unwrap_or_else(|| messages::UNICODE_SYNTAX.to_owned());
                Err(ParseError::Syntax(SyntaxError {
                    message: Message::Pair(
                        messages::MIXED_SCRIPT.to_owned(),
                        messages::mixed_script(&wrong, word::scriptset) + &more,
                    ),
                    token: name,
                    ..SyntaxError::new(line, Some(at), "")
                }))
            }
        }
    }

    /// Whether `:` and whitespace follow, making the previous word a keyword
    /// key. The end of the input is not whitespace: Elixir reads `a:` there
    /// as `a` and a `:` it rejects.
    pub(super) fn keyword_colon(&mut self) -> bool {
        if self.peek(0) == Some(':')
            && self
                .peek(1)
                .is_some_and(|c| c == ' ' || c == '\n' || c == '\t' || c == '\r')
        {
            self.advance();
            return true;
        }
        false
    }

    /// `foo:bar`: after a word, a colon that is not `::` must be a keyword's,
    /// followed by whitespace, as Elixir's tokenizer requires.
    pub(super) fn colon_without_space(&self) -> bool {
        self.peek(0) == Some(':')
            && self
                .peek(1)
                .is_some_and(|c| c != ':' && !matches!(c, ' ' | '\n' | '\t' | '\r'))
    }

    pub(super) fn identifier(&mut self, line: usize, column: usize) -> Result<Kind, ParseError> {
        let word = self.word(line, column)?;
        let length = word.length;
        let name = word.name;
        if self.keyword_colon() {
            return Ok(Kind::KeywordKey(name));
        }
        if self.colon_without_space() {
            return keyword_without_space(&name, line, column);
        }
        if word.at {
            let kind = match word.kind {
                WordKind::Atom => "atom",
                _ => "identifier",
            };
            return invalid_character(kind, '@', &name, line, column);
        }
        // Names the quoted form reserves for its own nodes.
        if name == "__aliases__" || name == "__block__" {
            return error_with(messages::RESERVED_TOKEN, &name, line, column);
        }
        // An uppercase letter beyond ASCII starts only atom names: Elixir
        // reports that letter as an unexpected token.
        if word.kind == WordKind::Atom {
            let first = self.chars[self.position - word.length];
            return operator::unexpected_token(first, line, column);
        }
        Ok(match name.as_str() {
            "do" => Kind::Do,
            "end" => Kind::End,
            "fn" => Kind::Fn,
            "true" => Kind::True,
            "false" => Kind::False,
            "nil" => Kind::Nil,
            "else" => Kind::BlockKeyword("else"),
            "rescue" => Kind::BlockKeyword("rescue"),
            "catch" => Kind::BlockKeyword("catch"),
            "after" => Kind::BlockKeyword("after"),
            // A word operator before `/` names the operator (`&in/2`).
            word => match WORD_OPERATORS.iter().find(|&&operator| operator == word) {
                Some(_) if self.slash_follows() => Kind::Identifier(name),
                Some(operator) => Kind::Operator(operator),
                None => {
                    let written = self.written(length);
                    self.warn_ambiguous_before_equals("identifier", &written, line, column);
                    Kind::Identifier(name)
                }
            },
        })
    }

    /// The source of the `length` characters before the current position,
    /// as written.
    pub(super) fn written(&self, length: usize) -> String {
        self.chars[self.position - length..self.position]
            .iter()
            .collect()
    }

    /// `maybe_warn_for_ambiguous_bang_before_equals/6`: a name ending in `!`
    /// or `?` directly before `=`.
    pub(super) fn warn_ambiguous_before_equals(
        &mut self,
        what: &str,
        written: &str,
        line: usize,
        column: usize,
    ) {
        if self.peek(0) == Some('=')
            && let Some(message) = warnings::ambiguous_before_equals(what, written)
        {
            self.note_warning(line, column, message);
        }
    }
}
