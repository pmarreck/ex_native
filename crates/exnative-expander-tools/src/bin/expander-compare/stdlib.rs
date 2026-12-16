//! ExNative's own standard library (frontend/stdlib) against its recorded
//! expansion, recordings/stdlib.etf: each module, recorded with the file
//! the frontend compiled it from, `frontend/stdlib/...`, expands from that
//! file as a program does, with no warning, since the frontend refuses a
//! library module whose compilation has a diagnostic. Every source file of
//! the library must have a recording, and every recording its file.

use std::collections::BTreeMap;
use std::path::Path;

use exnative_syntax::term::Term;

use crate::modules::{Kind, compare_source};
use crate::{Args, Tally, read_recording};

/// Where the recordings name the library's files.
const PREFIX: &str = "frontend/stdlib/";

pub fn compare(args: &Args, source: &Path, tally: &mut Tally) {
    let recorded = match read_recording(&args.recordings.join("stdlib.etf")) {
        Ok(recorded) => recorded,
        Err(message) => {
            println!("FAILED the standard library: {message}");
            tally.failures += 1;
            return;
        }
    };
    let mut files: BTreeMap<String, Vec<(String, Term)>> = BTreeMap::new();
    for (module, payload) in recorded {
        match recorded_file(&payload) {
            Some(file) => files.entry(file).or_default().push((module, payload)),
            None => {
                println!("FAILED the standard library's {module}: its recording names no file");
                tally.failures += 1;
            }
        }
    }
    let mut sources = Vec::new();
    if let Err(error) = collect_sources(source, "", &mut sources) {
        println!("FAILED cannot read the standard library's source: {error}");
        tally.failures += 1;
        return;
    }
    for file in &sources {
        if !files.contains_key(&format!("{PREFIX}{file}")) {
            println!(
                "FAILED {PREFIX}{file}: a source of the standard library that no recording holds"
            );
            tally.failures += 1;
        }
    }
    for (program, recorded) in &files {
        let Some(relative) = program.strip_prefix(PREFIX) else {
            println!("FAILED {program}: recorded for the standard library outside {PREFIX}");
            tally.failures += 1;
            continue;
        };
        let text = match std::fs::read_to_string(source.join(relative)) {
            Ok(text) => text,
            Err(error) => {
                println!("FAILED {program}: cannot read its source: {error}");
                tally.failures += 1;
                continue;
            }
        };
        compare_source(args, program, &text, recorded, Kind::Library, tally);
    }
}

/// The `file` of a payload's info, `{:elixir_v1, info, specs}`.
pub(super) fn recorded_file(payload: &Term) -> Option<String> {
    let Term::Tuple(parts) = payload else {
        return None;
    };
    let Some(Term::Map(info)) = parts.get(1) else {
        return None;
    };
    info.iter().find_map(|(key, value)| match (key, value) {
        (Term::Atom(key), Term::Binary(file)) if key == "file" => {
            String::from_utf8(file.clone()).ok()
        }
        _ => None,
    })
}

/// The `.ex` files under `dir`, as paths relative to it, sorted.
fn collect_sources(dir: &Path, relative: &str, into: &mut Vec<String>) -> std::io::Result<()> {
    let mut entries: Vec<_> = std::fs::read_dir(dir.join(relative))?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    entries.sort();
    for name in entries {
        let path = if relative.is_empty() {
            name.clone()
        } else {
            format!("{relative}/{name}")
        };
        if dir.join(&path).is_dir() {
            collect_sources(dir, &path, into)?;
        } else if name.ends_with(".ex") {
            into.push(path);
        }
    }
    Ok(())
}

/// Compile from the source directory alone. The recording is used only
/// for the independent comparison of each file's original module.
pub fn compile(args: &Args, source: &Path) -> Result<exnative_expander::library::Library, String> {
    use exnative_expander::state::Loader;
    use std::rc::Rc;

    let mut names = Vec::new();
    collect_sources(source, "", &mut names).map_err(|error| error.to_string())?;
    if names.is_empty() {
        return Err("no library sources".into());
    }
    let sources: BTreeMap<_, _> = names
        .into_iter()
        .map(|name| (format!("{PREFIX}{name}"), source.join(name)))
        .collect();
    let files = sources.keys().cloned().collect::<Vec<_>>();
    let required = crate::modules::loader(args);
    let loader = Loader(Rc::new(move |path| match sources.get(path) {
        Some(file) => std::fs::read_to_string(file).ok(),
        None => (required.0)(path),
    }));
    exnative_expander::library::Library::compile(&files, loader).map_err(|stop| format!("{stop:?}"))
}
