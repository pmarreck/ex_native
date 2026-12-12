//! Counts, for each rule of the grammar ExNative's parser runs on, how many
//! of the inputs Elixir accepts reduce by it, so that a production no
//! accepted input reaches is found rather than assumed covered
//! (docs/plan_context/native-frontend.md).
//!
//!   parser-reductions [--unreached FILE]
//!                     (--frames FILE NAME=DIR|NAME=FILE.bundle...)...
//!
//! Each `--frames` is a parser oracle's recording (tests/parser/oracle.exs)
//! of the corpora named after it, up to the next `--frames`, read as
//! parser-compare reads one: a frame `NAME/PATH` is the input at PATH in
//! corpus NAME, and it counts when Elixir accepted it (status 0). Giving
//! each recording its own corpora lets runs recorded under one name, such
//! as the derived runs' `enum`, be counted together. It prints one line per rule,
//! tab-separated: the rule's index, its production as
//! crates/exnative-syntax/src/lalr/tables.rs names and spells it, how many
//! inputs reduce by it and how many reductions there are in all.
//!
//! `--unreached FILE` lists the productions no accepted input may reach,
//! one per line with its reason after a tab (`#` starts a comment): it
//! fails when another production is not reached, and when a listed one is.
//! An input Elixir accepts that the parser does not parse fails the run
//! too, as it fails parser-compare.

use exnative_syntax::parse::{Options, grammar_rules, reductions};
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
}

fn arguments() -> Result<Arguments, String> {
    let mut args = std::env::args().skip(1);
    let (mut recordings, mut unreached) = (Vec::<Recording>::new(), None);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--frames" => recordings.push(Recording {
                frames: value()?,
                corpora: BTreeMap::new(),
            }),
            "--unreached" => unreached = Some(value()?),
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
            "usage: parser-reductions [--unreached FILE] (--frames FILE NAME=DIR...)...".into(),
        );
    }
    Ok(Arguments {
        recordings,
        unreached,
    })
}

/// The productions `path` lists, each with its reason.
fn read_unreached(path: &str) -> Result<BTreeMap<String, String>, String> {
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

fn run() -> Result<bool, String> {
    let args = arguments()?;
    let rules = grammar_rules();
    let (mut inputs, mut reduced) = (vec![0u64; rules.len()], vec![0u64; rules.len()]);
    let (mut accepted, mut ok) = (0usize, true);
    for recording in &args.recordings {
        let mut corpora = BTreeMap::new();
        for (name, location) in &recording.corpora {
            corpora.insert(name.clone(), Corpus::open(location)?);
        }
        let path = &recording.frames;
        let bytes = std::fs::read(path).map_err(|error| format!("{path}: {error}"))?;
        for frame in frames::read(&bytes)? {
            if frame.status != 0 {
                continue;
            }
            let (name, relative) = frame
                .name
                .split_once('/')
                .ok_or_else(|| format!("{path}: frame {} names no corpus", frame.name))?;
            let corpus = corpora
                .get(name)
                .ok_or_else(|| format!("{path}: frame {} is in no corpus given", frame.name))?;
            let source = String::from_utf8(corpus.source(relative)?)
                .map_err(|_| format!("{}: Elixir accepted source that is not UTF-8", frame.name))?;
            accepted += 1;
            match reductions(&source, Options::default()) {
                Ok(counts) => {
                    for (rule, &count) in counts.iter().enumerate() {
                        if count > 0 {
                            inputs[rule] += 1;
                            reduced[rule] += u64::from(count);
                        }
                    }
                }
                Err(error) => {
                    eprintln!(
                        "{}: Elixir accepts it, the parser does not: {error:?}",
                        frame.name
                    );
                    ok = false;
                }
            }
        }
    }
    for (rule, production) in rules.iter().enumerate() {
        println!("{rule}\t{production}\t{}\t{}", inputs[rule], reduced[rule]);
    }
    // The accepting rule is never reduced by: the parser accepts instead.
    let unreached: Vec<&String> = (1..rules.len())
        .filter(|&rule| inputs[rule] == 0)
        .map(|rule| &rules[rule])
        .collect();
    eprintln!(
        "{accepted} inputs Elixir accepts; {} of the grammar's {} rules reached",
        rules.len() - 1 - unreached.len(),
        rules.len() - 1
    );
    if let Some(path) = &args.unreached {
        let listed = read_unreached(path)?;
        for production in &unreached {
            if !listed.contains_key(*production) {
                eprintln!("no accepted input reaches {production}, which {path} does not list");
                ok = false;
            }
        }
        for production in listed.keys() {
            if !rules.contains(production) {
                eprintln!("{path} lists {production}, which is not a production of the grammar");
                ok = false;
            } else if !unreached.contains(&production) {
                eprintln!("{path} lists {production}, which an accepted input now reaches");
                ok = false;
            }
        }
    }
    Ok(ok)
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
