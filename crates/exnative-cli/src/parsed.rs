//! `exn parsed [--columns] [--token-metadata] [--require-else] FILE OUT`: the frontend's parse
//! of a source file
//! with ExNative's own parser (crates/exnative-syntax) in place of Elixir's
//! `Code.string_to_quoted/2`. The frontend runs it with the path the
//! compiler gives it in `EXN_PARSER` (frontend/parser.exs).
//!
//! It writes to OUT one term in the external term format. A file, not
//! stdout: under wine, the Windows compiler's stdout lost all but the first
//! 932 of 3,195 bytes when a Windows process read it through a pipe, with
//! exit status 0, though the same bytes arrived whole through a Unix pipe,
//! into a file, or from another program through the same kind of pipe.
//! The term is:
//!
//! - `{ok, Tree, Warnings}` for source Elixir parses;
//! - `{missing_else, {Line, Column, Message}, Warnings}` for a missing
//!   fallback in application source when requested by the frontend;
//! - `{error, {Meta, Message, Token}, Warnings}` for source Elixir rejects,
//!   the error as `Code.string_to_quoted/2` returns it, which the frontend
//!   raises as Elixir's exception;
//! - `{unsupported, Reason, Warnings}` for source the parser does not
//!   handle yet, which the frontend reports as such, never parsing it some
//!   other way.
//!
//! `Warnings` are the warnings Elixir's parser emits for the source, as
//! `:elixir.emit_warnings/3` takes them: `{Location, Message}` pairs, the
//! location `{Line, Column}` or a line, the last warning first.
//! `--columns` and `--token-metadata` select the options of those names:
//! both as the frontend parses a single file, `--columns` alone as Elixir's
//! compiler parses a project's files.

use exnative_syntax::etf;
use exnative_syntax::parse::{Options, ParseError, string_to_quoted_with_warnings};
use exnative_syntax::term::Term;
use exnative_syntax::warnings::Warning;
use std::ffi::OsString;
use std::process::ExitCode;

/// Runs `exn parsed` with the arguments after `parsed`.
pub(crate) fn run(args: &[OsString]) -> ExitCode {
    let mut options = Options::default();
    let mut require_else = false;
    let mut paths = Vec::new();
    for arg in args {
        match arg.to_str() {
            Some("--columns") => options.columns = true,
            Some("--token-metadata") => options.token_metadata = true,
            Some("--require-else") => require_else = true,
            _ => paths.push(arg),
        }
    }
    let [file, out] = paths[..] else {
        eprintln!("usage: exn parsed [--columns] [--token-metadata] [--require-else] FILE OUT");
        return ExitCode::from(2);
    };
    let bytes = match std::fs::read(file) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!(
                "exn parsed: cannot read {}: {error}",
                file.to_string_lossy()
            );
            return ExitCode::FAILURE;
        }
    };
    let term = parsed(&bytes, &file.to_string_lossy(), options, require_else);
    match std::fs::write(out, etf::encode(&term)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!(
                "exn parsed: cannot write {}: {error}",
                out.to_string_lossy()
            );
            ExitCode::FAILURE
        }
    }
}

/// The parse of `bytes` as the term `exn parsed` prints.
fn parsed(bytes: &[u8], file: &str, options: Options, require_else: bool) -> Term {
    // The frontend converts the source to a charlist first, as
    // `Code.string_to_quoted/2` does, which raises for bytes that are not
    // UTF-8; they never reach the parser from there.
    let Ok(source) = std::str::from_utf8(bytes) else {
        return outcome("unsupported", Term::binary("source that is not UTF-8"), &[]);
    };
    let (result, warnings) = string_to_quoted_with_warnings(source, file, options);
    match result {
        Ok(tree) => {
            if require_else && let Err(error) = crate::explicit_else::check(&tree) {
                let detail = Term::tuple(vec![
                    Term::int(error.line),
                    error.column.map_or_else(|| Term::atom("nil"), Term::int),
                    Term::binary(&error.message),
                ]);
                return outcome("missing_else", detail, &warnings);
            }
            outcome("ok", tree, &warnings)
        }
        Err(ParseError::Syntax(error)) => outcome("error", error.to_term(), &warnings),
        Err(ParseError::Unsupported(reason)) => {
            outcome("unsupported", Term::binary(&reason), &warnings)
        }
    }
}

fn outcome(tag: &str, value: Term, warnings: &[Warning]) -> Term {
    let warnings = warnings
        .iter()
        .rev()
        .map(|warning| {
            let line = Term::int(warning.line as i64);
            let location = match warning.column {
                Some(column) => Term::tuple(vec![line, Term::int(column as i64)]),
                None => line,
            };
            Term::tuple(vec![location, Term::binary(&warning.message)])
        })
        .collect();
    Term::tuple(vec![Term::atom(tag), value, Term::list(warnings)])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(source: &str) -> Term {
        parsed(source.as_bytes(), "nofile", Options::default(), false)
    }

    #[test]
    fn gives_the_tree_with_warnings_last_first() {
        let term = plain("f(a, b: 1,)\n:\"ok\"\n");
        let Term::Tuple(items) = term else {
            panic!("not a tuple: {term:?}");
        };
        assert_eq!(items[0], Term::atom("ok"));
        let Term::List {
            items: warnings, ..
        } = &items[2]
        else {
            panic!("no warnings list");
        };
        // The tokenizer's needless quotes come before the parser's trailing
        // comma, so the comma is first here.
        let warning = |line, column, message| {
            Term::tuple(vec![
                Term::tuple(vec![Term::int(line), Term::int(column)]),
                Term::binary(message),
            ])
        };
        assert_eq!(warnings.len(), 2);
        assert_eq!(
            warnings[0],
            warning(
                1,
                10,
                "trailing commas are not allowed inside function/macro call arguments"
            )
        );
        let Term::Tuple(quoted) = &warnings[1] else {
            panic!("not a warning: {:?}", warnings[1]);
        };
        assert_eq!(quoted[0], Term::tuple(vec![Term::int(2), Term::int(1)]));
    }

    #[test]
    fn gives_elixirs_error_for_rejected_source() {
        let Term::Tuple(items) = plain("[1, 2\n") else {
            panic!("not a tuple");
        };
        assert_eq!(items[0], Term::atom("error"));
        assert_eq!(items[2], Term::list(vec![]));
    }

    #[test]
    fn declines_source_that_is_not_utf8() {
        let term = parsed(b"\xff", "nofile", Options::default(), false);
        let Term::Tuple(items) = term else {
            panic!("not a tuple");
        };
        assert_eq!(items[0], Term::atom("unsupported"));
    }
}
