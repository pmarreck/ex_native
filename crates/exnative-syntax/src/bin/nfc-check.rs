//! Compares the parser's NFC with pinned OTP's
//! `unicode:characters_to_nfc_list/1`, on the vectors tests/parser/nfc_tables.exs
//! writes: one `INPUT;OUTPUT` line per case, in hexadecimal code points.
//!
//!   nfc-check VECTORS
//!
//! It fails when any case differs, or when there are none.

use exnative_syntax::nfc;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [path] = args.as_slice() else {
        eprintln!("usage: nfc-check VECTORS");
        return ExitCode::from(2);
    };
    match run(path) {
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
