//! Joins each program's alias fact table with the remote calls and structs
//! of its exchange packet, by where each was written (`aliases/join.rs`),
//! and fails on any conflict, on any file of a program it cannot read or
//! parse, and on any count below its recorded floor.
//!
//!   alias-join --rewrites ELIXIR_REWRITE_ERL [--lowering MODULE,ERLANG_MODULE,FUNCTION,ARITY]...
//!              [--root DIR]... [--at-least FILE] PROGRAM...
//!
//! Each PROGRAM is a directory holding `files.txt`, the exchange's file
//! table with one path a line, and `nodes.tsv`, one node a line: KIND
//! (`call` or `struct`), MODULE, NAME, ARITY, FILE (an index into the file
//! table), LINE, COLUMN and WRITTEN (`1` when the node has an end position),
//! tab-separated. Each `--lowering` names a call ExNative's own frontend
//! puts in place of a call of MODULE, and fails the run when no node uses
//! it. A relative path resolves against the first root holding
//! it. The floors file holds `NAME COUNT` lines for `programs`, `confirmed`,
//! `rewritten` and `generated`.

use exnative_syntax::aliases::Reference;
use exnative_syntax::aliases::join::{Kind, Node, join};
use exnative_syntax::aliases::rewrites::{Rewrite, Rewrites};
use exnative_syntax::aliases::table::{Table, file_references};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Default)]
struct Totals {
    programs: usize,
    files: usize,
    facts: usize,
    unresolved: usize,
    nodes: usize,
    confirmed: usize,
    rewritten: usize,
    generated: usize,
    without_fact: usize,
    conflicts: usize,
    facts_without_node: usize,
}

fn main() -> ExitCode {
    match run(std::env::args().skip(1).collect()) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(message) => {
            eprintln!("alias-join: {message}");
            ExitCode::from(2)
        }
    }
}

fn run(args: Vec<String>) -> Result<bool, String> {
    let (mut rewrites, mut roots, mut floors, mut programs) = (None, Vec::new(), None, Vec::new());
    let mut lowerings: Vec<Rewrite> = Vec::new();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--rewrites" => rewrites = Some(value()?),
            "--root" => roots.push(PathBuf::from(value()?)),
            "--at-least" => floors = Some(value()?),
            "--lowering" => lowerings.push(lowering(&value()?)?),
            _ if arg.starts_with("--") => return Err(format!("unknown option {arg}")),
            _ => programs.push(PathBuf::from(arg)),
        }
    }
    let rewrites = rewrites
        .ok_or("usage: alias-join --rewrites FILE [--root DIR]... [--at-least FILE] PROGRAM...")?;
    let mut rewrites = Rewrites::parse(&read(Path::new(&rewrites))?)?;
    for lowering in &lowerings {
        rewrites.add(lowering.clone());
    }
    let mut used: HashSet<Rewrite> = HashSet::new();
    if programs.is_empty() {
        return Err("no programs".into());
    }
    let mut cache: HashMap<PathBuf, Result<Vec<Reference>, String>> = HashMap::new();
    let mut totals = Totals::default();
    let mut ok = true;
    for program in &programs {
        let paths: Vec<String> = read(&program.join("files.txt"))?
            .lines()
            .map(str::to_owned)
            .collect();
        let nodes = nodes(&read(&program.join("nodes.tsv"))?, paths.len())
            .map_err(|error| format!("{}: {error}", program.display()))?;
        let mut table = Table {
            files: paths.clone(),
            ..Table::default()
        };
        for (file, path) in paths.iter().enumerate() {
            let resolved = resolve(path, &roots);
            let references = cache.entry(resolved.clone()).or_insert_with(|| {
                let source = read(&resolved)?;
                file_references(path, &source).map_err(|error| format!("{error:?}"))
            });
            match references {
                Ok(references) => table.add(file, references.clone()),
                Err(error) => table.failures.push((file, error.clone())),
            }
        }
        for (file, error) in &table.failures {
            println!(
                "UNREAD {} {}: {error}",
                program.display(),
                table.files[*file]
            );
            ok = false;
        }
        let report = join(&table, &nodes, &rewrites);
        for (node, facts) in &report.conflicts {
            println!(
                "CONFLICT {} {}:{}:{} {:?} {}.{}/{} written={} facts {facts:?}",
                program.display(),
                table.files[node.file],
                node.line,
                node.column,
                node.kind,
                node.module,
                node.name,
                node.arity,
                node.written
            );
            ok = false;
        }
        totals.programs += 1;
        totals.files += paths.len();
        totals.facts += table.fact_count();
        totals.unresolved += table.unresolved.len();
        totals.nodes += nodes.len();
        totals.confirmed += report.confirmed;
        totals.rewritten += report.rewritten;
        totals.generated += report.generated;
        totals.without_fact += report.without_fact;
        totals.conflicts += report.conflicts.len();
        totals.facts_without_node += report.facts_without_node;
        used.extend(report.rewrites_used);
    }
    for lowering in &lowerings {
        if !used.contains(lowering) {
            println!("UNUSED lowering {lowering:?}");
            ok = false;
        }
    }
    let t = &totals;
    println!(
        "programs {}, files {} ({} distinct), facts {} ({} unresolved), {} rewrites ({} used)",
        t.programs,
        t.files,
        cache.len(),
        t.facts,
        t.unresolved,
        rewrites.len(),
        used.len()
    );
    println!(
        "nodes {}: confirmed {}, rewritten {}, generated {}, without fact {}, conflicts {}; facts without node {}",
        t.nodes,
        t.confirmed,
        t.rewritten,
        t.generated,
        t.without_fact,
        t.conflicts,
        t.facts_without_node
    );
    if let Some(floors) = floors {
        ok &= check_floors(&read(Path::new(&floors))?, t)?;
    }
    Ok(ok)
}

