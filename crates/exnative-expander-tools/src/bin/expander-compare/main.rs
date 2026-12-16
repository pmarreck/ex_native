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
//!                    [--stdlib-source DIR] [--elixir-ebin DIR] [--project MIX_DIR]...
//!                    [--require-source PATH=FILE]...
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
//!
//! With --stdlib-source, ExNative's own standard library (frontend/stdlib),
//! each of its modules expands from its file as recordings/stdlib.etf
//! holds it, and every file has a recording (stdlib.rs).

mod compare;
mod difference;
mod inventory;
mod modules;
mod projects;
mod rejects;
mod stdlib;
mod tables;
mod warned;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use exnative_expander::kernel;
use exnative_expander_tools::lists;
use exnative_syntax::etf;
use exnative_syntax::term::Term;

use compare::normalize;
use modules::{Kind, compare_source};

struct Args {
    library: exnative_expander::library::Library,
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
    stdlib_source: Option<PathBuf>,
    elixir_ebin: Option<String>,
    projects: Vec<PathBuf>,
    /// The files a source may require (`Code.require_file/2`), each by the
    /// path it resolves, given as `--require-source PATH=FILE`.
    require_sources: Vec<(String, PathBuf)>,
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
    let mut elixir_ebin = None;
    let (mut elixir_source, mut unbuilt, mut stdlib_source) = (None, None, None);
    let mut projects = Vec::new();
    let mut require_sources = Vec::new();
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
            "--elixir-ebin" => {
                let path = value()?;
                elixir_ebin = Some(path.to_str().ok_or("--elixir-ebin needs UTF-8")?.to_owned());
            }
            "--stdlib-source" => stdlib_source = Some(value()?),
            "--project" => projects.push(value()?),
            "--require-source" => {
                let given = value()?;
                let given = given.to_str().ok_or("--require-source needs UTF-8")?;
                let (path, file) = given
                    .split_once('=')
                    .ok_or("--require-source needs PATH=FILE")?;
                require_sources.push((path.to_owned(), PathBuf::from(file)));
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(Args {
        library: exnative_expander::library::Library::default(),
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
        stdlib_source,
        elixir_ebin,
        projects,
        require_sources,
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
    let mut args = match parse_args() {
        Ok(args) => args,
        Err(message) => {
            eprintln!("expander-compare: {message}");
            return ExitCode::from(2);
        }
    };
    if let Some(source) = &args.stdlib_source {
        args.library = match stdlib::compile(&args, source) {
            Ok(library) => library,
            Err(message) => {
                eprintln!("FAILED loading the standard library: {message}");
                return ExitCode::FAILURE;
            }
        };
    }
    if let Some(path) = &args.elixir_ebin {
        args.library.set_elixir_ebin(path);
    }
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
    if let Some(source) = &args.stdlib_source {
        stdlib::compare(&args, source, &mut tally);
    }
    projects::compare(&args, &mut tally);
    tally.matching.sort();
    tally.failures += lists::check(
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
        "expander comparison: {} modules across {} standalone programs, the library and {} project inputs: {} match, {unsupported} unsupported, {} failures",
        tally.modules,
        programs.len(),
        args.projects.len(),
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
    let source = match std::fs::read_to_string(args.tests.join(program)) {
        Ok(source) => source,
        Err(error) => {
            println!("FAILED {program}: cannot read its source: {error}");
            tally.failures += 1;
            return;
        }
    };
    compare_source(args, program, &source, &recorded, Kind::Program, tally);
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
    tally.failures += lists::check(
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
    tally.failures += lists::check(
        &rejections.rejecting,
        args.rejecting.as_deref(),
        args.write_rejecting.as_deref(),
        "is rejected as Elixir rejects it",
    );
    tally.failures += lists::check(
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
