//! Compares ExNative's parser with pinned Elixir's recorded parser output.
//!
//!   parser-compare --frames FILE --set tokens|plain [--matching FILE]
//!                  [--write-matching FILE] [--placed FILE] [--write-placed FILE]
//!                  [--placed-at-least N] [--accepted-at-least N] [--context N]
//!                  [--list-unsupported] [--errors] [--messages] [--require-accepted]
//!                  [--warnings FILE [--unwarned FILE] [--write-unwarned FILE]
//!                   [--unwarned-at-most N]]
//!                  NAME=DIR|NAME=FILE.bundle...
//!
//! A corpus is a directory, or a bundle (a name ending in `.bundle`): one
//! file of records as tests/parser/enumerate.exs writes them, each a u32
//! length and the relative path the input would have as a file, then a u32
//! length and its text, lengths big-endian. Every record of a bundle must
//! have a frame.
//!
//! `--context N` also prints, for each wrong tree, both subtrees N levels
//! above the first difference, and `--list-unsupported` prints each file the
//! parser reports as unsupported, with the reason and position. `--errors`
//! counts, of the source both reject, the syntax errors at Elixir's line and
//! column, those elsewhere (each printed with both positions) and the
//! source reported as unsupported; it measures, and fails nothing. It also
//! counts the syntax errors whose whole `{meta, message, token}` is
//! Elixir's, and `--messages` prints the forms of Elixir's messages the
//! parser does not reproduce yet, the most frequent first, each with an
//! example.
//!
//! An input is placed when both reject it and the parser's syntax error sits
//! at Elixir's line and column. `--placed FILE` fails when a file it lists is
//! no longer placed, `--write-placed FILE` writes the placed files, and
//! `--placed-at-least N` fails when fewer than N inputs are placed.
//!
//! An input is worded when both reject it and the parser's syntax error is
//! Elixir's whole `{meta, message, token}`. `--worded FILE` fails when a file
//! it lists is no longer worded, `--write-worded FILE` writes the worded
//! files, and `--worded-at-least N` fails when fewer than N inputs are
//! worded.
//!
//! `--warnings FILE` compares the parser's warnings with the oracle's
//! warnings frames (src/warnings.rs): a warning Elixir does not report, or
//! out of its order, always fails; an input lacking some of Elixir's
//! warnings fails unless `--unwarned FILE` lists it, or while there are at
//! most `--unwarned-at-most N` such inputs, and with neither given, always.
//! A listed input that no longer lacks one fails until it leaves the list.
//! `--write-unwarned FILE` writes the inputs that lack one.
//!
//! It prints how many of the inputs Elixir accepts, the only ones whose
//! trees are compared (the rest test rejection), and `--accepted-at-least N`
//! fails when fewer than N are, so that inputs drifting toward invalid code
//! cannot weaken a comparison unnoticed.
//!
//! It fails when the encoder does not reproduce a recorded tree byte for byte,
//! when the parser returns a tree that differs from Elixir's, when it returns
//! a tree for source Elixir rejects or rejects source Elixir parses, or when a
//! file listed in --matching no longer matches. Source both reject matches
//! whatever the error (its position counts only toward being placed, and
//! its message only toward the messages matched). Input the parser reports as
//! unsupported is counted, and fails only with `--require-accepted` when
//! Elixir parses it.

use exnative_syntax::corpus::{Corpus, read_bundle};
use exnative_syntax::diff::{ancestor, elixir_like, first_difference};
use exnative_syntax::errors::elixir_position;
use exnative_syntax::parse::{
    IDENTIFIER_UNICODE_VERSION, NFC_UNICODE_VERSION, Options, ParseError, UNICODE_VERSION,
    string_to_quoted_with_warnings,
};
use exnative_syntax::term::Term;
use exnative_syntax::warnings::{Ledger, read_recorded, recorded_for};
use exnative_syntax::{etf, frames};
use std::collections::{BTreeMap, BTreeSet};
use std::process::ExitCode;

