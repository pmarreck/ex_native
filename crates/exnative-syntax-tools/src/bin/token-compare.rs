//! `token-compare [--list] [--terms] RECORDING NAME=DIR|NAME=FILE.bundle ...`:
//! compares the tokens this crate builds for Elixir's parser
//! (`elixir_tokens`) with those pinned Elixir's tokenizer gave it, which
//! tests/parser/lalr-tokens.exs records, input by input: each category and
//! position, and with `--terms` each whole token term (RECORDING.frames).
//! Prints how many inputs agree token for token, the first difference of
//! each other input grouped by kind with an example, and where only one
//! side's tokenizer rejects the input; with `--list`, every difference.
//! Exits 1 unless all agree.

use exnative_syntax::diff::first_difference;
use exnative_syntax::elixir_tokens::elixir_tokens;
use exnative_syntax::etf;
use exnative_syntax::parse::ParseError;
use exnative_syntax::term::Term;
use exnative_syntax_tools::corpus::Corpus;
use exnative_syntax_tools::frames;
use std::collections::{BTreeMap, HashMap};
use std::process::ExitCode;

/// A category, line and column.
type Plain = (String, usize, usize);

fn show(token: Option<&Plain>) -> String {
    token.map_or("the end".into(), |t| format!("{}@{}:{}", t.0, t.1, t.2))
}

fn theirs(tokens: &str) -> Result<Vec<Plain>, String> {
    tokens
        .split(' ')
        .filter(|t| !t.is_empty())
        .map(|t| {
            let (category, at) = t.rsplit_once('@').ok_or(format!("bad token {t}"))?;
            let (line, column) = at.split_once(':').ok_or(format!("bad token {t}"))?;
            Ok((
                category.to_string(),
                line.parse().map_err(|_| format!("bad token {t}"))?,
                column.parse().map_err(|_| format!("bad token {t}"))?,
            ))
        })
        .collect()
}

/// A token term's category, line and column.
fn plain(token: &Term) -> Plain {
    let Term::Tuple(items) = token else {
        return (format!("{token:?}"), 0, 0);
    };
    let category = match items.first() {
        Some(Term::Atom(name)) => name.clone(),
        other => format!("{other:?}"),
    };
    let number = |t: Option<&Term>| match t {
        Some(Term::Integer(n)) => format!("{n:?}")
            .trim_start_matches("Small(")
            .trim_end_matches(')')
            .parse()
            .unwrap_or(0),
        _ => 0,
    };
    match items.get(1) {
        Some(Term::Tuple(location)) => {
            (category, number(location.first()), number(location.get(1)))
        }
        _ => (category, 0, 0),
    }
}

