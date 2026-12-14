//! The expander against the oracle (docs/plan_context/native-expander.md):
//!
//!   expander-compare --recordings DIR --tests DIR [--matching FILE]
//!                    [--write-matching FILE] [--kernel-info FILE]
//!                    [--rewrite-source FILE] [--erl-internal FILE]
//!                    [--list-unsupported] [--rejecting FILE]
//!                    [--write-rejecting FILE] [--expander-source DIR]
//!                    [--uncovered FILE] [--worded FILE]
//!                    [--write-worded FILE] [--list-unworded]
//!                    [--warned FILE] [--write-warned FILE]
//!                    [--elixir-source DIR] [--unbuilt FILE]
//!
//! For every program the recordings in DIR hold (DIR/programs.txt, and
//! DIR/programs/NAME.etf for each, NAME its path with `/` as `_`), parses
//! its source under --tests with ExNative's parser in the frontend's
//! options, expands it with ExNative's expander, and compares each module's
//! payload with the recorded one, maps in term order and definitions in
//! the oracle's canonical clause order. A module the expander does not
//! handle yet is unsupported, never compared. A script, whose top level
//! holds code beyond modules and directives, expands as the frontend
//! compiles it, its code wrapped in a module of its own
//! (crates/exnative-expander/src/scripts.rs); a `.exn` file, whose entry
//! annotations the frontend edits, is unsupported.
//!
//! It fails when a recording cannot be read, when a module the expander
//! expands differs from its recording, or is missing or extra, when the
//! modules that match are not exactly those --matching lists (one
//! `PROGRAM MODULE` line each, sorted; a module a program defines again
//! matches when its definitions are the recorded ones, in any order), and
//! when --kernel-info, a file of
//! `TABLE NAME/ARITY` lines that pinned Elixir's `__info__/1` gives, is not
//! the expander's own tables (crates/exnative-expander/src/kernel.rs), and
//! when the rules of pinned Elixir's `elixir_rewrite.erl` given with
//! --rewrite-source, or the guard functions and operators of pinned OTP's
//! `erl_internal.erl` given with --erl-internal, are not the expander's
//! (crates/exnative-expander/src/rewrite/tables.rs).
//!
//! With --rejecting, it also compares the programs Elixir rejects, which
//! the recordings' `rejects.txt` lists (rejects.rs), and fails when the
//! expander accepts one, rejects one otherwise than Elixir, or the cases
//! it rejects as Elixir does are not exactly those --rejecting lists; with
//! --expander-source and --uncovered, when a reason the expander's source
//! can reject for has neither a case nor an --uncovered line. With
//! --worded, the cases it rejects whose every message is Elixir's, word
//! for word, must be exactly those --worded lists. A message the expander
//! words otherwise than Elixir fails; one it has none for leaves its case
//! unworded, and --list-unworded shows the first such message of each.
//!
//! With --warned, it also compares the warnings of each program whose
//! modules all match, and of each it rejects as Elixir does, with those
//! Elixir's expansion emitted, recorded in DIR/programs/NAME.etf.warnings
//! and DIR/rejects/NAME.etf.warnings (warned.rs), and fails when they differ
//! where the expander emits their reason, when the programs it warns for
//! as Elixir does are not exactly those --warned lists, or when a reason
//! it warns for has no such program.
//!
//! With --elixir-source, pinned Elixir's source, and --unbuilt, alongside
//! --rejecting and --expander-source, every error and warning Elixir's
//! expansion words must be one the expander gives or have an --unbuilt
//! line saying why not (inventory.rs).

mod compare;
mod inventory;
mod rejects;
mod tables;
mod warned;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use exnative_expander::{Expansion, Stop, expand_file, kernel, scripts};
use exnative_syntax::diff::elixir_like;
use exnative_syntax::etf;
use exnative_syntax::parse::{Options, ParseError, string_to_quoted};
use exnative_syntax::term::Term;

use compare::{canonical, difference, normalize};

