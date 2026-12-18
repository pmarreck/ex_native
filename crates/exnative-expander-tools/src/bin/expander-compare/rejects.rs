//! The other half of the comparison: programs Elixir rejects
//! (tests/expander/rejects), each recorded by the oracle as the errors
//! Elixir reports, in order, and the exception it raised to stop when that
//! is not a `CompileError`. The expander must reject each with errors at
//! the same lines and columns and the same exception, and the case's
//! directory names the reason of its first error: `raises` for a case
//! whose only error is an exception, `multiple` for one with several. The
//! cases it rejects so are exactly those --rejecting lists. Every reason
//! the expander's source gives `file_error`, `function_error` or
//! `module_error` has a case, but for those --uncovered lists, each with
//! why no source reaches it yet. A case compiles as the frontend compiles
//! any program, a script's statements wrapped in a module of their own
//! (crates/exnative-expander/src/scripts.rs), and with --warned the
//! warnings Elixir emitted before it stopped must be the expander's, as a
//! program's must (warned.rs).

use std::collections::BTreeSet;
use std::path::Path;

use exnative_expander::{Expansion, Rejection, Stop, expand_file, scripts};
use exnative_syntax::etf;
use exnative_syntax::parse::{Options, ParseError, string_to_quoted};
use exnative_syntax::term::{Integer, Term};

use crate::warned;

/// The rejections' tally.
#[derive(Default)]
pub struct Tally {
    pub cases: usize,
    pub rejecting: Vec<String>,
    /// The cases rejected as Elixir rejects them whose every message is
    /// Elixir's, word for word.
    pub worded: Vec<String>,
    /// For each case rejected as Elixir does but not worded, Elixir's
    /// first message the expander has none for.
    pub unworded: Vec<(String, String)>,
    pub unsupported: Vec<(String, String)>,
    pub failures: Vec<String>,
}

/// What Elixir reported: each error's line and column, and the exception.
#[derive(Debug, PartialEq)]
struct Recorded {
    positions: Vec<(i64, Option<i64>)>,
    messages: Vec<String>,
    raised: Option<String>,
}

/// Compares every case the recordings' `rejects.txt` lists, and with
/// `warnings`, the warnings of each it rejects as Elixir does.
pub fn compare(
    recordings: &Path,
    tests: &Path,
    tally: &mut Tally,
    mut warnings: Option<&mut warned::Tally>,
) {
    let list = match std::fs::read_to_string(recordings.join("rejects.txt")) {
        Ok(list) => list,
        Err(error) => {
            tally
                .failures
                .push(format!("cannot read the rejected programs' list: {error}"));
            return;
        }
    };
    for case in list.lines().filter(|line| !line.is_empty()) {
        tally.cases += 1;
        compare_case(recordings, tests, case, tally, warnings.as_deref_mut());
    }
    tally.rejecting.sort();
    tally.worded.sort();
}

fn compare_case(
    recordings: &Path,
    tests: &Path,
    case: &str,
    tally: &mut Tally,
    warnings: Option<&mut warned::Tally>,
) {
    let path = recordings
        .join("rejects")
        .join(format!("{}.etf", case.replace('/', "_")));
    let recorded = match read(&path) {
        Ok(recorded) => recorded,
        Err(message) => return tally.failures.push(format!("{case}: {message}")),
    };
    let source = match std::fs::read_to_string(tests.join(case)) {
        Ok(source) => source,
        Err(error) => {
            return tally
                .failures
                .push(format!("{case}: cannot read its source: {error}"));
        }
    };
    let options = Options {
        columns: true,
        token_metadata: true,
    };
    let quoted = match string_to_quoted(&source, case, options) {
        Ok(quoted) => quoted,
        Err(ParseError::Unsupported(reason)) => {
            return tally
                .unsupported
                .push((case.to_owned(), format!("the parser: {reason}")));
        }
        Err(ParseError::Syntax(error)) => {
            return tally.failures.push(format!(
                "{case}: the parser rejects it, where Elixir's expansion does: {error:?}"
            ));
        }
    };
    // The oracle compiles a case as the frontend compiles any program, so
    // a script's statements run in a module of their own.
    let compilation = match scripts::split_script_entry(&quoted, case) {
        Ok((compilation, _entry)) => compilation,
        Err(Stop::Unsupported(reason)) => return tally.unsupported.push((case.to_owned(), reason)),
        Err(stop) => {
            return tally
                .failures
                .push(format!("{case}: the script's wrapping stopped: {stop:?}"));
        }
    };
    let rejection = match expand_file(&compilation, case) {
        Ok(Expansion::Rejected(rejection)) => rejection,
        Ok(Expansion::Modules { .. }) => {
            return tally.failures.push(format!(
                "{case}: the expander accepts a program Elixir rejects with {:?}",
                recorded.messages
            ));
        }
        Err(Stop::Unsupported(reason)) => return tally.unsupported.push((case.to_owned(), reason)),
        Err(stop) => {
            return tally.failures.push(format!(
                "{case}: the expansion stopped outside a module: {stop:?}"
            ));
        }
    };
    match judge(case, &rejection, &recorded) {
        Ok(()) => {
            tally.rejecting.push(case.to_owned());
            if let Some(warnings) = warnings {
                warned::compare(recordings, "rejects", case, &rejection.warnings, warnings);
            }
            let differing = rejection
                .errors
                .iter()
                .zip(&recorded.messages)
                .find(|(ours, elixir)| ours.message.as_ref() != Some(*elixir));
            // A message the expander words otherwise than Elixir is wrong;
            // one it leaves unworded is a gap.
            match differing {
                None => tally.worded.push(case.to_owned()),
                Some((ours, elixir)) => match &ours.message {
                    Some(message) => tally.failures.push(format!(
                        "{case}: the expander words {message:?} where Elixir words {elixir:?}"
                    )),
                    None => tally.unworded.push((case.to_owned(), elixir.clone())),
                },
            }
        }
        Err(message) => tally.failures.push(format!("{case}: {message}")),
    }
}

