//! The tokenizer rules the whole-error rescan of the older mutation seeds
//! found: a `do` that Elixir rejects as it tokenizes is rejected in
//! interpolated code too, and a newline after a `.` keeps the indentation,
//! which decides Elixir's hint for an `end` without a `do`. Each expectation
//! is pinned Elixir's output on the same input.

use super::messages::{UNEXPECTED_RESERVED_WORD, end_hint};
use super::tokenize;
use crate::errors::{Message, SyntaxError};
use crate::lalr::messages::INVALID_DO;
use crate::parse::ParseError;

fn error(source: &str) -> SyntaxError {
    match tokenize(source) {
        Err(ParseError::Syntax(error)) => error,
        other => panic!("no syntax error for {source:?}: {other:?}"),
    }
}

fn reserved(suffix: &str) -> Message {
    Message::Pair(UNEXPECTED_RESERVED_WORD.to_owned(), suffix.to_owned())
}

#[test]
fn rejects_a_do_after_a_comma_in_interpolated_code() {
    for (source, at) in [
        ("\"#{f(a, do.: 1)}\"", (1, 9)),
        ("\"\"\"\n#{the x,\n  do not `y`}\n\"\"\"", (3, 3)),
        ("f(a, do: 1)\nx(a,\n do 1)", (3, 2)),
    ] {
        let found = error(source);
        assert_eq!(found.position(), Some((at.0, Some(at.1))), "{source:?}");
        assert_eq!(
            (found.message, found.token.as_str()),
            (reserved(INVALID_DO), "do"),
            "{source:?}"
        );
    }
}

#[test]
fn keeps_the_indentation_across_a_newline_after_a_dot() {
    // `receive do` follows `us.` and a newline, so its `do` keeps the
    // indentation of `x = us.` (none); the `end` on line 6, indented more,
    // closes it, which Elixir notes as the likely culprit when the next
    // `end` closes nothing.
    let lines = [
        "x = us",
        "        receive do",
        "          case a do",
        "            b -> c",
        "          end",
        "        end",
        "    end",
        "",
    ];
    let error_for = |first: &str| {
        error(
            &[first]
                .into_iter()
                .chain(lines[1..].iter().copied())
                .collect::<Vec<_>>()
                .join("\n"),
        )
    };
    let found = error_for("x = us.");
    assert_eq!(found.position(), Some((7, Some(5))));
    assert_eq!(found.message, reserved(&end_hint(6)));
    // Without the `.`, the `do` takes its own line's indentation: no hint.
    assert_eq!(error_for("x = us").message, reserved(""));
    // Nor is a `do` after a `.` and a newline compared with an enclosing
    // `do` at its own line's indentation: no hint for the missing `end`.
    let found = error("defmodule M do\n  def f do\n    x.\n  g do\n  end\nend\n");
    assert_eq!(
        found.message,
        Message::Text("missing terminator: end".to_owned())
    );
}