struct Args {
    recordings: PathBuf,
    tests: PathBuf,
    matching: Option<PathBuf>,
    write_matching: Option<PathBuf>,
    kernel_info: Option<PathBuf>,
    rewrite_source: Option<PathBuf>,
    erl_internal: Option<PathBuf>,
    list_unsupported: bool,
    rejecting: Option<PathBuf>,
    write_rejecting: Option<PathBuf>,
    worded: Option<PathBuf>,
    write_worded: Option<PathBuf>,
    list_unworded: bool,
    expander_source: Option<PathBuf>,
    uncovered: Option<PathBuf>,
    warned: Option<PathBuf>,
    write_warned: Option<PathBuf>,
    elixir_source: Option<PathBuf>,
    unbuilt: Option<PathBuf>,
}

fn parse_args() -> Result<Args, String> {
    let mut args = std::env::args().skip(1);
    let (mut recordings, mut tests) = (None, None);
    let (mut matching, mut write_matching, mut kernel_info) = (None, None, None);
    let (mut rewrite_source, mut erl_internal) = (None, None);
    let mut list_unsupported = false;
    let (mut rejecting, mut write_rejecting) = (None, None);
    let (mut worded, mut write_worded, mut list_unworded) = (None, None, false);
    let (mut expander_source, mut uncovered) = (None, None);
    let (mut warned, mut write_warned) = (None, None);
    let (mut elixir_source, mut unbuilt) = (None, None);
    while let Some(arg) = args.next() {
        let mut value = || {
            args.next()
                .map(PathBuf::from)
                .ok_or(format!("{arg} needs a value"))
        };
        match arg.as_str() {
            "--recordings" => recordings = Some(value()?),
            "--tests" => tests = Some(value()?),
            "--matching" => matching = Some(value()?),
            "--write-matching" => write_matching = Some(value()?),
            "--kernel-info" => kernel_info = Some(value()?),
            "--rewrite-source" => rewrite_source = Some(value()?),
            "--erl-internal" => erl_internal = Some(value()?),
            "--list-unsupported" => list_unsupported = true,
            "--rejecting" => rejecting = Some(value()?),
            "--write-rejecting" => write_rejecting = Some(value()?),
            "--worded" => worded = Some(value()?),
            "--write-worded" => write_worded = Some(value()?),
            "--list-unworded" => list_unworded = true,
            "--expander-source" => expander_source = Some(value()?),
            "--uncovered" => uncovered = Some(value()?),
            "--warned" => warned = Some(value()?),
            "--write-warned" => write_warned = Some(value()?),
            "--elixir-source" => elixir_source = Some(value()?),
            "--unbuilt" => unbuilt = Some(value()?),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(Args {
        recordings: recordings.ok_or("--recordings is required")?,
        tests: tests.ok_or("--tests is required")?,
        matching,
        write_matching,
        kernel_info,
        rewrite_source,
        erl_internal,
        list_unsupported,
        rejecting,
        write_rejecting,
        worded,
        write_worded,
        list_unworded,
        expander_source,
        uncovered,
        warned,
        write_warned,
        elixir_source,
        unbuilt,
    })
}

/// The comparison's tally.
#[derive(Default)]
struct Tally {
    matching: Vec<String>,
    unsupported: BTreeMap<String, Vec<String>>,
    failures: usize,
    modules: usize,
    warnings: warned::Tally,
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(args) => args,
        Err(message) => {
            eprintln!("expander-compare: {message}");
            return ExitCode::from(2);
        }
    };
    let mut tally = Tally::default();
    if let Some(path) = &args.kernel_info {
        check_kernel_info(path, &mut tally);
    }
    type Differences = fn(&str) -> Vec<String>;
    let sources: [(&Option<PathBuf>, Differences); 2] = [
        (&args.rewrite_source, tables::rewrite_differences),
        (&args.erl_internal, tables::guard_differences),
    ];
    for (path, differences) in sources {
        let Some(path) = path else { continue };
        match std::fs::read_to_string(path) {
            Ok(source) => {
                for line in differences(&source) {
                    println!("FAILED {}: {line}", path.display());
                    tally.failures += 1;
                }
            }
            Err(error) => {
                println!("FAILED cannot read {}: {error}", path.display());
                tally.failures += 1;
            }
        }
    }
    let list = match std::fs::read_to_string(args.recordings.join("programs.txt")) {
        Ok(list) => list,
        Err(error) => {
            eprintln!("expander-compare: cannot read the program list: {error}");
            return ExitCode::FAILURE;
        }
    };
    let programs: Vec<&str> = list.lines().filter(|line| !line.is_empty()).collect();
    for program in &programs {
        compare_program(&args, program, &mut tally);
    }
    tally.matching.sort();
    tally.failures += check_list(
        &tally.matching,
        args.matching.as_deref(),
        args.write_matching.as_deref(),
        "matches",
    );
    if args.rejecting.is_some() || args.write_rejecting.is_some() {
        compare_rejections(&args, &mut tally);
    }
    if args.warned.is_some() || args.write_warned.is_some() {
        compare_warnings(&args, &mut tally);
    }
    let unsupported: usize = tally.unsupported.values().map(Vec::len).sum();
    println!(
        "expander comparison: {} modules in {} programs: {} match, {unsupported} unsupported, {} failures",
        tally.modules,
        programs.len(),
        tally.matching.len(),
        tally.failures
    );
    let mut reasons: Vec<(&String, &Vec<String>)> = tally.unsupported.iter().collect();
    reasons.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| a.0.cmp(b.0)));
    for (reason, modules) in reasons {
        println!("  unsupported, {} modules: {reason}", modules.len());
        if args.list_unsupported {
            for module in modules {
                println!("    {module}");
            }
        }
    }
    if tally.failures == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn check_kernel_info(path: &Path, tally: &mut Tally) {
    let expected = match std::fs::read_to_string(path) {
        Ok(text) => text.lines().map(str::to_owned).collect::<Vec<_>>(),
        Err(error) => {
            println!(
                "FAILED kernel info: cannot read {}: {error}",
                path.display()
            );
            tally.failures += 1;
            return;
        }
    };
    let actual = kernel::info_lines();
    if expected != actual {
        for line in expected.iter().filter(|line| !actual.contains(line)) {
            println!("FAILED kernel info: pinned Elixir has {line}, the expander's tables do not");
        }
        for line in actual.iter().filter(|line| !expected.contains(line)) {
            println!(
                "FAILED kernel info: the expander's tables have {line}, pinned Elixir does not"
            );
        }
        if expected.len() == actual.len() {
            println!("FAILED kernel info: the expander's tables are not in pinned Elixir's order");
        }
        tally.failures += 1;
    }
}