/// Whether the expander's rejection is Elixir's, and the reason the case's
/// directory names its first.
fn judge(case: &str, ours: &Rejection, recorded: &Recorded) -> Result<(), String> {
    let positions: Vec<(i64, Option<i64>)> = ours
        .errors
        .iter()
        .map(|error| (error.line, error.column))
        .collect();
    let reasons: Vec<&str> = ours
        .errors
        .iter()
        .map(|error| error.reason.as_str())
        .collect();
    if positions != recorded.positions {
        return Err(format!(
            "rejected with errors at {positions:?} ({reasons:?}), where Elixir reports {:?} ({:?})",
            recorded.positions, recorded.messages
        ));
    }
    if ours.raised.as_ref().map(|exception| &exception.module) != recorded.raised.as_ref() {
        return Err(format!(
            "stops with {:?}, where Elixir raises {:?}",
            ours.raised, recorded.raised
        ));
    }
    // Milestone fixtures retain their original paths. Their first
    // reason is just as much part of the contract as a reject directory.
    let expected = match case {
        "m0/invalid.ex" => "undefined_function",
        "m1/fixtures/duplicate-default.ex" => "duplicate_defaults",
        _ => case.rsplit('/').nth(1).unwrap_or_default(),
    };
    let named = match ours.errors.first() {
        _ if expected == "multiple" => return Ok(()),
        Some(first) => first.name(),
        None => "raises",
    };
    if named == expected {
        Ok(())
    } else {
        Err(format!("its first error is {named}, expected {expected}"))
    }
}

/// A recording: `{:rejected, [{line, column | nil, message}], raised | nil}`.
fn read(path: &Path) -> Result<Recorded, String> {
    let bytes =
        std::fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let term = etf::decode(&bytes)
        .map_err(|error| format!("cannot decode {}: {error:?}", path.display()))?;
    let malformed = || format!("{} is not {{:rejected, errors, raised}}", path.display());
    let Term::Tuple(items) = term else {
        return Err(malformed());
    };
    let [
        Term::Atom(tag),
        Term::List {
            items: errors,
            tail: None,
        },
        raised,
    ] = items.as_slice()
    else {
        return Err(malformed());
    };
    if tag != "rejected" {
        return Err(malformed());
    }
    let mut recorded = Recorded {
        positions: Vec::new(),
        messages: Vec::new(),
        raised: match raised {
            Term::Atom(name) if name == "nil" => None,
            Term::Atom(name) => Some(name.clone()),
            _ => return Err(malformed()),
        },
    };
    for error in errors {
        let Term::Tuple(fields) = error else {
            return Err(malformed());
        };
        let [
            Term::Integer(Integer::Small(line)),
            column,
            Term::Binary(message),
        ] = fields.as_slice()
        else {
            return Err(malformed());
        };
        let column = match column {
            Term::Integer(Integer::Small(column)) => Some(*column),
            _ => None,
        };
        recorded.positions.push((*line, column));
        recorded
            .messages
            .push(String::from_utf8_lossy(message).into_owned());
    }
    Ok(recorded)
}