struct Arguments {
    frames: String,
    options: Options,
    matching: Option<String>,
    write_matching: Option<String>,
    placed: Option<String>,
    write_placed: Option<String>,
    placed_at_least: usize,
    worded: Option<String>,
    write_worded: Option<String>,
    worded_at_least: usize,
    accepted_at_least: usize,
    context: Option<usize>,
    list_unsupported: bool,
    require_accepted: bool,
    errors: bool,
    messages: bool,
    warnings: WarningArguments,
    corpora: BTreeMap<String, String>,
}

/// The warnings comparison: the oracle's warnings frames, the inputs
/// whose warnings the parser does not reproduce yet, and for a bundle, how
/// many such inputs there may be at most.
#[derive(Default)]
struct WarningArguments {
    frames: Option<String>,
    unwarned: Option<String>,
    write_unwarned: Option<String>,
    unwarned_at_most: Option<usize>,
}

fn arguments() -> Result<Arguments, String> {
    let mut args = std::env::args().skip(1);
    let (mut frames, mut set, mut matching, mut write_matching) = (None, None, None, None);
    let (mut placed, mut write_placed, mut placed_at_least) = (None, None, 0);
    let (mut worded, mut write_worded, mut worded_at_least) = (None, None, 0);
    let mut accepted_at_least = 0;
    let mut context = None;
    let mut list_unsupported = false;
    let mut require_accepted = false;
    let mut errors = false;
    let mut messages = false;
    let mut warnings = WarningArguments::default();
    let mut corpora = BTreeMap::new();
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--frames" => frames = Some(value()?),
            "--set" => set = Some(value()?),
            "--matching" => matching = Some(value()?),
            "--write-matching" => write_matching = Some(value()?),
            "--placed" => placed = Some(value()?),
            "--write-placed" => write_placed = Some(value()?),
            "--worded" => worded = Some(value()?),
            "--write-worded" => write_worded = Some(value()?),
            "--worded-at-least" => {
                let text = value()?;
                worded_at_least = text
                    .parse()
                    .map_err(|_| format!("--worded-at-least needs a number, got {text}"))?;
            }
            "--placed-at-least" => {
                let text = value()?;
                placed_at_least = text
                    .parse()
                    .map_err(|_| format!("--placed-at-least needs a number, got {text}"))?;
            }
            "--accepted-at-least" => {
                let text = value()?;
                accepted_at_least = text
                    .parse()
                    .map_err(|_| format!("--accepted-at-least needs a number, got {text}"))?;
            }
            "--list-unsupported" => list_unsupported = true,
            "--require-accepted" => require_accepted = true,
            "--errors" => errors = true,
            "--messages" => messages = true,
            "--warnings" => warnings.frames = Some(value()?),
            "--unwarned" => warnings.unwarned = Some(value()?),
            "--write-unwarned" => warnings.write_unwarned = Some(value()?),
            "--unwarned-at-most" => {
                let text = value()?;
                warnings.unwarned_at_most = Some(
                    text.parse()
                        .map_err(|_| format!("--unwarned-at-most needs a number, got {text}"))?,
                );
            }
            "--context" => {
                let text = value()?;
                context = Some(
                    text.parse()
                        .map_err(|_| format!("--context needs a number, got {text}"))?,
                );
            }
            _ => {
                let (name, dir) = arg
                    .split_once('=')
                    .ok_or_else(|| format!("expected NAME=DIR, got {arg}"))?;
                if corpora.insert(name.to_owned(), dir.to_owned()).is_some() {
                    return Err(format!("corpus {name} given twice"));
                }
            }
        }
    }
    let options = match set.as_deref() {
        Some("tokens") => Options {
            columns: true,
            token_metadata: true,
        },
        Some("plain") => Options::default(),
        other => return Err(format!("--set must be tokens or plain, got {other:?}")),
    };
    let frames = frames.ok_or("--frames is required")?;
    Ok(Arguments {
        frames,
        options,
        matching,
        write_matching,
        placed,
        write_placed,
        placed_at_least,
        worded,
        write_worded,
        worded_at_least,
        accepted_at_least,
        context,
        list_unsupported,
        require_accepted,
        messages,
        errors,
        warnings,
        corpora,
    })
}