fn compare_program(args: &Args, program: &str, tally: &mut Tally) {
    let recording_path = args
        .recordings
        .join("programs")
        .join(format!("{}.etf", program.replace('/', "_")));
    let recorded = match read_recording(&recording_path) {
        Ok(recorded) => recorded,
        Err(message) => {
            println!("FAILED {program}: {message}");
            tally.failures += 1;
            return;
        }
    };
    // A module the program defines again is recorded once for each
    // definition, ordered by their payloads: it counts once, and matches
    // when the expander's definitions of it are the recorded ones.
    let mut theirs: BTreeMap<&str, Vec<&Term>> = BTreeMap::new();
    for (module, payload) in &recorded {
        theirs.entry(module.as_str()).or_default().push(payload);
    }
    tally.modules += theirs.len();
    let unsupported_all = |reason: String, tally: &mut Tally| {
        for module in theirs.keys() {
            tally
                .unsupported
                .entry(reason.clone())
                .or_default()
                .push(format!("{program} {module}"));
        }
    };
    let source = match std::fs::read_to_string(args.tests.join(program)) {
        Ok(source) => source,
        Err(error) => {
            println!("FAILED {program}: cannot read its source: {error}");
            tally.failures += 1;
            return;
        }
    };
    let options = Options {
        columns: true,
        token_metadata: true,
    };
    let quoted = match string_to_quoted(&source, program, options) {
        Ok(quoted) => quoted,
        Err(ParseError::Unsupported(reason)) => {
            return unsupported_all(format!("the parser: {reason}"), tally);
        }
        Err(ParseError::Syntax(error)) => {
            println!("FAILED {program}: the parser rejects a program Elixir compiled: {error:?}");
            tally.failures += 1;
            return;
        }
    };
    if program.ends_with(".exn") {
        return unsupported_all(
            "a .exn program, whose entry annotations the frontend edits".into(),
            tally,
        );
    }
    let compilation = match scripts::split_script_entry(&quoted, program) {
        Ok((compilation, _entry)) => compilation,
        Err(Stop::Unsupported(reason)) => return unsupported_all(reason, tally),
        Err(stop) => {
            println!("FAILED {program}: the script's wrapping stopped: {stop:?}");
            tally.failures += 1;
            return;
        }
    };
    let (expanded, warnings) = match expand_file(&compilation, program) {
        Ok(Expansion::Modules { modules, warnings }) => (modules, warnings),
        Ok(Expansion::Rejected(rejection)) => {
            println!(
                "FAILED {program}: the expander rejects a program Elixir compiled: {rejection:?}"
            );
            tally.failures += 1;
            return;
        }
        Err(Stop::Unsupported(reason)) => return unsupported_all(reason, tally),
        Err(stop) => {
            println!("FAILED {program}: the expansion stopped outside a module: {stop:?}");
            tally.failures += 1;
            return;
        }
    };
    let matched_before = tally.matching.len();
    let mut ours: BTreeMap<String, Vec<Result<Term, Stop>>> = BTreeMap::new();
    for module in expanded {
        ours.entry(module.name).or_default().push(module.payload);
    }
    for (module, payloads) in &theirs {
        let label = format!("{program} {module}");
        let Some(definitions) = ours.remove(*module) else {
            println!("FAILED {label}: recorded, but the expander defines no such module");
            tally.failures += 1;
            continue;
        };
        if definitions.len() != payloads.len() {
            println!(
                "FAILED {label}: Elixir defines it {} times, the expander {}",
                payloads.len(),
                definitions.len()
            );
            tally.failures += 1;
            continue;
        }
        let mut expanded = Vec::with_capacity(definitions.len());
        let mut stopped = None;
        for definition in definitions {
            match definition {
                Ok(payload) => expanded.push(normalize(canonical(payload))),
                Err(stop) => stopped = stopped.or(Some(stop)),
            }
        }
        match stopped {
            Some(Stop::Unsupported(reason)) => {
                tally.unsupported.entry(reason).or_default().push(label);
                continue;
            }
            Some(stop) => {
                println!("FAILED {label}: the expander stopped: {stop:?}");
                tally.failures += 1;
                continue;
            }
            None => {}
        }
        // Each recorded definition pairs with an equal one of the
        // expander's; the first that has none is shown against the first
        // left.
        let mut differs = None;
        for payload in payloads {
            match expanded
                .iter()
                .position(|ours| difference(payload, ours).is_none())
            {
                Some(at) => {
                    expanded.remove(at);
                }
                None => {
                    differs = difference(payload, &expanded[0]);
                    break;
                }
            }
        }
        match differs {
            None => tally.matching.push(label),
            Some((path, expected, actual)) => {
                println!(
                    "FAILED {label}: differs at {path}: Elixir {}, ours {}",
                    elixir_like(&expected),
                    elixir_like(&actual)
                );
                tally.failures += 1;
            }
        }
    }
    for module in ours.keys() {
        println!("FAILED {program} {module}: the expander defines a module Elixir did not record");
        tally.failures += 1;
    }
    let matched = tally.matching.len() - matched_before;
    if ours.is_empty() && matched == theirs.len() && args.warned.is_some() {
        warned::compare(
            &args.recordings,
            "programs",
            program,
            &warnings,
            &mut tally.warnings,
        );
    }
}

