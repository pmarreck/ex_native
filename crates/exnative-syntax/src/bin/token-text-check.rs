//! Compares the parser's Erlang term text, which yecc's "syntax error
//! before: " errors carry, with pinned OTP's `io_lib:format("~tp", [Term])`,
//! on the vectors tests/parser/token_text.exs writes: records of a u32
//! length and a term in Erlang's external format, then a u32 length and its
//! text, lengths big-endian.
//!
//!   token-text-check VECTORS
//!
//! Terms holding a float are skipped, and counted: the parser does not
//! write floats yet (see `erl_print.rs`). It fails when any other text
//! differs, or when there are no records.

use exnative_syntax::term::Term;
use exnative_syntax::{erl_text, etf};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [path] = args.as_slice() else {
        eprintln!("usage: token-text-check VECTORS");
        return ExitCode::from(2);
    };
    match run(path) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("token-text-check: {error}");
            ExitCode::from(2)
        }
    }
}

fn run(path: &str) -> Result<bool, String> {
    let bytes = std::fs::read(path).map_err(|error| format!("{path}: {error}"))?;
    let mut rest = bytes.as_slice();
    let (mut cases, mut failures, mut floats) = (0usize, 0usize, 0usize);
    while !rest.is_empty() {
        let term = field(&mut rest)?;
        let expected = String::from_utf8(field(&mut rest)?.to_vec())
            .map_err(|_| "a text that is not UTF-8".to_owned())?;
        let term =
            etf::decode(term).map_err(|error| format!("a term that does not decode: {error:?}"))?;
        if holds_float(&term) {
            floats += 1;
            continue;
        }
        cases += 1;
        let actual = erl_text(&term);
        if actual.as_deref() != Some(expected.as_str()) {
            failures += 1;
            if failures <= 20 {
                eprintln!("DIFFERS:\n  OTP:    {expected}\n  parser: {actual:?}");
            }
        }
    }
    println!(
        "{cases} terms: {failures} differ from io_lib:format(\"~tp\"); {floats} holding floats skipped"
    );
    Ok(cases > 0 && failures == 0)
}

fn holds_float(term: &Term) -> bool {
    match term {
        Term::Float(_) => true,
        Term::List { items, tail } => {
            items.iter().any(holds_float) || tail.as_deref().is_some_and(holds_float)
        }
        Term::Tuple(items) => items.iter().any(holds_float),
        Term::Map(pairs) => pairs.iter().any(|(k, v)| holds_float(k) || holds_float(v)),
        _ => false,
    }
}

/// The next length-prefixed field.
fn field<'a>(rest: &mut &'a [u8]) -> Result<&'a [u8], String> {
    let (length, tail) = rest.split_first_chunk::<4>().ok_or("a truncated length")?;
    let length = u32::from_be_bytes(*length) as usize;
    let field = tail.get(..length).ok_or("a truncated field")?;
    *rest = &tail[length..];
    Ok(field)
}