/// The form of Elixir's message in `reason`, `{meta, message, token}`: its
/// text, or its prefix, to the first line break and at most 60 characters,
/// digits elided, and whether it has a token.
fn message_form(reason: &Term) -> String {
    let Term::Tuple(parts) = reason else {
        return "?".to_owned();
    };
    let text = |term: &Term| match term {
        Term::Binary(bytes) => String::from_utf8_lossy(bytes).into_owned(),
        _ => String::new(),
    };
    let (message, pair) = match parts.get(1) {
        Some(Term::Tuple(pair)) if pair.len() == 2 => (text(&pair[0]), "pair "),
        Some(term) => (text(term), ""),
        None => (String::new(), ""),
    };
    let first: String = message
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(60)
        .map(|c| if c.is_ascii_digit() { '_' } else { c })
        .collect();
    let token = match parts.get(2).map(text) {
        Some(token) if !token.is_empty() => " + token",
        _ => "",
    };
    format!("{pair}{first:?}{token}")
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(message) => {
            eprintln!("parser-compare: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<bool, String> {
    let args = arguments()?;
    let mut corpora = BTreeMap::new();
    for (name, location) in &args.corpora {
        let corpus = match location.ends_with(".bundle") {
            true => Corpus::Bundle(read_bundle(location)?),
            false => Corpus::Dir(location.clone()),
        };
        corpora.insert(name.clone(), corpus);
    }
    // How many frames each corpus has, which must cover a bundle.
    let mut framed: BTreeMap<String, usize> = BTreeMap::new();
    let bytes = std::fs::read(&args.frames).map_err(|error| format!("{}: {error}", args.frames))?;
    let recorded = frames::read(&bytes)?;
    let mut ok = true;
    let mut reasons: BTreeMap<String, usize> = BTreeMap::new();
    let (mut matched, mut unsupported, mut encoder_mismatches, mut wrong) =
        (BTreeSet::new(), 0usize, 0usize, 0usize);
    let mut rejected = 0usize;
    // The inputs Elixir accepts, as recorded.
    let mut accepted = 0usize;
    // Of the source both reject: syntax errors at Elixir's position, syntax
    // errors elsewhere, and source reported as unsupported.
    let (mut same_place, mut elsewhere, mut unsupported_rejected) = (0usize, 0usize, 0usize);
    // The names of the inputs placed: both reject, at Elixir's position.
    let mut placed = BTreeSet::new();
    // Syntax errors whose whole reason is Elixir's, and for the others the
    // form of Elixir's message: how many, and the first example.
    let mut same_message = 0usize;
    // The names of the inputs worded: both reject, with Elixir's whole error.
    let mut worded = BTreeSet::new();
    let mut message_forms: BTreeMap<String, (usize, String)> = BTreeMap::new();
    // Files Elixir parses that the parser reports as unsupported.
    let mut unparsed = Vec::new();
    let recorded_warnings = read_warnings(&args.warnings, &recorded)?;
    let mut ledger = Ledger::default();
    let no_warnings = Term::list(Vec::new());
    for frame in &recorded {
        if let Some((corpus, _)) = frame.name.split_once('/') {
            *framed.entry(corpus.to_owned()).or_default() += 1;
        }
        if frame.status == 0 {
            accepted += 1;
        }
        let expected = etf::decode(&frame.payload).map_err(|error| {
            format!(
                "{}: recorded payload does not decode: {error:?}",
                frame.name
            )
        })?;
        if etf::encode(&expected) != frame.payload {
            encoder_mismatches += 1;
            if encoder_mismatches <= 5 {
                eprintln!(
                    "ENCODER {}: encoding the decoded tree changes its bytes",
                    frame.name
                );
            }
            continue;
        }
        let (corpus, relative) = frame
            .name
            .split_once('/')
            .ok_or_else(|| format!("frame name {} has no corpus", frame.name))?;
        let source = match corpora.get(corpus) {
            Some(Corpus::Dir(dir)) => {
                let path = format!("{dir}/{relative}");
                std::fs::read(&path).map_err(|error| format!("{path}: {error}"))?
            }
            Some(Corpus::Bundle(records)) => records
                .get(relative)
                .cloned()
                .ok_or_else(|| format!("{}: not in the bundle", frame.name))?,
            None => return Err(format!("no directory given for corpus {corpus}")),
        };
        let Ok(source) = String::from_utf8(source) else {
            unsupported += 1;
            if frame.status == 0 {
                unparsed.push(format!("{}: source that is not UTF-8", frame.name));
            }
            continue;
        };
        let (result, warnings) = string_to_quoted_with_warnings(&source, &frame.name, args.options);
        if let Some(recorded) = &recorded_warnings {
            let expected = recorded_for(recorded, &frame.name, &no_warnings);
            ledger.record(&frame.name, expected, &warnings);
        }
        match result {
            Ok(actual) if frame.status == 0 && etf::encode(&actual) == frame.payload => {
                matched.insert(frame.name.clone());
            }
            Ok(actual) => {
                wrong += 1;
                if frame.status != 0 {
                    eprintln!(
                        "WRONG {}: Elixir reports an error, the parser returned a tree",
                        frame.name
                    );
                } else if let Some((at, left, right)) = first_difference(&expected, &actual) {
                    eprintln!(
                        "WRONG {} at {at}:\n  Elixir: {}\n  parser: {}",
                        frame.name,
                        brief(&left),
                        brief(&right)
                    );
                    if let (Term::Binary(left), Term::Binary(right)) = (&left, &right) {
                        eprintln!("{}", binary_difference(left, right));
                    }
                    if let Some(up) = args.context {
                        let show = |term| {
                            ancestor(term, &at, up).map_or_else(|| "?".to_owned(), elixir_like)
                        };
                        eprintln!(
                            "  Elixir context: {}\n  parser context: {}",
                            show(&expected),
                            show(&actual)
                        );
                    }
                } else {
                    eprintln!("WRONG {}: equal trees with different encodings", frame.name);
                }
            }
            Err(ParseError::Syntax(reason)) if frame.status != 0 => {
                matched.insert(frame.name.clone());
                rejected += 1;
                if reason.to_term() == expected {
                    same_message += 1;
                    worded.insert(frame.name.clone());
                } else if args.messages {
                    let entry = message_forms.entry(message_form(&expected)).or_insert((
                        0,
                        format!(
                            "{}\n      Elixir: {}\n      parser: {}",
                            frame.name,
                            elixir_like(&expected),
                            elixir_like(&reason.to_term())
                        ),
                    ));
                    entry.0 += 1;
                }
                let theirs = elixir_position(&expected);
                if theirs.is_some() && theirs == reason.position() {
                    same_place += 1;
                    placed.insert(frame.name.clone());
                } else {
                    elsewhere += 1;
                    if args.errors {
                        let place = |at: Option<(usize, Option<usize>)>| match at {
                            None => "?".to_owned(),
                            Some((line, None)) => format!("{line}"),
                            Some((line, Some(column))) => format!("{line}:{column}"),
                        };
                        eprintln!(
                            "ERROR-PLACE {}: Elixir at {}, the parser reports {reason}",
                            frame.name,
                            place(theirs)
                        );
                    }
                }
            }
            Err(ParseError::Syntax(reason)) => {
                wrong += 1;
                eprintln!(
                    "WRONG {}: Elixir parses it, the parser reports {reason}",
                    frame.name
                );
            }
            Err(ParseError::Unsupported(reason)) => {
                unsupported += 1;
                if frame.status != 0 {
                    unsupported_rejected += 1;
                }
                if frame.status == 0 {
                    unparsed.push(format!("{}: {reason}", frame.name));
                }
                if args.list_unsupported {
                    eprintln!("UNSUPPORTED {}: {reason}", frame.name);
                }
                // The reason without its position, to show what to write next.
                let kind = reason
                    .rsplit_once(" at ")
                    .map_or(reason.as_str(), |(kind, _)| kind);
                *reasons.entry(kind.to_owned()).or_insert(0usize) += 1;
            }
        }
    }
    let mut ranked: Vec<_> = reasons.into_iter().collect();
    ranked.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(&right.0)));
    for (kind, count) in ranked.iter().take(15) {
        eprintln!("unsupported {count:5} {kind}");
    }
    if encoder_mismatches > 0 || wrong > 0 {
        ok = false;
    }
    // Every record of a bundle must have been compared.
    for (name, corpus) in &corpora {
        if let Corpus::Bundle(records) = corpus {
            let covered = framed.get(name).copied().unwrap_or(0);
            if covered != records.len() {
                eprintln!(
                    "BUNDLE {name}: {} records, {covered} with frames",
                    records.len()
                );
                ok = false;
            }
        }
    }
    if args.require_accepted {
        for file in &unparsed {
            eprintln!("UNPARSED {file}: Elixir parses it");
        }
        println!(
            "{} files Elixir parses reported unsupported",
            unparsed.len()
        );
        ok &= unparsed.is_empty();
    }
    if args.errors {
        println!(
            "{} files both reject: {same_place} syntax errors at Elixir's line and column, {elsewhere} elsewhere, {unsupported_rejected} reported unsupported; {same_message} with Elixir's whole message",
            same_place + elsewhere + unsupported_rejected
        );
    }
    if args.messages {
        let mut forms: Vec<_> = message_forms.into_iter().collect();
        forms.sort_by(|left, right| right.1.0.cmp(&left.1.0).then_with(|| left.0.cmp(&right.0)));
        for (form, (count, example)) in &forms {
            eprintln!("message {count:8} {form}\n    e.g. {example}");
        }
    }
    if let Some(list) = &args.matching {
        let text = std::fs::read_to_string(list).map_err(|error| format!("{list}: {error}"))?;
        for name in text.lines().filter(|line| !line.is_empty()) {
            if !matched.contains(name) {
                eprintln!("REGRESSED {name}: listed as matching, no longer matches");
                ok = false;
            }
        }
    }
    if let Some(list) = &args.placed {
        let text = std::fs::read_to_string(list).map_err(|error| format!("{list}: {error}"))?;
        for name in text.lines().filter(|line| !line.is_empty()) {
            if !placed.contains(name) {
                eprintln!(
                    "MISPLACED {name}: listed as placed, no longer rejected at Elixir's position"
                );
                ok = false;
            }
        }
    }
    if let Some(list) = &args.worded {
        let text = std::fs::read_to_string(list).map_err(|error| format!("{list}: {error}"))?;
        for name in text.lines().filter(|line| !line.is_empty()) {
            if !worded.contains(name) {
                eprintln!(
                    "MISWORDED {name}: listed as worded, no longer rejected with Elixir's whole error"
                );
                ok = false;
            }
        }
    }
    if same_message < args.worded_at_least {
        eprintln!(
            "MISWORDED: {same_message} inputs worded, fewer than the {} required",
            args.worded_at_least
        );
        ok = false;
    }
    if same_place < args.placed_at_least {
        eprintln!(
            "MISPLACED: {same_place} inputs placed, fewer than the {} required",
            args.placed_at_least
        );
        ok = false;
    }
    println!(
        "{accepted} of {} files Elixir accepts, whose trees are compared",
        recorded.len()
    );
    if accepted < args.accepted_at_least {
        eprintln!(
            "ACCEPTED: {accepted} inputs Elixir accepts, fewer than the {} required",
            args.accepted_at_least
        );
        ok = false;
    }
    if recorded_warnings.is_some() {
        ok &= check_warnings(&args.warnings, &ledger)?;
    }
    if let Some(path) = &args.write_placed {
        let text: String = placed.iter().map(|name| format!("{name}\n")).collect();
        std::fs::write(path, text).map_err(|error| format!("{path}: {error}"))?;
    }
    if let Some(path) = &args.write_worded {
        let text: String = worded.iter().map(|name| format!("{name}\n")).collect();
        std::fs::write(path, text).map_err(|error| format!("{path}: {error}"))?;
    }
    if let Some(path) = &args.write_matching {
        let text: String = matched.iter().map(|name| format!("{name}\n")).collect();
        std::fs::write(path, text).map_err(|error| format!("{path}: {error}"))?;
    }
    println!(
        "{} files: {} match ({} rejected as Elixir rejects them), {} unsupported, {} wrong, {} encoder mismatches (Unicode {} graphemes, {} identifiers, {} normalization)",
        recorded.len(),
        matched.len(),
        rejected,
        unsupported,
        wrong,
        encoder_mismatches,
        UNICODE_VERSION,
        IDENTIFIER_UNICODE_VERSION,
        NFC_UNICODE_VERSION
    );
    Ok(ok)
}