/// The warnings of the programs the expander expands whole, their exact
/// list and the reasons' coverage.
fn compare_warnings(args: &Args, tally: &mut Tally) {
    let warnings = &mut tally.warnings;
    warned::check_coverage(warnings);
    for failure in &warnings.failures {
        println!("FAILED {failure}");
    }
    tally.failures += warnings.failures.len();
    warnings.warned.sort();
    tally.failures += check_list(
        &warnings.warned,
        args.warned.as_deref(),
        args.write_warned.as_deref(),
        "is warned for as Elixir warns",
    );
    let unsupported: usize = warnings.unsupported.values().map(Vec::len).sum();
    println!(
        "expander warnings: {} programs expanded whole or rejected as Elixir rejects them: {} warned for as Elixir warns, {unsupported} with warnings the expander does not emit yet, {} failures",
        warnings.compared,
        warnings.warned.len(),
        warnings.failures.len()
    );
    for (why, programs) in &warnings.unsupported {
        println!("  unsupported, {} programs: {why}", programs.len());
    }
}

/// A recording: `[{module, payload}]`, each payload in normal form.
fn read_recording(path: &Path) -> Result<Vec<(String, Term)>, String> {
    let bytes =
        std::fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let term = etf::decode(&bytes)
        .map_err(|error| format!("cannot decode {}: {error:?}", path.display()))?;
    let Term::List { items, tail: None } = term else {
        return Err(format!("{} does not hold a list", path.display()));
    };
    items
        .into_iter()
        .map(|item| match item {
            Term::Tuple(mut pair) if pair.len() == 2 => {
                let payload = pair.pop().map(normalize);
                match (pair.pop(), payload) {
                    (Some(Term::Atom(module)), Some(payload)) => Ok((module, payload)),
                    _ => Err(format!(
                        "{} holds an entry that is not {{module, payload}}",
                        path.display()
                    )),
                }
            }
            _ => Err(format!(
                "{} holds an entry that is not {{module, payload}}",
                path.display()
            )),
        })
        .collect()
}

