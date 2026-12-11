//! Heredocs: the lines between `"""` or `'''` delimiters, each losing the
//! closing delimiter's indentation, as text and interpolations; sigil
//! heredocs read their bodies here too.

use super::{Text, escape_at, finish};
use crate::lexer::grapheme::is_prepend;
use crate::lexer::scan::{Opened, Scanner, error_with};
use crate::lexer::{Kind, Part, messages, warnings};
use crate::parse::ParseError;

impl Scanner<'_> {
    /// A `"""` or `'''` heredoc: lines after the opening delimiter's line up
    /// to the closing delimiter, each losing the closing delimiter's
    /// indentation.
    pub(super) fn heredoc(
        &mut self,
        quote: char,
        line: usize,
        column: usize,
    ) -> Result<Kind, ParseError> {
        let (text, parts, indentation) = self.heredoc_body(quote, false, true, line, column)?;
        finish(quote, text, parts, Some(indentation), line, column)
    }

    /// The text and parts of a heredoc opened by three `quote` characters,
    /// and the closing delimiter's indentation. With `raw_escapes`, escapes stay as
    /// written (sigils); with `interpolate`, `#{...}` becomes a code part.
    pub(in crate::lexer::scan) fn heredoc_body(
        &mut self,
        quote: char,
        raw_escapes: bool,
        interpolate: bool,
        line: usize,
        column: usize,
    ) -> Result<(Text, Vec<Part>, usize), ParseError> {
        for _ in 0..3 {
            self.advance();
        }
        while matches!(self.peek(0), Some(' ' | '\t')) {
            self.advance();
        }
        if self.peek(0) == Some('\r') && self.peek(1) == Some('\n') {
            self.advance();
        }
        // Elixir places text after the opening delimiter just past it.
        if self.advance() != Some('\n') {
            return error_with(
                messages::HEREDOC_HEADER,
                &quote.to_string().repeat(3),
                line,
                column + 3,
            );
        }
        let (pieces, indent) = self.heredoc_pieces(quote, interpolate, line, column)?;
        let mut text = Text::default();
        let mut parts = Vec::new();
        // As in strings, segments are cut before escapes apply; the first
        // always counts, since Elixir reads the body after a newline.
        let mut pending = true;
        // The first line indented less than the closing delimiter, which
        // Elixir warns of (`maybe_heredoc_warn/4`): a non-blank line whose
        // first character other than a space or tab comes before the
        // closing indentation. Space before an interpolation is no line.
        let mut outdented: Option<usize> = None;
        for piece in pieces {
            let (raw, starts_line, ends_line, piece_line) = match piece {
                Piece::Code(part) => {
                    if pending {
                        parts.push(Part::Text(text.take()));
                    }
                    pending = false;
                    parts.push(part);
                    continue;
                }
                Piece::Text {
                    raw,
                    starts_line,
                    ends_line,
                    line,
                } => (raw, starts_line, ends_line, line),
            };
            // A line loses up to the closing indentation in spaces or tabs;
            // text after an interpolation's `}` is not at a line's start.
            let spaces = raw.iter().take_while(|&&c| c == ' ' || c == '\t').count();
            let blank = raw[spaces..].is_empty() || (ends_line && raw[spaces..] == ['\r']);
            if starts_line && spaces < indent && !blank && outdented.is_none() {
                outdented = Some(piece_line);
            }
            let content = if starts_line {
                &raw[spaces.min(indent)..]
            } else {
                &raw[..]
            };
            let mut joined = false;
            let mut index = 0;
            while index < content.len() {
                let c = content[index];
                index += 1;
                match c {
                    // An escaped closing delimiter loses its backslash even
                    // where other escapes stay as written, unless a Prepend
                    // character took the backslash into its cluster, which
                    // Elixir reads as text.
                    '\\' if raw_escapes
                        && !after_prepend(content, index - 1)
                        && content[index..].starts_with(&[quote, quote, quote]) =>
                    {
                        (0..3).for_each(|_| text.push_char(quote));
                        index += 3;
                    }
                    '\\' if raw_escapes => {
                        text.push_char('\\');
                        if let Some(&next) = content.get(index) {
                            text.push_char(next);
                            index += 1;
                        }
                    }
                    // A backslash ending the line (before LF or CRLF) joins the
                    // next line, which is still trimmed.
                    '\\' if ends_line && (index == content.len() || content[index..] == ['\r']) => {
                        joined = true;
                        index = content.len();
                    }
                    // Before an interpolation only a backslash a Prepend
                    // character took into its cluster can end the text,
                    // and with nothing to escape Elixir keeps it.
                    '\\' if index == content.len() && !ends_line => text.push_char('\\'),
                    '\\' => match escape_at(content, &mut index) {
                        Ok(escaped) => text.push_escaped(escaped),
                        Err(error) => return error.report(line, column),
                    },
                    c => text.push_char(c),
                }
                pending = true;
            }
            if ends_line {
                pending = true;
                if !joined {
                    text.push_char('\n');
                }
            }
        }
        if pending && !parts.is_empty() {
            parts.push(Part::Text(text.take()));
        }
        if let Some(outdented) = outdented {
            self.note_warning(outdented, column, warnings::outdented_heredoc(quote));
        }
        Ok((text, parts, indent))
    }

    /// A heredoc's body up to its closing delimiter, as pieces of text and
    /// interpolations, and the closing delimiter's indentation. Code inside an
    /// interpolation is scanned in place, so it may span lines and hold
    /// heredocs of its own; the delimiter closes only at the start of a line.
    fn heredoc_pieces(
        &mut self,
        quote: char,
        interpolate: bool,
        line: usize,
        column: usize,
    ) -> Result<(Vec<Piece>, usize), ParseError> {
        let mut pieces = Vec::new();
        let mut starts_line = true;
        loop {
            if starts_line {
                // The closing delimiter's indentation: spaces and tabs, one each.
                let mut spaces = 0;
                while matches!(self.peek(spaces), Some(' ' | '\t')) {
                    spaces += 1;
                }
                if (0..3).all(|offset| self.peek(spaces + offset) == Some(quote)) {
                    for _ in 0..spaces + 3 {
                        self.advance();
                    }
                    return Ok((pieces, spaces));
                }
            }
            let piece_line = self.line;
            let mut raw = String::new();
            let ends_line = loop {
                match self.peek(0) {
                    None => {
                        return Opened::heredoc(quote, line, column)
                            .unterminated(self.line, self.column);
                    }
                    Some('\n') => {
                        self.advance();
                        break true;
                    }
                    Some('#') if interpolate && self.peek(1) == Some('{') => break false,
                    // An escaped character is kept with its backslash (so `\#{`
                    // starts no interpolation), except a line break, which
                    // ends the line as any other.
                    Some('\\') if !matches!(self.peek(1), None | Some('\n' | '\r')) => {
                        raw.extend(self.advance());
                        self.text_cluster(&mut raw);
                    }
                    Some(_) => self.text_cluster(&mut raw),
                }
            };
            pieces.push(Piece::Text {
                raw: raw.chars().collect(),
                starts_line,
                ends_line,
                line: piece_line,
            });
            if !ends_line {
                pieces.push(Piece::Code(
                    self.interpolation(&Opened::heredoc(quote, line, column))?,
                ));
            }
            starts_line = ends_line;
        }
    }
}

/// A piece of a heredoc's body: the text of a line, or of the part of one
/// before or after an interpolation, or an interpolation.
enum Piece {
    Text {
        raw: Vec<char>,
        starts_line: bool,
        ends_line: bool,
        /// The line it starts on.
        line: usize,
    },
    Code(Part),
}

/// Whether the character at `at` follows a Prepend character, whose
/// grapheme cluster it then belongs to.
fn after_prepend(content: &[char], at: usize) -> bool {
    at.checked_sub(1)
        .is_some_and(|before| is_prepend(content[before]))
}
