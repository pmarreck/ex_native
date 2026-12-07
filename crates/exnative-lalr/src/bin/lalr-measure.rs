//! `lalr-measure GRAMMAR RECORDING [CLASSES]`: runs the tables generated
//! from GRAMMAR over the tokens pinned Elixir's tokenizer gave its parser
//! (tests/parser/lalr-tokens.exs records them) and compares where each
//! input ends with where Elixir's parser ended. Accepted inputs must be
//! accepted, and an error of Elixir's automaton must be at the token where
//! the tables have no action; any other outcome is a disagreement, and the
//! tool exits 1. Errors that Elixir's grammar actions report are counted
//! apart, as the tables alone cannot place them, by whether the tables
//! accept the input or stop at a token of their own; so are errors in the
//! code of a string's `#{...}`, which an action parses with a parse of its
//! own: an error of Elixir's automaton at no token of the input's. Prints
//! one line per corpus; CLASSES, if given, gets one `path class` line per
//! input.

use exnative_lalr::{driver, lalr::Automaton, table::Tables, yrl};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;
use std::process::exit;

const CLASSES: [&str; 8] = [
    "accepted",
    "automaton",
    "action-accepted",
    "action-stopped",
    "tokenizer",
    "raised",
    "disagreement",
    "interpolation",
];

fn fail(message: String) -> ! {
    eprintln!("{message}");
    exit(2)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !(2..=3).contains(&args.len()) {
        fail("usage: lalr-measure GRAMMAR RECORDING [CLASSES]".into());
    }
    let read =
        |path: &str| std::fs::read_to_string(path).unwrap_or_else(|e| fail(format!("{path}: {e}")));
    let grammar = yrl::read(&read(&args[0])).unwrap_or_else(|e| fail(format!("{}: {e}", args[0])));
    let tables = Tables::new(&grammar, &Automaton::new(&grammar));
    let terminal: HashMap<&str, usize> = grammar
        .terminals
        .iter()
        .enumerate()
        .map(|(i, t)| (t.as_str(), i))
        .collect();
    let mut counts: BTreeMap<String, [usize; CLASSES.len()]> = BTreeMap::new();
    let mut classes = String::new();
    for (n, line) in read(&args[1]).lines().enumerate() {
        let bad = || fail(format!("{}:{}: {line}", args[1], n + 1));
        let mut fields = line.splitn(3, '\t');
        let (Some(path), Some(result), Some(tokens)) =
            (fields.next(), fields.next(), fields.next())
        else {
            bad()
        };
        let mut terminals = Vec::new();
        let mut locations = Vec::new();
        for token in tokens.split(' ').filter(|t| !t.is_empty()) {
            let (category, location) = token.rsplit_once('@').unwrap_or_else(|| bad());
            let t = *terminal.get(category).unwrap_or_else(|| {
                fail(format!(
                    "{path}: {category} is not a terminal of the grammar"
                ))
            });
            terminals.push(t);
            locations.push(location);
        }
        let class = match result.split_once(' ').unwrap_or((result, "")) {
            ("tokenizer", _) => "tokenizer",
            ("raised", _) => "raised",
            (kind, at) => {
                let ended = driver::run(&grammar, &tables, &terminals);
                // An error at the end is reported at the last token.
                let stopped_at = |i: usize| {
                    locations
                        .get(i.min(locations.len().saturating_sub(1)))
                        .copied()
                };
                match (kind, ended) {
                    ("automaton", _) if !locations.contains(&at) => "interpolation",
                    ("ok", Ok(())) => "accepted",
                    ("automaton", Err(i)) if stopped_at(i) == Some(at) => "automaton",
                    ("action", Ok(())) => "action-accepted",
                    ("action", Err(_)) => "action-stopped",
                    _ => {
                        let ours = match ended {
                            Ok(()) => "accepts".to_string(),
                            Err(i) => format!("stops at {}", stopped_at(i).unwrap_or("the start")),
                        };
                        eprintln!("DISAGREEMENT {path}: Elixir {result}, the tables {ours}");
                        "disagreement"
                    }
                }
            }
        };
        let corpus = path.split('/').next().unwrap_or(path).to_string();
        counts.entry(corpus).or_default()[CLASSES.iter().position(|&c| c == class).unwrap()] += 1;
        writeln!(classes, "{path} {class}").unwrap();
    }
    let mut disagreements = 0;
    for (corpus, c) in &counts {
        let total: usize = c.iter().sum();
        println!(
            "{corpus}: {total} files: {} accepted; rejected by Elixir's automaton {}, all at the \
             tables' token; by its actions {} (the tables accept {} of them, stop elsewhere on {}); \
             in interpolated code {}; by its tokenizer {}; raised {}; {} disagreements",
            c[0],
            c[1],
            c[2] + c[3],
            c[2],
            c[3],
            c[7],
            c[4],
            c[5],
            c[6]
        );
        disagreements += c[6];
    }
    if let Some(path) = args.get(2) {
        std::fs::write(path, classes).unwrap_or_else(|e| fail(format!("{path}: {e}")));
    }
    if disagreements > 0 {
        exit(1);
    }
}
