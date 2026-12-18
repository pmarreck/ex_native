//! Compares ExNative's alias resolution with the references pinned Elixir's
//! compiler traced (tests/parser/alias_oracle.exs).
//!
//!   alias-compare --oracle FILE [--matching FILE] [--write-matching FILE]
//!                 [--list] [--no-assumptions] NAME=DIR...
//!
//! With --no-assumptions a traced site after use must be confirmed by
//! expansion, even when its spelling already gives the right module.
//!
//! For each compiled file it parses the same top-level forms and resolves
//! their aliases. It fails when a reference resolves to a module other than
//! the one the compiler traced at that position, or when a file listed in
//! --matching no longer matches. A resolution that rests on the assumption
//! that a `use` set up no alias is counted apart: confirmed, or failed where
//! the `use` did set one up. A file matches when every traced reference is
//! resolved to the traced module without a failed assumption, and every
//! resolved reference outside typespecs was traced. A reference the resolver
//! leaves unresolved, a traced reference it does not report, a failed
//! assumption and a resolved one the compiler did not trace (code it never
//! expanded, such as a function defined in an untaken compile-time branch,
//! or a typespec, whose aliases it does not trace) are counted, never failed.
//! References in template sigils (`~H`, `~L`, `~E`) are read from the code
//! the templates hold; one the compiler did not trace is counted apart, as
//! it traces `{...}` code without columns, and so is a traced reference
//! inside a template that the resolver does not report.
//!
//! It also checks the roles the compiler can confirm: an alias the resolver
//! calls the module of a remote call must be among the modules called at that
//! call (the compiler traces remote calls at the called name), and the module
//! of a struct among those expanded at its `%`. A role that names another
//! module fails; one at a site the compiler did not trace is counted. So
//! does a definition: the module a `defmodule`, `defprotocol` or `defimpl`
//! defines must be among those the compiler defined at its line; one at a
//! line where it defined none, and a module it defined there that no
//! definition names (one a macro defines, say), are counted.
//! `--list` prints each such difference.

use exnative_syntax::aliases::{Reference, Role, references};
use exnative_syntax::parse::{Options, string_to_quoted};
use exnative_syntax::term::Term;
use std::collections::{BTreeMap, BTreeSet};
use std::process::ExitCode;

#[derive(Default)]
struct Record {
    /// The top-level forms compiled, or `None` for the whole file.
    indices: Option<Vec<usize>>,
    traced: BTreeMap<(usize, usize), BTreeSet<String>>,
    /// Traced remote calls and struct expansions, by kind and site.
    sites: BTreeMap<(&'static str, usize, usize), BTreeSet<String>>,
    /// The modules the compiler defined, by the line of their definition.
    definitions: BTreeMap<usize, BTreeSet<String>>,
}

#[derive(Default)]
struct Totals {
    files: usize,
    matching: usize,
    unparsed: usize,
    references: usize,
    resolved: usize,
    assumed: usize,
    wrong: usize,
    assumption_failed: usize,
    unresolved: BTreeMap<&'static str, usize>,
    missing: usize,
    missing_in_templates: usize,
    untraced: usize,
    untraced_typespecs: usize,
    untraced_templates: usize,
    roles_confirmed: usize,
    roles_wrong: usize,
    roles_untraced: usize,
    definitions_confirmed: usize,
    definitions_wrong: usize,
    definitions_untraced: usize,
    definitions_missing: usize,
}

fn read_oracle(path: &str) -> Result<BTreeMap<String, Record>, String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
    let mut records: BTreeMap<String, Record> = BTreeMap::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        match fields.as_slice() {
            ["compiled", file, "*"] => {
                records.entry((*file).to_owned()).or_default().indices = None
            }
            ["compiled", file, indices] => {
                records.entry((*file).to_owned()).or_default().indices = Some(
                    indices
                        .split(',')
                        .map(|index| index.parse().map_err(|_| format!("bad index in {line}")))
                        .collect::<Result<_, _>>()?,
                );
            }
            ["alias", file, line_number, column, module] => {
                let number =
                    |text: &str| text.parse().map_err(|_| format!("bad position in {line}"));
                records
                    .entry((*file).to_owned())
                    .or_default()
                    .traced
                    .entry((number(line_number)?, number(column)?))
                    .or_default()
                    .insert((*module).to_owned());
            }
            [
                kind @ ("call" | "struct"),
                file,
                line_number,
                column,
                module,
            ] => {
                let number =
                    |text: &str| text.parse().map_err(|_| format!("bad position in {line}"));
                let kind = if *kind == "call" { "call" } else { "struct" };
                records
                    .entry((*file).to_owned())
                    .or_default()
                    .sites
                    .entry((kind, number(line_number)?, number(column)?))
                    .or_default()
                    .insert((*module).to_owned());
            }
            ["module", file, line_number, _, module] => {
                let line_number = line_number
                    .parse()
                    .map_err(|_| format!("bad line in {line}"))?;
                records
                    .entry((*file).to_owned())
                    .or_default()
                    .definitions
                    .entry(line_number)
                    .or_default()
                    .insert((*module).to_owned());
            }
            ["skipped", ..] => {}
            _ => return Err(format!("unexpected oracle line: {line}")),
        }
    }
    Ok(records)
}

