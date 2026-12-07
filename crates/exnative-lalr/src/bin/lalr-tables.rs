//! `lalr-tables GRAMMAR [YECC_TABLES]`: builds the LALR(1) tables of a
//! grammar in yecc's notation. Alone, it prints them in the comparable form
//! of `exnative_lalr::dump`; `lalr-tables GRAMMAR --rust SOURCE` prints
//! them as a Rust module, SOURCE naming the grammar in its header. Given the tables yecc generated for the same
//! grammar, in that form, it compares the two state by state and exits 1 at
//! the first difference. It also exits 1 when the grammar's `Expect` does
//! not count the conflicts resolved by shifting, or yecc would report a
//! conflict as an error.

use exnative_lalr::{dump, emit, lalr::Automaton, table::Tables, yrl};
use std::process::exit;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rust = args.len() == 3 && args[1] == "--rust";
    if args.is_empty() || (args.len() > 2 && !rust) {
        eprintln!("usage: lalr-tables GRAMMAR [YECC_TABLES | --rust SOURCE]");
        exit(2);
    }
    let read = |path: &str| {
        std::fs::read_to_string(path).unwrap_or_else(|e| {
            eprintln!("{path}: {e}");
            exit(2)
        })
    };
    let text = read(&args[0]);
    let grammar = yrl::read(&text).unwrap_or_else(|e| {
        eprintln!("{}: {e}", args[0]);
        exit(2)
    });
    let automaton = Automaton::new(&grammar);
    let tables = Tables::new(&grammar, &automaton);
    let ours = dump::Dump::from_tables(&grammar, &tables);
    let defaults = tables.states.iter().filter(|s| s.default.is_some()).count();
    eprintln!(
        "{} terminals, {} nonterminals, {} rules, {} states ({defaults} with a default reduction); \
         conflicts: {} resolved by precedence, {} by nonassociativity, {} by shifting (Expect {}), \
         {} errors",
        grammar.terminals.len(),
        grammar.nonterminals.len(),
        grammar.rules.len(),
        tables.states.len(),
        tables.resolved,
        tables.nonassociative,
        tables.default_shifts,
        grammar.expect,
        tables.errors.len()
    );
    let mut failed = false;
    for error in &tables.errors {
        eprintln!("CONFLICT {error}");
        failed = true;
    }
    if tables.default_shifts != grammar.expect {
        eprintln!(
            "EXPECT: {} conflicts resolved by shifting, the grammar expects {}",
            tables.default_shifts, grammar.expect
        );
        failed = true;
    }
    match args.get(1) {
        _ if rust => print!(
            "{}",
            emit::rust_module(&grammar, &tables, &emit::notices(&text), &args[2])
        ),
        None => print!("{}", ours.write()),
        Some(path) => {
            let theirs = dump::Dump::parse(&read(path)).unwrap_or_else(|e| {
                eprintln!("{path}: {e}");
                exit(2)
            });
            match dump::compare(&ours, &theirs) {
                Ok(paired) => eprintln!("{paired} states equal to yecc's"),
                Err(difference) => {
                    eprintln!("DIFFERENT: {difference}");
                    failed = true;
                }
            }
        }
    }
    if failed {
        exit(1);
    }
}
