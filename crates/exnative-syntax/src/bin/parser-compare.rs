//! Compares ExNative's parser with pinned Elixir's recorded parser output.
//!
//!   parser-compare --frames FILE --set tokens|plain [--matching FILE]
//!                  [--write-matching FILE] [--context N] [--list-unsupported]
//!                  [--require-accepted] NAME=DIR...
//!
//! `--context N` also prints, for each wrong tree, both subtrees N levels
//! above the first difference, and `--list-unsupported` prints each file the
//! parser reports as unsupported, with the reason and position.
//!
//! It fails when the encoder does not reproduce a recorded tree byte for byte,
//! when the parser returns a tree that differs from Elixir's, when it returns
//! a tree for source Elixir rejects or rejects source Elixir parses, or when a
//! file listed in --matching no longer matches. Source both reject matches
//! (Elixir's error message is not compared yet). Input the parser reports as
//! unsupported is counted, and fails only with `--require-accepted` when
//! Elixir parses it.

use exnative_syntax::diff::{ancestor, elixir_like, first_difference};
use exnative_syntax::parse::{
    IDENTIFIER_UNICODE_VERSION, NFC_UNICODE_VERSION, Options, ParseError, UNICODE_VERSION,
    string_to_quoted,
};
use exnative_syntax::term::Term;
use exnative_syntax::{etf, frames};
use std::collections::{BTreeMap, BTreeSet};
use std::process::ExitCode;

struct Arguments {
    frames: String,
    options: Options,
    matching: Option<String>,
    write_matching: Option<String>,
    context: Option<usize>,
    list_unsupported: bool,
    require_accepted: bool,
    corpora: BTreeMap<String, String>,
}

fn arguments() -> Result<Arguments, String> {
    let mut args = std::env::args().skip(1);
    let (mut frames, mut set, mut matching, mut write_matching) = (None, None, None, None);
    let mut context = None;
    let mut list_unsupported = false;
    let mut require_accepted = false;
    let mut corpora = BTreeMap::new();
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--frames" => frames = Some(value()?),
            "--set" => set = Some(value()?),
            "--matching" => matching = Some(value()?),
            "--write-matching" => write_matching = Some(value()?),
            "--list-unsupported" => list_unsupported = true,
            "--require-accepted" => require_accepted = true,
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
        context,
        list_unsupported,
        require_accepted,
        corpora,
    })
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
    let bytes = std::fs::read(&args.frames).map_err(|error| format!("{}: {error}", args.frames))?;
    let recorded = frames::read(&bytes)?;
    let mut ok = true;
    let mut reasons: BTreeMap<String, usize> = BTreeMap::new();
    let (mut matched, mut unsupported, mut encoder_mismatches, mut wrong) =
        (BTreeSet::new(), 0usize, 0usize, 0usize);
    let mut rejected = 0usize;
    // Files Elixir parses that the parser reports as unsupported.
    let mut unparsed = Vec::new();
    for frame in &recorded {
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
        let dir = args
            .corpora
            .get(corpus)
            .ok_or_else(|| format!("no directory given for corpus {corpus}"))?;
        let path = format!("{dir}/{relative}");
        let source = std::fs::read(&path).map_err(|error| format!("{path}: {error}"))?;
        let Ok(source) = String::from_utf8(source) else {
            unsupported += 1;
            if frame.status == 0 {
                unparsed.push(format!("{}: source that is not UTF-8", frame.name));
            }
            continue;
        };
        match string_to_quoted(&source, &frame.name, args.options) {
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
            Err(ParseError::Syntax(_)) if frame.status != 0 => {
                matched.insert(frame.name.clone());
                rejected += 1;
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
    if let Some(list) = &args.matching {
        let text = std::fs::read_to_string(list).map_err(|error| format!("{list}: {error}"))?;
        for name in text.lines().filter(|line| !line.is_empty()) {
            if !matched.contains(name) {
                eprintln!("REGRESSED {name}: listed as matching, no longer matches");
                ok = false;
            }
        }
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