/// `MODULE,ERLANG_MODULE,FUNCTION,ARITY`.
fn lowering(text: &str) -> Result<Rewrite, String> {
    let parts: Vec<&str> = text.split(',').collect();
    let [module, erl, function, arity] = parts[..] else {
        return Err(format!("bad lowering {text:?}"));
    };
    let arity = arity
        .parse()
        .map_err(|_| format!("bad lowering arity in {text:?}"))?;
    Ok((
        module.to_owned(),
        erl.to_owned(),
        function.to_owned(),
        arity,
    ))
}

fn check_floors(text: &str, totals: &Totals) -> Result<bool, String> {
    let mut ok = true;
    let mut seen = Vec::new();
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let (name, floor) = line
            .split_once(' ')
            .and_then(|(name, count)| Some((name, count.parse::<usize>().ok()?)))
            .ok_or_else(|| format!("floors: bad line {line:?}"))?;
        let count = match name {
            "programs" => totals.programs,
            "confirmed" => totals.confirmed,
            "rewritten" => totals.rewritten,
            "generated" => totals.generated,
            _ => return Err(format!("floors: unknown count {name}")),
        };
        if count < floor {
            println!("BELOW {name} {count} < {floor}");
            ok = false;
        }
        seen.push(name);
    }
    for name in ["programs", "confirmed", "rewritten", "generated"] {
        if !seen.contains(&name) {
            return Err(format!("floors: no floor for {name}"));
        }
    }
    Ok(ok)
}

fn nodes(text: &str, files: usize) -> Result<Vec<Node>, String> {
    text.lines()
        .map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            let [
                kind,
                module,
                name,
                arity,
                file,
                line_number,
                column,
                written,
            ] = fields[..]
            else {
                return Err(format!("bad node line {line:?}"));
            };
            let number = |text: &str| {
                text.parse::<usize>()
                    .map_err(|_| format!("bad number in {line:?}"))
            };
            let node = Node {
                kind: match kind {
                    "call" => Kind::Call,
                    "struct" => Kind::Struct,
                    _ => return Err(format!("bad kind in {line:?}")),
                },
                module: module.to_owned(),
                name: name.to_owned(),
                arity: number(arity)?,
                file: number(file)?,
                line: number(line_number)?,
                column: number(column)?,
                written: match written {
                    "1" => true,
                    "0" => false,
                    _ => return Err(format!("bad written flag in {line:?}")),
                },
            };
            if node.file >= files {
                return Err(format!("file index out of range in {line:?}"));
            }
            Ok(node)
        })
        .collect()
}

fn resolve(path: &str, roots: &[PathBuf]) -> PathBuf {
    let path = Path::new(path);
    if path.is_absolute() {
        return path.to_owned();
    }
    roots
        .iter()
        .map(|root| root.join(path))
        .find(|candidate| candidate.is_file())
        .unwrap_or_else(|| path.to_owned())
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
}