fn source(corpora: &BTreeMap<String, String>, file: &str) -> Result<String, String> {
    let (name, relative) = file
        .split_once('/')
        .ok_or_else(|| format!("no corpus in {file}"))?;
    let dir = corpora
        .get(name)
        .ok_or_else(|| format!("no directory given for {name}"))?;
    let path = format!("{dir}/{relative}");
    std::fs::read_to_string(&path).map_err(|error| format!("{path}: {error}"))
}

/// The selected top-level forms of `tree`, as one block (all of it for `None`).
fn selected(tree: Term, indices: Option<&[usize]>) -> Term {
    let Some(indices) = indices else { return tree };
    let forms = match tree {
        Term::Tuple(mut parts) if parts.len() == 3 && parts[0] == Term::atom("__block__") => {
            match parts.pop() {
                Some(Term::List { items, .. }) => items,
                _ => Vec::new(),
            }
        }
        form => vec![form],
    };
    let chosen = indices
        .iter()
        .filter_map(|&index| forms.get(index).cloned())
        .collect();
    Term::call(
        Term::atom("__block__"),
        Term::list(Vec::new()),
        Term::list(chosen),
    )
}

/// Template sigils, whose contents compile to code.
const TEMPLATES: &[&str] = &["sigil_H", "sigil_L", "sigil_E"];

/// The line ranges (inclusive, one line past a heredoc's last) of the
/// template sigils in `term`.
fn template_lines(term: &Term, out: &mut Vec<(usize, usize)>) {
    match term {
        Term::Tuple(parts) => {
            if parts.len() == 3
                && matches!(&parts[0], Term::Atom(name) if TEMPLATES.contains(&name.as_str()))
                && let Some(line) = meta_line(&parts[1])
            {
                out.push((line, line + newline_count(&parts[2]) + 1));
            }
            parts.iter().for_each(|part| template_lines(part, out));
        }
        Term::List { items, .. } => items.iter().for_each(|item| template_lines(item, out)),
        _ => {}
    }
}

fn meta_line(meta: &Term) -> Option<usize> {
    let Term::List { items, .. } = meta else {
        return None;
    };
    items.iter().find_map(|item| match item {
        Term::Tuple(pair) if pair.len() == 2 && pair[0] == Term::atom("line") => match &pair[1] {
            Term::Integer(exnative_syntax::term::Integer::Small(line)) => {
                usize::try_from(*line).ok()
            }
            _ => None,
        },
        _ => None,
    })
}

fn newline_count(term: &Term) -> usize {
    match term {
        Term::Binary(bytes) => bytes.iter().filter(|&&byte| byte == b'\n').count(),
        Term::Tuple(parts) => parts.iter().map(newline_count).sum(),
        Term::List { items, .. } => items.iter().map(newline_count).sum(),
        _ => 0,
    }
}

