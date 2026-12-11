//! A backslash inside a grapheme cluster of a string's text.
//!
//! Elixir reads the text of a string, a charlist or a quoted atom a grapheme
//! cluster at a time and unescapes it only once the whole text is read
//! (elixir_interpolation:extract/8, then unescape_chars/3). A Prepend
//! character (such as U+0600) joins the character after it, even a
//! backslash, so a backslash after one is read as text: the quote, `#{` or
//! escape after it is read as if no backslash came before. Yet the backslash
//! is still in the text Elixir unescapes, where it escapes what was read
//! after it.

use super::{EscapeError, Text};
use crate::lexer::scan::Scanner;

impl Scanner<'_> {
    /// Appends a grapheme cluster of a string's text, with a backslash in it
    /// applied as Elixir's unescaping applies it.
    pub(super) fn push_text_cluster(
        &mut self,
        cluster: &str,
        quote: char,
        text: &mut Text,
        invalid_escape: &mut Option<EscapeError>,
    ) {
        let Some(at) = cluster.find('\\') else {
            cluster.chars().for_each(|c| text.push_char(c));
            return;
        };
        cluster[..at].chars().for_each(|c| text.push_char(c));
        let rest = &cluster[at + 1..];
        if !rest.is_empty() {
            // Only marks can follow the backslash in its cluster. It escapes
            // the first byte of the mark, which unescaping keeps as it is
            // (unescape_map/1), so the backslash alone goes.
            rest.chars().for_each(|c| text.push_char(c));
            return;
        }
        match (self.peek(0), self.peek(1), self.peek(2)) {
            // The text ends with the backslash, which escapes nothing: at the
            // closing quote, at an interpolation, or at the end of the input,
            // which the string's loop reports.
            (None, ..) => text.push_char('\\'),
            (Some(c), ..) if c == quote => text.push_char('\\'),
            (Some('#'), Some('{'), _) => text.push_char('\\'),
            // Elixir reads an escaped quote as the quote alone, which this
            // backslash then escapes, and the string goes on.
            (Some('\\'), Some(c), _) if c == quote => {
                self.advance();
                self.advance();
                text.push_char(quote);
            }
            // Elixir reads `\#{` and a backslash before a line break as
            // written: this backslash escapes the backslash, and the rest
            // stays text.
            (Some('\\'), Some('#'), Some('{')) => self.push_read(3, text),
            (Some('\\'), Some('\n'), _) => self.push_read(2, text),
            (Some('\\'), Some('\r'), Some('\n')) => self.push_read(3, text),
            // After any other backslash Elixir reads the grapheme cluster
            // that follows as text; this backslash escapes the backslash, and
            // the cluster may hold a backslash of its own.
            (Some('\\'), ..) => {
                self.advance();
                text.push_char('\\');
                let mut next = String::new();
                self.text_cluster(&mut next);
                self.push_text_cluster(&next, quote, text, invalid_escape);
            }
            // Otherwise Elixir reads the characters after it as it reads them
            // after any backslash, and they form the same escape.
            _ => self.after_backslash(quote, text, invalid_escape),
        }
    }

    /// Reads `count` characters as text.
    fn push_read(&mut self, count: usize, text: &mut Text) {
        for _ in 0..count {
            if let Some(c) = self.advance() {
                text.push_char(c);
            }
        }
    }
}
