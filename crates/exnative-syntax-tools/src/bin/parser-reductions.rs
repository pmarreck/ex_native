//! Counts, for each rule of the grammar ExNative's parser runs on, how many
//! of the inputs Elixir accepts reduce by it, and how many of those it
//! rejects reduce by it on the way to the error, so that a production no
//! input reaches is found rather than assumed covered
//! (docs/plan_context/native-frontend.md).
//!
//!   parser-reductions [--unreached FILE] [--rejected-only FILE]
//!                     (--frames FILE NAME=DIR|NAME=FILE.bundle...)...
//!
//! Each `--frames` is a parser oracle's recording (tests/parser/oracle.exs)
//! of the corpora named after it, up to the next `--frames`, read as
//! parser-compare reads one: a frame `NAME/PATH` is the input at PATH in
//! corpus NAME, which Elixir accepted (status 0) or rejected with the
//! error the frame holds. Giving each recording its own corpora lets runs
//! recorded under one name, such as the derived runs' `enum`, be counted
//! together. It prints one line per rule, tab-separated: the rule's index,
//! its production as crates/exnative-syntax/src/lalr/tables.rs names and
//! spells it, how many accepted inputs reduce by it, how many reductions
//! they make by it in all, how many rejected inputs reduce by it, and how
//! many of those the parser rejects with Elixir's whole error (worded, as
//! parser-compare counts it).
//!
//! `--rejected-only FILE` lists the productions only inputs Elixir rejects
//! reach, those whose action reports an error, one per line with its
//! reason after a tab (`#` starts a comment): each must be reached by a
//! worded input and by no accepted one. `--unreached FILE` lists, in the
//! same form, the productions no input reaches at all. A production that
//! no accepted input reaches and neither list names fails the run, as does
//! a listed production that is reached otherwise than its list says, and
//! an input Elixir accepts that the parser does not parse, or one it
//! rejects that the parser parses, as they fail parser-compare.

use exnative_syntax::etf;
use exnative_syntax::parse::{Options, ParseError, grammar_rules, reductions};
use exnative_syntax_tools::corpus::Corpus;
use exnative_syntax_tools::frames;
use std::collections::BTreeMap;
use std::process::ExitCode;

/// An oracle's recording and the corpora its frames name.
struct Recording {
    frames: String,
    corpora: BTreeMap<String, String>,
}

struct Arguments {
    recordings: Vec<Recording>,
    unreached: Option<String>,
    rejected_only: Option<String>,
}

fn arguments() -> Result<Arguments, String> {
    let mut args = std::env::args().skip(1);
    let mut recordings = Vec::<Recording>::new();
    let (mut unreached, mut rejected_only) = (None, None);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--frames" => recordings.push(Recording {
                frames: value()?,
                corpora: BTreeMap::new(),
            }),
            "--unreached" => unreached = Some(value()?),
            "--rejected-only" => rejected_only = Some(value()?),
            corpus => {
                let (name, location) = corpus.split_once('=').ok_or_else(|| {
                    format!("expected NAME=DIR or NAME=FILE.bundle, got {corpus}")
                })?;
                let recording = recordings
                    .last_mut()
                    .ok_or_else(|| format!("corpus {corpus} before any --frames"))?;
                recording
                    .corpora
                    .insert(name.to_owned(), location.to_owned());
            }
        }
    }
    if recordings.is_empty()
        || recordings
            .iter()
            .any(|recording| recording.corpora.is_empty())
    {
        return Err(
            "usage: parser-reductions [--unreached FILE] [--rejected-only FILE] \
                    (--frames FILE NAME=DIR...)..."
                .into(),
        );
    }
    Ok(Arguments {
        recordings,
        unreached,
        rejected_only,
    })
}

/// The productions `path` lists, each with its reason; none without one.
fn read_listed(path: Option<&str>) -> Result<BTreeMap<String, String>, String> {
    let Some(path) = path else {
        return Ok(BTreeMap::new());
    };
    let text = std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
    let mut listed = BTreeMap::new();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim_end();
        if line.is_empty() {
            continue;
        }
        let (production, reason) = line
            .split_once('\t')
            .ok_or_else(|| format!("{path}: no reason after a tab: {line}"))?;
        if reason.trim().is_empty() {
            return Err(format!("{path}: no reason for {production}"));
        }
        listed.insert(production.to_owned(), reason.trim().to_owned());
    }
    Ok(listed)
}

/// Per rule, how many inputs of each kind reduce by it.
struct Tally {
    accepted: Vec<u64>,
    reductions: Vec<u64>,
    rejected: Vec<u64>,
    worded: Vec<u64>,
}

impl Tally {
    fn new(rules: usize) -> Tally {
        Tally {
            accepted: vec![0; rules],
            reductions: vec![0; rules],
            rejected: vec![0; rules],
            worded: vec![0; rules],
        }
    }
}