/// Checks the modules definitions name against those the compiler defined at
/// their lines; false when a definition names a module it did not define
/// there although it defined others.
fn check_definitions(
    file: &str,
    record: &Record,
    references: &[Reference],
    list: bool,
    totals: &mut Totals,
) -> bool {
    let mut defined: BTreeMap<usize, BTreeSet<&str>> = BTreeMap::new();
    for reference in references {
        if let (Role::Definition, Ok(module)) = (&reference.role, &reference.module) {
            defined.entry(reference.line).or_default().insert(module);
        }
    }
    let mut agrees = true;
    for (line, modules) in &defined {
        let Some(traced) = record.definitions.get(line) else {
            totals.definitions_untraced += modules.len();
            continue;
        };
        for module in modules {
            if traced.contains(*module) {
                totals.definitions_confirmed += 1;
            } else {
                totals.definitions_wrong += 1;
                agrees = false;
                println!("WRONG DEFINITION {file}:{line}: {module}, traced {traced:?}");
            }
        }
    }
    for (line, traced) in &record.definitions {
        for module in traced {
            if !defined
                .get(line)
                .is_some_and(|names| names.contains(module.as_str()))
            {
                totals.definitions_missing += 1;
                if list {
                    println!("UNDEFINED {file}:{line}: the compiler defined {module}");
                }
            }
        }
    }
    agrees
}

/// Checks a Call or Struct role against the sites the compiler traced;
/// false when the site names other modules.
fn check_role(file: &str, record: &Record, reference: &Reference, totals: &mut Totals) -> bool {
    let kind = match reference.role {
        Role::Call => "call",
        Role::Struct => "struct",
        _ => return true,
    };
    // A remote type in a typespec is not a call, and is not traced.
    let (Some((line, column)), Ok(module), false) =
        (reference.site, &reference.module, reference.typespec)
    else {
        return true;
    };
    match record.sites.get(&(kind, line, column)) {
        Some(modules) if modules.contains(module) => totals.roles_confirmed += 1,
        Some(modules) => {
            totals.roles_wrong += 1;
            println!(
                "WRONG ROLE {file}:{}:{}: {kind} of {module} at {line}:{column}, traced {modules:?}",
                reference.line, reference.column
            );
            return false;
        }
        None => totals.roles_untraced += 1,
    }
    true
}

fn compare(file: &str, record: &Record, text: &str, list: bool, totals: &mut Totals) -> bool {
    let options = Options {
        columns: true,
        token_metadata: false,
    };
    let Ok(tree) = string_to_quoted(text, file, options) else {
        totals.unparsed += 1;
        return false;
    };
    let mut templates = Vec::new();
    template_lines(&tree, &mut templates);
    let in_template = |line: usize| {
        templates
            .iter()
            .any(|&(first, last)| first <= line && line <= last)
    };
    let mut resolved = BTreeMap::new();
    let forms = selected(tree, record.indices.as_deref());
    let mut all = references(&forms);
    // Keep testing the syntax walker directly everywhere it can resolve
    // the module. After use, replay the caller's environment with the Rust
    // expander. Unsupported files retain their visible assumptions.
    if all.iter().any(|r| r.assumed)
        && let Ok(expanded) = exnative_expander::expand_file(&forms, file)
    {
        for reference in all.iter_mut().filter(|r| r.assumed) {
            expanded.resolve_aliases(std::slice::from_mut(reference));
        }
    }
    let mut matching = check_definitions(file, record, &all, list, totals);
    for reference in all {
        if reference.role.traced() {
            resolved.insert((reference.line, reference.column), reference);
        }
    }
    for (position, modules) in &record.traced {
        totals.references += 1;
        let found = resolved.get(position);
        match found.map(|reference| (&reference.module, reference.assumed)) {
            Some((Ok(module), assumed)) if modules.len() == 1 && modules.contains(module) => {
                totals.resolved += 1;
                totals.assumed += usize::from(assumed);
                if list && assumed {
                    println!(
                        "ASSUMED {file}:{}:{}: {module} after use",
                        position.0, position.1
                    );
                }
            }
            Some((Ok(module), true)) => {
                totals.assumption_failed += 1;
                matching = false;
                if list {
                    println!(
                        "ASSUMPTION {file}:{}:{}: resolved {module} after `use`, traced {modules:?}",
                        position.0, position.1
                    );
                }
            }
            Some((Ok(module), false)) => {
                totals.wrong += 1;
                matching = false;
                println!(
                    "WRONG {file}:{}:{}: resolved {module}, traced {modules:?}",
                    position.0, position.1
                );
            }
            Some((Err(reason), _)) => {
                *totals.unresolved.entry(reason).or_default() += 1;
                matching = false;
                if list {
                    println!(
                        "UNRESOLVED {file}:{}:{}: {reason} (traced {modules:?})",
                        position.0, position.1
                    );
                }
            }
            None if in_template(position.0) => {
                totals.missing_in_templates += 1;
                matching = false;
                if list {
                    println!(
                        "TEMPLATE {file}:{}:{}: traced {modules:?}",
                        position.0, position.1
                    );
                }
            }
            None => {
                totals.missing += 1;
                matching = false;
                if list {
                    println!(
                        "MISSING {file}:{}:{}: traced {modules:?}",
                        position.0, position.1
                    );
                }
            }
        }
    }
    for reference in resolved.values() {
        if !check_role(file, record, reference, totals) {
            matching = false;
        }
    }
    for (position, reference) in &resolved {
        if record.traced.contains_key(position) {
            continue;
        }
        if reference.typespec {
            totals.untraced_typespecs += 1;
            continue;
        }
        if reference.template {
            totals.untraced_templates += 1;
            continue;
        }
        totals.untraced += 1;
        matching = false;
        if list {
            let module = &reference.module;
            println!("UNTRACED {file}:{}:{}: {module:?}", position.0, position.1);
        }
    }
    matching
}

