//! Prints the alias facts the parser records for each file, one per line:
//! `FILE LINE COLUMN ROLE MODULE SITE`, tab-separated, where MODULE is the
//! resolved module (`?` and the reason when unresolved, `~` before it when it
//! rests on the assumption that a `use` set up no alias) and SITE is the
//! `LINE:COLUMN` of the call or struct the reference belongs to, or `-`.
//!
//!   alias-facts FILE...

use exnative_syntax::aliases::{Role, references};
use exnative_syntax::parse::{Options, string_to_quoted};
use std::process::ExitCode;

fn main() -> ExitCode {
    let files: Vec<String> = std::env::args().skip(1).collect();
    if files.is_empty() {
        eprintln!("usage: alias-facts FILE...");
        return ExitCode::from(2);
    }
    let options = Options {
        columns: true,
        token_metadata: true,
    };
    let mut ok = true;
    for file in &files {
        let source = match std::fs::read_to_string(file) {
            Ok(source) => source,
            Err(error) => {
                eprintln!("alias-facts: {file}: {error}");
                ok = false;
                continue;
            }
        };
        let tree = match string_to_quoted(&source, file, options) {
            Ok(tree) => tree,
            Err(error) => {
                eprintln!("alias-facts: {file}: {error:?}");
                ok = false;
                continue;
            }
        };
        for reference in references(&tree) {
            let module = match &reference.module {
                Ok(module) if reference.assumed => format!("~{module}"),
                Ok(module) => module.clone(),
                Err(reason) => format!("?{reason}"),
            };
            let role = match &reference.role {
                Role::Config(path) => format!("config:{}", path.join(".")),
                role => format!("{role:?}").to_lowercase(),
            };
            let site = reference.site.map_or_else(
                || "-".to_owned(),
                |(line, column)| format!("{line}:{column}"),
            );
            println!(
                "{file}\t{}\t{}\t{role}\t{module}\t{site}",
                reference.line, reference.column
            );
        }
    }
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