/// The reasons the expander's source gives `file_error`, `function_error`
/// and `module_error`: the first word of the text each call's first string
/// literal begins with, in every file under the source directory and its
/// subdirectories. Every call outside the crate's lib.rs, which defines
/// them, must spell its reason so, or the reason would escape the
/// coverage; the second list names each that does not.
pub fn source_reasons(source: &Path) -> Result<(BTreeSet<String>, Vec<String>), String> {
    let (mut reasons, mut unspelled) = (BTreeSet::new(), Vec::new());
    let mut directories = vec![source.to_path_buf()];
    while let Some(directory) = directories.pop() {
        let entries = std::fs::read_dir(&directory)
            .map_err(|error| format!("cannot read {}: {error}", directory.display()))?;
        for entry in entries {
            let path = entry.map_err(|error| error.to_string())?.path();
            if path.is_dir() {
                directories.push(path);
                continue;
            }
            if path.extension().is_none_or(|extension| extension != "rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path)
                .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
            let mut missing = Vec::new();
            collect_reasons(&text, &mut reasons, &mut missing);
            if path != source.join("lib.rs") {
                let name = path
                    .strip_prefix(source)
                    .unwrap_or(&path)
                    .display()
                    .to_string();
                unspelled.extend(missing.into_iter().map(|call| format!("{name}: {call}")));
            }
        }
    }
    Ok((reasons, unspelled))
}

fn collect_reasons(text: &str, reasons: &mut BTreeSet<String>, missing: &mut Vec<String>) {
    for call in ["file_error(", "function_error(", "module_error("] {
        for (at, _) in text.match_indices(call) {
            let before = text[..at].chars().next_back();
            if before.is_some_and(|c| c.is_alphanumeric() || c == '_')
                || text[..at].ends_with("fn ")
            {
                continue;
            }
            let reason: String = first_literal(&text[at + call.len()..])
                .unwrap_or_default()
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if reason.is_empty() {
                let line = text[..at].lines().count() + 1;
                missing.push(format!("line {line}, {call}...) without a literal reason"));
            } else {
                reasons.insert(reason);
            }
        }
    }
}

/// The text of the first string literal among a call's arguments, `rest`
/// beginning just after its `(`, before the `)` that closes it.
fn first_literal(rest: &str) -> Option<String> {
    let mut depth = 1;
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return None;
                }
            }
            '"' => {
                let mut literal = String::new();
                while let Some(c) = chars.next() {
                    match c {
                        '\\' => literal.extend(chars.next()),
                        '"' => return Some(literal),
                        c => literal.push(c),
                    }
                }
                return None;
            }
            _ => {}
        }
    }
    None
}

/// The coverage of the expander's reasons by the cases' directories: each
/// reason has a directory or an --uncovered line (`REASON why`), and the
/// list names no reason the source lacks or a directory holds.
pub fn check_coverage(source: &Path, tests: &Path, uncovered: &Path, failures: &mut Vec<String>) {
    let reasons = match source_reasons(source) {
        Ok((reasons, unspelled)) => {
            failures.extend(unspelled);
            reasons
        }
        Err(message) => return failures.push(message),
    };
    let directories: BTreeSet<String> = match std::fs::read_dir(tests.join("expander/rejects")) {
        Ok(entries) => entries
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .collect(),
        Err(error) => return failures.push(format!("cannot read tests/expander/rejects: {error}")),
    };
    let listed: BTreeSet<String> = match std::fs::read_to_string(uncovered) {
        Ok(text) => text
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(|line| line.split(' ').next().unwrap_or_default().to_owned())
            .collect(),
        Err(error) => {
            return failures.push(format!("cannot read {}: {error}", uncovered.display()));
        }
    };
    for reason in &reasons {
        if !directories.contains(reason) && !listed.contains(reason) {
            failures.push(format!("the expander can reject for {reason}, which no case in tests/expander/rejects reaches"));
        }
    }
    for reason in &listed {
        if !reasons.contains(reason) {
            failures.push(format!(
                "{} lists {reason}, which the expander's source never gives",
                uncovered.display()
            ));
        } else if directories.contains(reason) {
            failures.push(format!(
                "{} lists {reason}, which a case reaches",
                uncovered.display()
            ));
        }
    }
    for directory in &directories {
        if !reasons.contains(directory) && directory != "raises" && directory != "multiple" {
            failures.push(format!(
                "tests/expander/rejects/{directory} names no reason the expander gives"
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reasons_come_from_each_error_call() {
        let (mut reasons, mut missing) = (BTreeSet::new(), Vec::new());
        collect_reasons(
            "file_error(meta, \"a_b\")\nfunction_error(meta, &e, format!(\"c {x}\"))?;\nmodule_error(\n    meta,\n    e,\n    \"d\",\n)\nfile_error(&nowhere(), \"e\")\nfile_error(meta, reason)\nlet x = \"f\";\npub(crate) fn file_error<T>(meta: &Term, reason) {}",
            &mut reasons,
            &mut missing,
        );
        assert_eq!(
            reasons.into_iter().collect::<Vec<_>>(),
            ["a_b", "c", "d", "e"]
        );
        assert_eq!(
            missing,
            ["line 9, file_error(...) without a literal reason"]
        );
    }
}
