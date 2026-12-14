use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Span {
    #[serde(deserialize_with = "frame_file")]
    pub file: String,
    pub line: u32,
    pub column: u32,
    pub end_line: Option<u32>,
    pub end_column: Option<u32>,
}

/// A diagnostic, boxed: most analysis functions return `Result<_, Diagnostic>`,
/// and an unboxed diagnostic of over 200 bytes would be copied on every
/// return. Fields are read and written through `Deref`.
#[derive(Debug, Deserialize, Serialize)]
#[serde(transparent)]
pub struct Diagnostic(Box<DiagnosticFields>);

impl std::ops::Deref for Diagnostic {
    type Target = DiagnosticFields;

    fn deref(&self) -> &DiagnosticFields {
        &self.0
    }
}

impl std::ops::DerefMut for Diagnostic {
    fn deref_mut(&mut self) -> &mut DiagnosticFields {
        &mut self.0
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DiagnosticFields {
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
        Self(Box::new(DiagnosticFields {
            code: code.into(),
            severity: "error".into(),
            message: message.into(),
            span: None,
            path: Vec::new(),
            related: Vec::new(),
            excerpt: None,
        }))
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

/// Whether a span is in the program's own source: the source file, or a
/// file in the project directory. Captured library code is not.
pub fn in_source(source: &Path, span: &Span) -> bool {
    source_file(source, span).is_some()
}

fn source_file(source: &Path, span: &Span) -> Option<PathBuf> {
    if source.is_dir() {
        let root = source.canonicalize().ok()?;
        let candidate = root.join(&span.file).canonicalize().ok()?;
        candidate.starts_with(&root).then_some(candidate)
    } else {
        (std::path::absolute(source).ok()? == std::path::absolute(&span.file).ok()?)
            .then(|| source.to_path_buf())
    }
}

impl SourceExcerpt {
    fn read(source: &Path, span: &Span) -> Option<Self> {
        let line_index = span.line.checked_sub(1)? as usize;
        let start = span.column.checked_sub(1)? as usize;
        let selected = source_file(source, span)?;
        let file = File::open(selected).ok()?;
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

#[cfg(test)]
mod tests {
    use super::{SourceExcerpt, Span};
    use crate::test_support::sandbox;

    fn span(file: &std::path::Path) -> Span {
        Span {
            file: file.to_string_lossy().into_owned(),
            line: 1,
            column: 1,
            end_line: None,
            end_column: None,
        }
    }

    #[test]
    fn project_excerpts_use_the_module_file_and_reject_outside_paths() {
        let sandbox = sandbox();
        let project = sandbox.path().join("project");
        std::fs::create_dir(&project).unwrap();
        let module = project.join("module.ex");
        let outside = sandbox.path().join("outside.ex");
        std::fs::write(&module, "defmodule Fixture do\n").unwrap();
        std::fs::write(&outside, "outside contents\n").unwrap();

        let excerpt = SourceExcerpt::read(&project, &span(&module)).unwrap();
        assert_eq!(excerpt.line, "defmodule Fixture do");
        assert!(SourceExcerpt::read(&project, &span(&outside)).is_none());
        assert!(
            SourceExcerpt::read(&project, &span(std::path::Path::new("../outside.ex"))).is_none()
        );
        assert!(SourceExcerpt::read(&module, &span(&outside)).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn project_excerpts_reject_symlinks_outside_the_project() {
        let sandbox = sandbox();
        let project = sandbox.path().join("project");
        std::fs::create_dir(&project).unwrap();
        let outside = sandbox.path().join("outside.ex");
        let link = project.join("linked.ex");
        std::fs::write(&outside, "outside contents\n").unwrap();
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        assert!(SourceExcerpt::read(&project, &span(&link)).is_none());
    }
}

thread_local! {
    /// The file table of the frontend frame being decoded (see wire::decode).
    static FRAME_FILES: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Runs `decode` with the frame's file table available to span decoding.
pub fn with_frame_files<T>(files: Vec<String>, decode: impl FnOnce() -> T) -> T {
    FRAME_FILES.with(|table| *table.borrow_mut() = files);
    let result = decode();
    FRAME_FILES.with(|table| table.borrow_mut().clear());
    result
}

/// A span's file: a path, or an index into the frame's file table, which
/// frontend frames use to avoid repeating a path in every span.
fn frame_file<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    struct FileVisitor;

    impl serde::de::Visitor<'_> for FileVisitor {
        type Value = String;

        fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
            formatter.write_str("a file path or a frame file index")
        }

        fn visit_str<E: serde::de::Error>(self, path: &str) -> Result<String, E> {
            Ok(path.to_owned())
        }

        fn visit_string<E: serde::de::Error>(self, path: String) -> Result<String, E> {
            Ok(path)
        }

        fn visit_u64<E: serde::de::Error>(self, index: u64) -> Result<String, E> {
            FRAME_FILES
                .with(|table| {
                    usize::try_from(index)
                        .ok()
                        .and_then(|index| table.borrow().get(index).cloned())
                })
                .ok_or_else(|| E::custom(format!("unknown frame file index {index}")))
        }
    }

    deserializer.deserialize_any(FileVisitor)
}
