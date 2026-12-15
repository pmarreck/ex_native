//! The lists the checks require: the cases or modules that do as Elixir
//! does, one per line, sorted, which a check's findings must be exactly.

use std::path::Path;

/// Requires `found`, sorted, to be exactly the lines of `list`, and writes
/// it to `write`; the number of failures.
pub fn check(found: &[String], list: Option<&Path>, write: Option<&Path>, what: &str) -> usize {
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
