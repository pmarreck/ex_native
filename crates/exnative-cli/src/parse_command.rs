//! `exn parse`: prints the tree ExNative's parser (crates/exnative-syntax)
//! returns for a file, in Elixir's notation, or the error it reports, and
//! its warnings on stderr; with `--compare`, compares them with what pinned
//! Elixir's parser returns instead. A tool for trying the parser on any
//! file.
//!
//!   exn parse FILE [--tokens] [--compare] [--elixir PATH]
//!
//! `--tokens` parses with columns and token metadata, as the frontend does;
//! without it, with Elixir's defaults (line numbers only). `--compare` runs
//! Elixir's `Code.string_to_quoted/2` on the file with the options the
//! parser oracle uses (tests/parser/oracle.exs) and reports whether the
//! parser returns the same tree, or rejects the source with the same error,
//! and the same warnings, and otherwise the first difference. It runs the
//! compiler's pinned Elixir, as the frontend does, or `--elixir`.
//!
//! Exit status: 0 for a tree printed or a match, 1 for a syntax error,
//! source the parser does not support yet, or a difference from Elixir, and
//! 2 for a usage or input error.

use crate::Failure;
use exnative_syntax::diff::{ancestor, elixir_like, first_difference};
use exnative_syntax::errors::elixir_position;
use exnative_syntax::etf;
use exnative_syntax::parse::{Options, ParseError, string_to_quoted_with_warnings};
use exnative_syntax::term::Term;
use exnative_syntax::warnings::{self, Outcome, Warning};
use std::process::{Command, ExitCode};

const USAGE: &str = "usage: exn parse FILE [--tokens] [--compare] [--elixir PATH]";
const HELP: &str = "Prints the tree ExNative's own parser returns for FILE, in Elixir's
notation, or the syntax error it reports, and its warnings on stderr.

  --tokens       parse with columns and token metadata, as the compiler does
  --compare      compare the tree or error and the warnings with pinned
                 Elixir's Code.string_to_quoted/2 instead, and report the
                 first difference
  --elixir PATH  the Elixir to compare with (default: the compiler's pinned
                 Elixir, which its frontend runs)

Exit status: 0 for a tree or a match, 1 for a syntax error, unsupported
source or a difference, 2 for a usage or input error.";

/// What Elixir is asked to do: parse the file as the oracle does, in the
/// two steps `Code.string_to_quoted/2` takes, and print its version, the
/// status (0 for a tree, 1 for an error), the result and the warnings it
/// would emit (src/warnings.rs) in the external term format, in
/// hexadecimal so that stdout stays text.
const ELIXIR_SCRIPT: &str = r#"
[file, set] = System.argv()
extra = if set == "tokens", do: [columns: true, token_metadata: true], else: []
options = [file: file, emit_warnings: false] ++ extra
emitted = fn warnings ->
  for {location, message} <- Enum.reverse(warnings) do
    {line, column} =
      case location do
        {line, column} -> {line, column}
        line when is_integer(line) -> {line, nil}
      end

    {line, column, IO.chardata_to_string(message)}
  end
end
{status, term, warnings} =
  case :elixir.string_to_tokens(to_charlist(File.read!(file)), 1, 1, file, options) do
    {:ok, tokens, tokenizer} ->
      case :elixir.tokens_to_quoted(tokens, file, options) do
        {:ok, ast, parser} -> {0, ast, emitted.(tokenizer) ++ emitted.(parser)}
        {:error, reason} -> {1, reason, emitted.(tokenizer)}
      end
    {:error, reason} -> {1, reason, []}
  end
IO.puts(System.version())
IO.puts(status)
IO.puts(Base.encode16(:erlang.term_to_binary(term, [:deterministic])))
IO.puts(Base.encode16(:erlang.term_to_binary(warnings, [:deterministic])))
"#;

struct Arguments {
    tokens: bool,
    compare: bool,
    elixir: Option<String>,
    file: String,
}

