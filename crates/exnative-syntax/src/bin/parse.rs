//! Prints the tree ExNative's parser returns for a file, in Elixir's
//! notation, or the error it reports: a tool for looking at one case.
//!
//!   parse [--tokens] FILE
//!
//! `--tokens` parses with columns and token metadata, as the frontend does.

use exnative_syntax::diff::elixir_like;
use exnative_syntax::parse::{Options, string_to_quoted};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (tokens, file) = match args.as_slice() {
        [flag, file] if flag == "--tokens" => (true, file),
        [file] => (false, file),
        _ => {
            eprintln!("usage: parse [--tokens] FILE");
            return ExitCode::from(2);
        }
    };
    let source = match std::fs::read_to_string(file) {
        Ok(source) => source,
        Err(error) => {
            eprintln!("parse: {file}: {error}");
            return ExitCode::from(2);
        }
    };
    let options = Options {
        columns: tokens,
        token_metadata: tokens,
    };
    match string_to_quoted(&source, file, options) {
        Ok(tree) => {
            println!("{}", elixir_like(&tree));
            ExitCode::SUCCESS
        }
        Err(error) => {
            println!("{error:?}");
            ExitCode::FAILURE
        }
    }
}