/// The modules that match must be exactly those --matching lists; with
/// --write-matching, writes them.
/// The rejected programs, their exact list and the reasons' coverage.
fn compare_rejections(args: &Args, tally: &mut Tally) {
    let mut rejections = rejects::Tally::default();
    let warnings = args.warned.is_some().then_some(&mut tally.warnings);
    rejects::compare(&args.recordings, &args.tests, &mut rejections, warnings);
    if let (Some(source), Some(uncovered)) = (&args.expander_source, &args.uncovered) {
        rejects::check_coverage(source, &args.tests, uncovered, &mut rejections.failures);
    }
    if let (Some(elixir), Some(source), Some(unbuilt)) =
        (&args.elixir_source, &args.expander_source, &args.unbuilt)
    {
        let counts = inventory::check(elixir, source, unbuilt, &mut rejections.failures);
        println!(
            "Elixir's expansion words {} diagnostics: the expander gives {}, and {} says why not for {}",
            counts.diagnostics,
            counts.built,
            unbuilt.display(),
            counts.unbuilt
        );
    }
    for failure in &rejections.failures {
        println!("FAILED {failure}");
    }
    tally.failures += rejections.failures.len();
    tally.failures += check_list(
        &rejections.rejecting,
        args.rejecting.as_deref(),
        args.write_rejecting.as_deref(),
        "is rejected as Elixir rejects it",
    );
    tally.failures += check_list(
        &rejections.worded,
        args.worded.as_deref(),
        args.write_worded.as_deref(),
        "is rejected with Elixir's wording",
    );
    println!(
        "expander rejections: {} programs Elixir rejects: {} rejected as Elixir does, {} of them worded as Elixir words them, {} unsupported, {} failures",
        rejections.cases,
        rejections.rejecting.len(),
        rejections.worded.len(),
        rejections.unsupported.len(),
        rejections.failures.len()
    );
    if args.list_unworded {
        for (case, elixir) in &rejections.unworded {
            println!("  unworded: {case}: Elixir words {elixir:?}");
        }
    }
    for (case, reason) in &rejections.unsupported {
        println!("  unsupported: {case}: {reason}");
    }
}

/// Requires `found`, sorted, to be exactly the lines of `list`, and writes
/// it to `write`; the number of failures.
fn check_list(found: &[String], list: Option<&Path>, write: Option<&Path>, what: &str) -> usize {
    let mut failures = 0;
    let lines = found
        .iter()
        .map(|line| format!("{line}\n"))
        .collect::<String>();
    if let Some(path) = write
        && let Err(error) = std::fs::write(path, &lines)
    {
        println!("FAILED cannot write {}: {error}", path.display());
        failures += 1;
    }
    let Some(path) = list else { return failures };
    let listed = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => {
            println!("FAILED cannot read {}: {error}", path.display());
            return failures + 1;
        }
    };
    let listed: Vec<&str> = listed.lines().collect();
    for line in &listed {
        if !found.iter().any(|item| item == line) {
            println!("REGRESSED {line}: listed as one that {what}, no longer does");
            failures += 1;
        }
    }
    for line in found {
        if !listed.contains(&line.as_str()) {
            println!(
                "UNLISTED {line}: {what}, but {} does not list it",
                path.display()
            );
            failures += 1;
        }
    }
    if listed.windows(2).any(|pair| pair[0] >= pair[1]) {
        println!("FAILED {} is not sorted without repeats", path.display());
        failures += 1;
    }
    failures
}
