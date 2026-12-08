//! Compares the parser's NFC with pinned OTP's
//! `unicode:characters_to_nfc_list/1`, on the vectors tests/parser/nfc_tables.exs
//! writes: one `INPUT;OUTPUT` line per case, in hexadecimal code points. With
//! SUGGESTIONS, the vectors tests/parser/suggestion_tables.exs writes, it also
//! compares the parser's NFKC with OTP's `unicode:characters_to_nfkc_list/1`
//! and its confusable skeleton with Elixir's
//! `String.Tokenizer.Security.confusable_skeleton/1`, and where the parser
//! places the error in an identifier that mixes scripts with where
//! `Code.string_to_quoted/2` does, which depends on both: one
//! `KIND;INPUT;OUTPUT` line per case, KIND `nfkc` or `skeleton` (OUTPUT in
//! code points) or `place` (OUTPUT `LINE:COLUMN`, or `ok`).
//!
//!   nfc-check VECTORS [SUGGESTIONS]
//!
//! It fails when any case differs, or when a file has none.

use exnative_syntax::parse::{self, Options, ParseError};
use exnative_syntax::{nfc, nfkc, skeleton};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (path, suggestions) = match args.as_slice() {
        [path] => (path, None),
        [path, suggestions] => (path, Some(suggestions)),
        _ => {
            eprintln!("usage: nfc-check VECTORS [SUGGESTIONS]");
            return ExitCode::from(2);
        }
    };
    let result = run(path).and_then(|ok| match suggestions {
        Some(suggestions) => Ok(run_suggestions(suggestions)? && ok),
        None => Ok(ok),
    });
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("nfc-check: {error}");
            ExitCode::from(2)
        }
    }
}

fn run(path: &str) -> Result<bool, String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
    let (mut cases, mut failures) = (0usize, 0usize);
    for line in text.lines().filter(|line| !line.is_empty()) {
        let (input, expected) = line
            .split_once(';')
            .ok_or_else(|| format!("no `;` in {line}"))?;
        let input = characters(input)?;
        let expected = characters(expected)?;
        let actual = nfc(&input);
        cases += 1;
        if actual != expected {
            failures += 1;
            if failures <= 20 {
                eprintln!(
                    "DIFFERS {}: OTP {}, parser {}",
                    hex(&input),
                    hex(&expected),
                    hex(&actual)
                );
            }
        }
    }
    println!("{cases} cases: {failures} differ from OTP's NFC");
    Ok(cases > 0 && failures == 0)
}

fn run_suggestions(path: &str) -> Result<bool, String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
    let (mut cases, mut failures) = (0usize, 0usize);
    for line in text.lines().filter(|line| !line.is_empty()) {
        let mut fields = line.splitn(3, ';');
        let (Some(kind), Some(input), Some(expected)) =
            (fields.next(), fields.next(), fields.next())
        else {
            return Err(format!("not KIND;INPUT;OUTPUT: {line}"));
        };
        let input = characters(input)?;
        let chars: Vec<char> = input.chars().collect();
        let text = |chars: &[char]| hex(&chars.iter().collect::<String>());
        let (expected, actual) = match kind {
            "nfkc" => (hex(&characters(expected)?), text(&nfkc(&chars))),
            "skeleton" => (hex(&characters(expected)?), text(&skeleton(&chars))),
            "place" => (expected.to_owned(), place(&input)),
            other => return Err(format!("unknown kind {other} in {line}")),
        };
        cases += 1;
        if actual != expected {
            failures += 1;
            if failures <= 20 {
                eprintln!(
                    "DIFFERS {kind} {}: expected {expected}, parser {actual}",
                    hex(&input)
                );
            }
        }
    }
    println!(
        "{cases} cases: {failures} differ from OTP's NFKC, Elixir's confusable skeleton or where Elixir places the error"
    );
    Ok(cases > 0 && failures == 0)
}

/// Where the parser places the error in `source`, as `LINE:COLUMN`, or `ok`.
fn place(source: &str) -> String {
    let options = Options {
        columns: true,
        token_metadata: false,
    };
    match parse::string_to_quoted(source, "nofile", options) {
        Ok(_) => "ok".to_owned(),
        Err(ParseError::Syntax(error)) => match error.position() {
            Some((line, Some(column))) => format!("{line}:{column}"),
            Some((line, None)) => format!("{line}"),
            None => format!("no position ({error})"),
        },
        Err(ParseError::Unsupported(message)) => format!("unsupported ({message})"),
    }
}

fn characters(field: &str) -> Result<String, String> {
    field
        .split_whitespace()
        .map(|digits| {
            u32::from_str_radix(digits, 16)
                .ok()
                .and_then(char::from_u32)
                .ok_or_else(|| format!("not a character: {digits}"))
        })
        .collect()
}

fn hex(text: &str) -> String {
    text.chars()
        .map(|c| format!("{:04X}", u32::from(c)))
        .collect::<Vec<_>>()
        .join(" ")
}