/// The oracle's warnings for each input, when the comparison is asked for.
fn read_warnings(
    args: &WarningArguments,
    recorded: &[frames::Frame],
) -> Result<Option<BTreeMap<String, Term>>, String> {
    let Some(path) = &args.frames else {
        return Ok(None);
    };
    let bytes = std::fs::read(path).map_err(|error| format!("{path}: {error}"))?;
    let names: Vec<&str> = recorded.iter().map(|frame| frame.name.as_str()).collect();
    read_recorded(&bytes, &names).map(Some)
}

/// Reports the warnings comparison and whether it passes (src/warnings.rs).
fn check_warnings(args: &WarningArguments, ledger: &Ledger) -> Result<bool, String> {
    let listed = match &args.unwarned {
        Some(path) => {
            let text = std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
            Some(
                text.lines()
                    .filter(|line| !line.is_empty())
                    .map(str::to_owned)
                    .collect(),
            )
        }
        None => None,
    };
    let (ok, problems, summary) = ledger.verdict(listed.as_ref(), args.unwarned_at_most);
    for problem in &problems {
        eprintln!("{problem}");
    }
    println!("{summary}");
    if let Some(path) = &args.write_unwarned {
        let text: String = ledger
            .missing
            .iter()
            .map(|name| format!("{name}\n"))
            .collect();
        std::fs::write(path, text).map_err(|error| format!("{path}: {error}"))?;
    }
    Ok(ok)
}

/// Where two binaries first differ, with the text around it on each side.
fn binary_difference(left: &[u8], right: &[u8]) -> String {
    let at = left.iter().zip(right).take_while(|(a, b)| a == b).count();
    let around = |bytes: &[u8]| {
        let start = at.saturating_sub(40);
        let end = (at + 40).min(bytes.len());
        format!("{:?}", String::from_utf8_lossy(&bytes[start..end]))
    };
    format!(
        "  first difference at byte {at}:\n  Elixir: {}\n  parser: {}",
        around(left),
        around(right)
    )
}

fn brief(term: &exnative_syntax::term::Term) -> String {
    let text = format!("{term:?}");
    if text.len() > 300 {
        format!("{}...", &text[..text.floor_char_boundary(300)])
    } else {
        text
    }
}
