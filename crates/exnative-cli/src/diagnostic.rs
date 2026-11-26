use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::Path;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Span {
    pub file: String,
    pub line: u32,
    pub column: u32,
    pub end_line: Option<u32>,
    pub end_column: Option<u32>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Diagnostic {
    pub code: String,
    pub severity: String,
    pub message: String,
    pub span: Option<Span>,
    pub path: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub related: Vec<Related>,
    #[serde(skip)]
    excerpt: Option<SourceExcerpt>,
}

#[derive(Debug)]
struct SourceExcerpt {
    line: String,
    start: usize,
    length: usize,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Related {
    span: Span,
    message: String,
}

impl Diagnostic {
    pub fn error(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            severity: "error".into(),
            message: message.into(),
            span: None,
            path: Vec::new(),
            related: Vec::new(),
            excerpt: None,
        }
    }

    pub fn at(mut self, span: &Span) -> Self {
        self.span = Some(span.clone());
        self
    }

    pub fn related_at(mut self, span: &Span, message: impl Into<String>) -> Self {
        self.related.push(Related {
            span: span.clone(),
            message: message.into(),
        });
        self
    }

    pub fn source_excerpt(mut self, source: &Path, json: bool) -> Self {
        if !json && let Some(span) = &self.span {
            self.excerpt = SourceExcerpt::read(source, span);
        }
        self
    }

    pub fn print(&self, json: bool) {
        // Reporting an error must not panic if stderr is full or disconnected.
        // The caller still returns the original diagnostic's exit status.
        let _ = self.write(&mut io::stderr().lock(), json);
    }

    fn write(&self, output: &mut impl Write, json: bool) -> io::Result<()> {
        if json {
            match serde_json::to_string(self) {
                Ok(line) => writeln!(output, "{line}")?,
                Err(error) => writeln!(
                    output,
                    "error[EXN-INTERNAL]: cannot encode diagnostic: {error}"
                )?,
            }
        } else {
            writeln!(output, "{}[{}]: {}", self.severity, self.code, self.message)?;
            if let Some(span) = &self.span {
                writeln!(output, "  --> {}:{}:{}", span.file, span.line, span.column)?;
                if let Some(excerpt) = &self.excerpt {
                    let width = span.line.ilog10() as usize + 1;
                    writeln!(output, "{:width$} |", "")?;
                    writeln!(output, "{:>width$} | {}", span.line, excerpt.line)?;
                    writeln!(
                        output,
                        "{:width$} | {}{}",
                        "",
                        " ".repeat(excerpt.start),
                        "^".repeat(excerpt.length),
                    )?;
                }
            }
            for Related { span, message } in &self.related {
                writeln!(
                    output,
                    "  = {}:{}:{} {message}",
                    span.file, span.line, span.column
                )?;
            }
            if !self.path.is_empty() {
                writeln!(output, "  = reachable through {}", self.path.join(" -> "))?;
            }
        }
        Ok(())
    }
}

impl SourceExcerpt {
    fn read(source: &Path, span: &Span) -> Option<Self> {
        let line_index = span.line.checked_sub(1)? as usize;
        let start = span.column.checked_sub(1)? as usize;
        let same_file =
            std::path::absolute(source).ok()? == std::path::absolute(&span.file).ok()?;
        if !same_file {
            return None;
        }
        let file = File::open(source).ok()?;
        let line = BufReader::new(file.take(1024 * 1024))
            .lines()
            .nth(line_index)?
            .ok()?;
        let width = line.chars().count();
        if width > 160 || start > width {
            return None;
        }
        let line = line
            .chars()
            .map(|character| {
                if character.is_control() {
                    ' '
                } else {
                    character
                }
            })
            .collect();
        let length = match (span.end_line, span.end_column) {
            (Some(end_line), Some(end)) if end_line == span.line => {
                (end.saturating_sub(span.column) as usize).min(width.saturating_sub(start))
            }
            _ => 0,
        };
        Some(Self {
            line,
            start,
            length: length.max(1),
        })
    }
}
