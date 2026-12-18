//! Parse source and keep its structured warnings and syntax errors.
use super::{Diagnostic, Failure, Span, Term, warning};
use exnative_syntax::parse::{Options, ParseError, string_to_quoted_with_warnings};

pub(super) fn parse(file: &str, text: &str) -> Result<(Term, Vec<Diagnostic>), String> {
    parse_source(file, text).map_err(|failure| failure.0.message.clone())
}

pub(super) fn parse_source(file: &str, text: &str) -> Result<(Term, Vec<Diagnostic>), Failure> {
    let options = Options {
        columns: true,
        token_metadata: true,
    };
    let (parsed, warnings) = string_to_quoted_with_warnings(text, file, options);
    let forms = parsed.map_err(|error| match error {
        ParseError::Unsupported(reason) => Failure(Diagnostic::error(
            "EXN-UNSUPPORTED",
            format!("{file}: unsupported syntax: {reason}"),
        )),
        ParseError::Syntax(reason) => {
            let mut diagnostic =
                Diagnostic::error("EXN-SOURCE", format!("{file}: syntax error: {reason}"));
            if let Some((line, column)) = reason.position() {
                diagnostic = diagnostic.at(&Span {
                    file: file.to_owned(),
                    line: line as u32,
                    column: column.unwrap_or(1) as u32,
                    end_line: None,
                    end_column: None,
                });
            }
            Failure(diagnostic)
        }
    })?;
    let diagnostics: Vec<_> = warnings
        .into_iter()
        .map(|w| warning(file, w.line as u32, w.column.map(|c| c as u32), w.message))
        .collect();
    Ok((forms, diagnostics))
}

#[test]
fn project_syntax_error_identifies_the_opening_token() {
    let failure = parse_source("lib/entry.ex", "defmodule Broken do\n  def main(\n").unwrap_err();
    assert_eq!(failure.0.code, "EXN-SOURCE");
    assert!(failure.0.message.contains("missing terminator"));
    let span = failure.0.span.as_ref().unwrap();
    assert_eq!(
        (span.file.as_str(), span.line, span.column),
        ("lib/entry.ex", 2, 11)
    );
}

#[test]
fn standalone_syntax_error_survives_lowering() {
    let Err(failure) = super::lower(
        "broken.ex",
        "defmodule Incomplete do\n",
        Some(Default::default()),
    ) else {
        panic!("incomplete standalone module was accepted");
    };
    assert_eq!(failure.0.code, "EXN-SOURCE");
    let span = failure.0.span.as_ref().unwrap();
    assert_eq!(
        (span.file.as_str(), span.line, span.column),
        ("broken.ex", 1, 22)
    );
}