/// Counts every frame of the recordings into `tally`; returns how many
/// inputs Elixir accepts, how many it rejects, how many of those are
/// worded, and whether every input parses as Elixir parses it.
fn count(
    recordings: &[Recording],
    tally: &mut Tally,
) -> Result<(usize, usize, usize, bool), String> {
    let (mut accepted, mut rejected, mut worded, mut ok) = (0usize, 0usize, 0usize, true);
    for recording in recordings {
        let mut corpora = BTreeMap::new();
        for (name, location) in &recording.corpora {
            corpora.insert(name.clone(), Corpus::open(location)?);
        }
        let path = &recording.frames;
        let bytes = std::fs::read(path).map_err(|error| format!("{path}: {error}"))?;
        for frame in frames::read(&bytes)? {
            let (name, relative) = frame
                .name
                .split_once('/')
                .ok_or_else(|| format!("{path}: frame {} names no corpus", frame.name))?;
            let corpus = corpora
                .get(name)
                .ok_or_else(|| format!("{path}: frame {} is in no corpus given", frame.name))?;
            let Ok(source) = String::from_utf8(corpus.source(relative)?) else {
                if frame.status == 0 {
                    return Err(format!(
                        "{}: Elixir accepted source that is not UTF-8",
                        frame.name
                    ));
                }
                continue;
            };
            let parsed = reductions(&source, Options::default());
            let reached = parsed
                .counts
                .iter()
                .enumerate()
                .filter(|&(_, &count)| count > 0);
            match (frame.status, &parsed.result) {
                (0, Ok(())) => {
                    accepted += 1;
                    for (rule, &count) in reached {
                        tally.accepted[rule] += 1;
                        tally.reductions[rule] += u64::from(count);
                    }
                }
                (0, Err(error)) => {
                    eprintln!(
                        "{}: Elixir accepts it, the parser does not: {error:?}",
                        frame.name
                    );
                    ok = false;
                }
                (_, Ok(())) => {
                    eprintln!(
                        "{}: Elixir rejects it, the parser returns a tree",
                        frame.name
                    );
                    ok = false;
                }
                (_, Err(error)) => {
                    rejected += 1;
                    let expected = etf::decode(&frame.payload).map_err(|error| {
                        format!("{}: recorded error does not decode: {error:?}", frame.name)
                    })?;
                    let whole =
                        matches!(error, ParseError::Syntax(reason) if reason.to_term() == expected);
                    worded += usize::from(whole);
                    for (rule, _) in reached {
                        tally.rejected[rule] += 1;
                        tally.worded[rule] += u64::from(whole);
                    }
                }
            }
        }
    }
    Ok((accepted, rejected, worded, ok))
}

/// Whether every production is reached as the lists say, reporting each
/// one that is not.
fn check_lists(
    rules: &[String],
    tally: &Tally,
    unreached: (&str, &BTreeMap<String, String>),
    rejected_only: (&str, &BTreeMap<String, String>),
) -> bool {
    let mut ok = true;
    for (path, listed) in [unreached, rejected_only] {
        for production in listed.keys() {
            if !rules.contains(production) {
                eprintln!("{path} lists {production}, which is not a production of the grammar");
                ok = false;
            }
        }
    }
    // The accepting rule is never reduced by: the parser accepts instead.
    for (rule, production) in rules.iter().enumerate().skip(1) {
        let (in_unreached, in_rejected) = (
            unreached.1.contains_key(production),
            rejected_only.1.contains_key(production),
        );
        let problem = if in_unreached && in_rejected {
            Some(format!(
                "both {} and {} list it",
                unreached.0, rejected_only.0
            ))
        } else if tally.accepted[rule] > 0 {
            match (in_unreached, in_rejected) {
                (true, _) => Some(format!(
                    "an accepted input reaches it, which {} denies",
                    unreached.0
                )),
                (_, true) => Some(format!(
                    "an accepted input reaches it, which {} denies",
                    rejected_only.0
                )),
                _ => None,
            }
        } else if in_rejected {
            (tally.worded[rule] == 0).then(|| {
                format!(
                    "no input Elixir rejects reaches it with Elixir's whole error ({} without)",
                    tally.rejected[rule]
                )
            })
        } else if in_unreached {
            (tally.rejected[rule] > 0).then(|| {
                format!(
                    "{} inputs Elixir rejects reach it, {} with Elixir's whole error, which {} denies",
                    tally.rejected[rule], tally.worded[rule], unreached.0
                )
            })
        } else {
            Some(format!(
                "no accepted input reaches it ({} rejected inputs do, {} with Elixir's whole error), and no list names it",
                tally.rejected[rule], tally.worded[rule]
            ))
        };
        if let Some(problem) = problem {
            eprintln!("{production}: {problem}");
            ok = false;
        }
    }
    ok
}

fn run() -> Result<bool, String> {
    let args = arguments()?;
    let rules = grammar_rules();
    let mut tally = Tally::new(rules.len());
    let (accepted, rejected, worded, parsed) = count(&args.recordings, &mut tally)?;
    for (rule, production) in rules.iter().enumerate() {
        println!(
            "{rule}\t{production}\t{}\t{}\t{}\t{}",
            tally.accepted[rule], tally.reductions[rule], tally.rejected[rule], tally.worded[rule]
        );
    }
    let by_accepted = (1..rules.len())
        .filter(|&rule| tally.accepted[rule] > 0)
        .count();
    let only_worded = (1..rules.len())
        .filter(|&rule| tally.accepted[rule] == 0 && tally.worded[rule] > 0)
        .count();
    eprintln!(
        "{accepted} inputs Elixir accepts, {rejected} it rejects ({worded} worded); \
         of the grammar's {} rules, {by_accepted} reached by accepted input and {only_worded} more only by worded rejected input",
        rules.len() - 1
    );
    let unreached = read_listed(args.unreached.as_deref())?;
    let rejected_only = read_listed(args.rejected_only.as_deref())?;
    let listed = check_lists(
        &rules,
        &tally,
        (
            args.unreached.as_deref().unwrap_or("--unreached"),
            &unreached,
        ),
        (
            args.rejected_only.as_deref().unwrap_or("--rejected-only"),
            &rejected_only,
        ),
    );
    Ok(parsed && listed)
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(message) => {
            eprintln!("parser-reductions: {message}");
            ExitCode::from(2)
        }
    }
}