fn run() -> Result<bool, String> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let list = args.first().is_some_and(|a| a == "--list");
    if list {
        args.remove(0);
    }
    let terms = args.first().is_some_and(|a| a == "--terms");
    if terms {
        args.remove(0);
    }
    let recorded: HashMap<String, Vec<u8>> = match terms {
        false => HashMap::new(),
        true => {
            let path = format!("{}.frames", args.first().ok_or("no recording")?);
            let bytes = std::fs::read(&path).map_err(|e| format!("{path}: {e}"))?;
            frames::read(&bytes)?
                .into_iter()
                .map(|f| (f.name, f.payload))
                .collect()
        }
    };
    let mut term_differences: BTreeMap<String, (usize, String)> = BTreeMap::new();
    if args.len() < 2 {
        return Err("usage: token-compare [--list] RECORDING NAME=DIR|NAME=FILE.bundle ...".into());
    }
    let mut corpora = HashMap::new();
    for spec in &args[1..] {
        let (name, location) = spec.split_once('=').ok_or(format!("bad corpus {spec}"))?;
        corpora.insert(name.to_string(), Corpus::open(location)?);
    }
    let recording = std::fs::read_to_string(&args[0]).map_err(|e| format!("{}: {e}", args[0]))?;
    let (mut agree, mut differ, mut both_reject) = (0usize, 0usize, 0usize);
    let mut kinds: BTreeMap<String, (usize, String)> = BTreeMap::new();
    let mut ours_reject: BTreeMap<String, (usize, String)> = BTreeMap::new();
    let mut theirs_reject: Vec<String> = Vec::new();
    for line in recording.lines() {
        let mut fields = line.splitn(3, '\t');
        let (Some(path), Some(result), Some(tokens)) =
            (fields.next(), fields.next(), fields.next())
        else {
            return Err(format!("{}: bad line {line}", args[0]));
        };
        let (corpus, relative) = path.split_once('/').ok_or(format!("bad path {path}"))?;
        let corpus = corpora
            .get(corpus)
            .ok_or(format!("no location for corpus {corpus}"))?;
        let Ok(source) = String::from_utf8(corpus.source(relative)?) else {
            continue;
        };
        let ours = elixir_tokens(&source);
        match (result, ours) {
            ("raised", _) => {}
            ("tokenizer", Err(_)) => both_reject += 1,
            ("tokenizer", Ok(_)) => theirs_reject.push(path.to_string()),
            (_, Err(error)) => {
                let reason = match error {
                    ParseError::Syntax(error) => error.to_string(),
                    ParseError::Unsupported(reason) => reason,
                };
                let kind = reason
                    .rsplit_once(" at ")
                    .map_or(reason.as_str(), |(k, _)| k);
                let entry = ours_reject
                    .entry(kind.to_string())
                    .or_insert((0, path.to_string()));
                entry.0 += 1;
            }
            (_, Ok(ours_terms)) => {
                let theirs = theirs(tokens)?;
                let ours: Vec<Plain> = ours_terms.iter().map(plain).collect();
                if terms && ours == theirs {
                    let payload = recorded
                        .get(path)
                        .ok_or(format!("{path}: no recorded terms"))?;
                    let expected = etf::decode(payload).map_err(|e| format!("{path}: {e:?}"))?;
                    if let Some((at, want, got)) =
                        first_difference(&expected, &Term::list(ours_terms))
                    {
                        let kind = at.split('/').skip(2).collect::<Vec<_>>().join("/");
                        let example = format!("{path}: at {at}: Elixir's {want:?}, ours {got:?}");
                        if list {
                            eprintln!("TERM {example}");
                        }
                        term_differences.entry(kind).or_insert((0, example)).0 += 1;
                        differ += 1;
                        continue;
                    }
                }
                match (0..ours.len().max(theirs.len())).find(|&i| ours.get(i) != theirs.get(i)) {
                    None => agree += 1,
                    Some(i) => {
                        differ += 1;
                        let (o, t) = (ours.get(i), theirs.get(i));
                        let kind = format!(
                            "ours {} vs Elixir's {}{}",
                            o.map_or("the end", |t| t.0.as_str()),
                            t.map_or("the end", |t| t.0.as_str()),
                            if o.map(|t| &t.0) == t.map(|t| &t.0) {
                                " (position)"
                            } else {
                                ""
                            }
                        );
                        let example =
                            format!("{path}: token {i}: ours {}, Elixir's {}", show(o), show(t));
                        if list {
                            eprintln!("DIFFERENT {example}");
                        }
                        kinds.entry(kind).or_insert((0, example)).0 += 1;
                    }
                }
            }
        }
    }
    let ours_rejected: usize = ours_reject.values().map(|(n, _)| n).sum();
    println!(
        "{agree} inputs agree token for token, {differ} differ; our tokens fail on {ours_rejected} \
         Elixir tokenizes; Elixir's tokenizer alone rejects {}; both reject {both_reject}",
        theirs_reject.len()
    );
    let mut sorted: Vec<_> = kinds.iter().collect();
    sorted.sort_by_key(|entry| std::cmp::Reverse(entry.1.0));
    for (kind, (count, example)) in sorted {
        println!("{count:7} {kind}  e.g. {example}");
    }
    for (kind, (count, example)) in &term_differences {
        println!(
            "{count:7} term differs {kind}  e.g. {}",
            example.chars().take(300).collect::<String>()
        );
    }
    for (kind, (count, example)) in &ours_reject {
        println!("{count:7} ours fail: {kind}  e.g. {example}");
    }
    for path in theirs_reject.iter().take(5) {
        println!("ONLY-ELIXIR-REJECTS {path}");
    }
    Ok(differ == 0 && ours_rejected == 0 && theirs_reject.is_empty())
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::from(2)
        }
    }
}