fn run() -> Result<bool, String> {
    let mut args = std::env::args().skip(1);
    let mut require_proof = false;
    let (mut oracle, mut matching_path, mut write_matching, mut list) = (None, None, None, false);
    let mut corpora = BTreeMap::new();
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--oracle" => oracle = Some(value()?),
            "--matching" => matching_path = Some(value()?),
            "--write-matching" => write_matching = Some(value()?),
            "--list" => list = true,
            "--no-assumptions" => require_proof = true,
            _ => {
                let (name, dir) = arg
                    .split_once('=')
                    .ok_or_else(|| format!("expected NAME=DIR, got {arg}"))?;
                corpora.insert(name.to_owned(), dir.to_owned());
            }
        }
    }
    let records = read_oracle(&oracle.ok_or("--oracle is required")?)?;
    let mut totals = Totals::default();
    let mut matching = BTreeSet::new();
    for (file, record) in &records {
        totals.files += 1;
        if compare(file, record, &source(&corpora, file)?, list, &mut totals) {
            totals.matching += 1;
            matching.insert(file.clone());
        }
    }
    let mut ok = totals.wrong == 0 && totals.roles_wrong == 0 && totals.definitions_wrong == 0;
    if require_proof && (totals.assumed != 0 || totals.assumption_failed != 0) {
        eprintln!("alias-compare: unconfirmed alias resolution after use, pass --list for sites");
        ok = false;
    }
    if let Some(path) = matching_path {
        let expected =
            std::fs::read_to_string(&path).map_err(|error| format!("{path}: {error}"))?;
        for file in expected.lines().filter(|line| !line.is_empty()) {
            if !matching.contains(file) {
                println!("REGRESSED {file}");
                ok = false;
            }
        }
    }
    if let Some(path) = write_matching {
        let text: String = matching.iter().map(|file| format!("{file}\n")).collect();
        std::fs::write(&path, text).map_err(|error| format!("{path}: {error}"))?;
    }
    let unresolved: usize = totals.unresolved.values().sum();
    println!(
        "{} files: {} match, {} unparsed; {} traced references: {} resolved ({} assuming `use` set up no alias), {} wrong, {} where `use` set up an alias, {unresolved} unresolved, {} missing ({} more in templates); untraced: {} in code, {} in typespecs, {} in templates",
        totals.files,
        totals.matching,
        totals.unparsed,
        totals.references,
        totals.resolved,
        totals.assumed,
        totals.wrong,
        totals.assumption_failed,
        totals.missing,
        totals.missing_in_templates,
        totals.untraced,
        totals.untraced_typespecs,
        totals.untraced_templates
    );
    println!(
        "roles: {} calls and structs confirmed by traced sites, {} naming another module, {} at untraced sites",
        totals.roles_confirmed, totals.roles_wrong, totals.roles_untraced
    );
    println!(
        "definitions: {} confirmed by the modules the compiler defined, {} naming another module, {} at lines it defined none, {} modules it defined that no definition names",
        totals.definitions_confirmed,
        totals.definitions_wrong,
        totals.definitions_untraced,
        totals.definitions_missing
    );
    for (reason, count) in &totals.unresolved {
        println!("unresolved {count:5} {reason}");
    }
    Ok(ok)
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("alias-compare: {error}");
            ExitCode::from(2)
        }
    }
}