/// The arguments after `parse`, or `None` when help was asked for.
fn arguments(args: &[String]) -> Result<Option<Arguments>, String> {
    let mut tokens = false;
    let mut compare = false;
    let mut elixir = None;
    let mut file = None;
    let mut args = args.iter().cloned();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--tokens" => tokens = true,
            "--compare" => compare = true,
            "--elixir" => elixir = Some(args.next().ok_or("--elixir needs a path")?),
            "--help" | "-h" => return Ok(None),
            flag if flag.starts_with("--") => return Err(format!("unknown option {flag}")),
            _ if file.is_none() => file = Some(arg),
            _ => return Err("one FILE only".to_owned()),
        }
    }
    let file = file.ok_or("no FILE given")?;
    Ok(Some(Arguments {
        tokens,
        compare,
        elixir,
        file,
    }))
}

/// Runs `exn parse` with the arguments after `parse`. `pinned` gives the
/// command that starts the compiler's pinned Elixir, for `--compare`
/// without `--elixir`.
pub(crate) fn run(args: &[String], pinned: impl FnOnce() -> Result<Command, Failure>) -> ExitCode {
    let args = match arguments(args) {
        Ok(Some(args)) => args,
        Ok(None) => {
            println!("{USAGE}\n\n{HELP}");
            return ExitCode::SUCCESS;
        }
        Err(error) => {
            eprintln!("exn parse: {error}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let source = match std::fs::read_to_string(&args.file) {
        Ok(source) => source,
        Err(error) => {
            eprintln!("exn parse: {}: {error}", args.file);
            return ExitCode::from(2);
        }
    };
    let options = Options {
        columns: args.tokens,
        token_metadata: args.tokens,
    };
    let (ours, our_warnings) = string_to_quoted_with_warnings(&source, &args.file, options);
    if !args.compare {
        for warning in &our_warnings {
            let column = warning
                .column
                .map_or(String::new(), |column| format!(":{column}"));
            eprintln!(
                "warning: {}\n  {}:{}{column}",
                warning.message, args.file, warning.line
            );
        }
        return match ours {
            Ok(tree) => {
                println!("{}", elixir_like(&tree));
                ExitCode::SUCCESS
            }
            Err(ParseError::Syntax(error)) => {
                println!("{}: syntax error: {error}", args.file);
                ExitCode::FAILURE
            }
            Err(ParseError::Unsupported(reason)) => {
                println!("{}: not supported by this parser yet: {reason}", args.file);
                ExitCode::FAILURE
            }
        };
    }
    let set = if args.tokens { "tokens" } else { "plain" };
    let elixir = match &args.elixir {
        Some(path) => Ok(Command::new(path)),
        None => pinned().map_err(|(_, diagnostic)| diagnostic.message.clone()),
    };
    let result = elixir.and_then(|elixir| elixir_result(elixir, &args.file, set));
    let (version, status, payload, warnings_payload) = match result {
        Ok(result) => result,
        Err(error) => {
            eprintln!("exn parse: {error}");
            return ExitCode::from(2);
        }
    };
    let (Ok(expected), Ok(expected_warnings)) =
        (etf::decode(&payload), etf::decode(&warnings_payload))
    else {
        eprintln!("exn parse: could not decode Elixir's result");
        return ExitCode::from(2);
    };
    let (same_tree, report) = compare(status, &payload, &expected, &ours);
    let (same_warnings, warnings_report) = compare_warnings(&expected_warnings, &our_warnings);
    let same = same_tree && same_warnings;
    let report = report + &warnings_report;
    let verdict = if same { "matches" } else { "differs from" };
    println!(
        "{}: the parser {verdict} Elixir {version} ({set} options): {report}",
        args.file
    );
    if same {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Elixir's version, status, result and warnings for the file, the result
/// and the warnings in the external term format as Elixir encoded them.
fn elixir_result(
    mut elixir: Command,
    file: &str,
    set: &str,
) -> Result<(String, u8, Vec<u8>, Vec<u8>), String> {
    let program = elixir.get_program().to_string_lossy().into_owned();
    let output = elixir
        .args(["-e", ELIXIR_SCRIPT, "--", file, set])
        .output()
        .map_err(|error| format!("could not run {program}: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "{program} failed ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim_end()
        ));
    }
    let text = String::from_utf8(output.stdout).map_err(|_| "Elixir's output is not UTF-8")?;
    let mut lines = text.lines();
    let mut next = |what: &str| lines.next().ok_or(format!("Elixir printed no {what}"));
    let version = next("version")?.to_owned();
    let status = match next("status")? {
        "0" => 0,
        "1" => 1,
        other => return Err(format!("Elixir printed the status {other:?}")),
    };
    let result = hex(next("result")?)?;
    Ok((version, status, result, hex(next("warnings")?)?))
}

fn hex(text: &str) -> Result<Vec<u8>, String> {
    let digit = |byte: u8| match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(format!(
            "Elixir's result has the character {:?}",
            byte as char
        )),
    };
    let bytes = text.as_bytes();
    if bytes.len() % 2 != 0 {
        return Err("Elixir's result has an odd number of digits".to_owned());
    }
    bytes
        .chunks(2)
        .map(|pair| Ok(digit(pair[0])? << 4 | digit(pair[1])?))
        .collect()
}

/// Whether the parser's warnings are Elixir's, in Elixir's order, and what
/// to add to the report: nothing when neither warns.
fn compare_warnings(expected: &Term, ours: &[Warning]) -> (bool, String) {
    match warnings::compare(expected, ours) {
        Outcome::Same if ours.is_empty() => (true, String::new()),
        Outcome::Same => {
            let plural = if ours.len() == 1 { "" } else { "s" };
            (
                true,
                format!(", and the same {} warning{plural}", ours.len()),
            )
        }
        Outcome::Missing | Outcome::Spurious => (
            false,
            format!(
                "\n  but not the same warnings\n  Elixir: {}\n  parser: {}",
                elixir_like(expected),
                elixir_like(&warnings::to_term(ours))
            ),
        ),
    }
}

/// Whether the parser's result is Elixir's, and what to say about it.
/// A tree must be Elixir's byte for byte once encoded, and an error
/// Elixir's whole `{meta, message, token}`, as the corpus comparison
/// requires (crates/exnative-syntax-tools/src/bin/parser-compare/main.rs).
fn compare(
    status: u8,
    payload: &[u8],
    expected: &Term,
    ours: &Result<Term, ParseError>,
) -> (bool, String) {
    match (status, ours) {
        (0, Ok(tree)) if etf::encode(tree) == payload => (true, "the same tree".to_owned()),
        (0, Ok(tree)) => match first_difference(expected, tree) {
            Some((at, theirs, mine)) => {
                let context =
                    |term| ancestor(term, &at, 2).map_or_else(|| "?".to_owned(), elixir_like);
                let report = format!(
                    "the trees differ at {at}\n  Elixir: {}\n  parser: {}\n  Elixir context: {}\n  parser context: {}",
                    elixir_like(&theirs),
                    elixir_like(&mine),
                    context(expected),
                    context(tree)
                );
                (false, report)
            }
            None => (false, "equal trees with different encodings".to_owned()),
        },
        (_, Ok(_)) => (
            false,
            format!(
                "Elixir rejects the source, the parser returns a tree\n  Elixir: {}",
                elixir_like(expected)
            ),
        ),
        (0, Err(ParseError::Syntax(error))) => (
            false,
            format!("Elixir parses the source, the parser reports a syntax error: {error}"),
        ),
        (_, Err(ParseError::Syntax(error))) if error.to_term() == *expected => {
            (true, format!("both reject it with the same error: {error}"))
        }
        (_, Err(ParseError::Syntax(error))) => {
            let place = if elixir_position(expected) == error.position() {
                "at the same position"
            } else {
                "at another position"
            };
            let report = format!(
                "both reject it, with different errors {place}\n  Elixir: {}\n  parser: {}",
                elixir_like(expected),
                elixir_like(&error.to_term())
            );
            (false, report)
        }
        (_, Err(ParseError::Unsupported(reason))) => (
            false,
            format!("the parser does not support this source yet: {reason}"),
        ),
    }
}
