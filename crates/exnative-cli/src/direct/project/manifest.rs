//! Read only literal Mix.Project definitions. Never silently discard an
//! executable form, a dependency option, or an unrecognized project setting.
use super::super::{Diagnostic, Term, atom, get, list, parse, triple, tuple};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

pub(super) struct Manifest {
    pub app: String,
    pub paths: Vec<PathBuf>,
    pub deps: Vec<(String, PathBuf)>,
}

fn call<'a>(term: &'a Term, expected: &str) -> Option<&'a [Term]> {
    let (name, _, args) = triple(term)?;
    if atom(name)? != expected {
        return None;
    }
    list(args)
}

fn keywords(term: &Term, keys: &[&str]) -> Option<()> {
    let mut seen = BTreeSet::new();
    for item in list(term)? {
        let [key, _] = tuple(item) else { return None };
        let name = atom(key)?;
        if !keys.contains(&name) || !seen.insert(name) {
            return None;
        }
    }
    Some(())
}

fn string(term: &Term) -> Option<&str> {
    let Term::Binary(bytes) = term else {
        return None;
    };
    std::str::from_utf8(bytes).ok().filter(|s| !s.is_empty())
}

fn path(term: &Term) -> Option<PathBuf> {
    let path = PathBuf::from(string(term)?);
    path.is_relative().then_some(path)
}

fn literal(forms: &Term) -> Option<Manifest> {
    let [name, body] = call(forms, "defmodule")? else {
        return None;
    };
    if !call(name, "__aliases__")?
        .iter()
        .all(|name| atom(name).is_some())
    {
        return None;
    }
    keywords(body, &["do"])?;
    let [using, def] = call(get(body, "do")?, "__block__")? else {
        return None;
    };
    let [module] = call(using, "use")? else {
        return None;
    };
    let [mix, project] = call(module, "__aliases__")? else {
        return None;
    };
    if atom(mix)? != "Mix" || atom(project)? != "Project" {
        return None;
    }
    let [head, opts] = call(def, "def")? else {
        return None;
    };
    let (method, _, args) = triple(head)?;
    if atom(method)? != "project" || !(atom(args) == Some("nil") || list(args) == Some(&[])) {
        return None;
    }
    keywords(opts, &["do"])?;
    let project = get(opts, "do")?;
    keywords(project, &["app", "version", "deps", "elixirc_paths"])?;
    let app = atom(get(project, "app")?)?.to_owned();
    string(get(project, "version")?)?;
    let paths = match get(project, "elixirc_paths") {
        None => vec![PathBuf::from("lib")],
        Some(paths) => list(paths)?.iter().map(path).collect::<Option<Vec<_>>>()?,
    };
    let mut deps = vec![];
    if let Some(entries) = get(project, "deps") {
        for entry in list(entries)? {
            let [dep, opts] = tuple(entry) else {
                return None;
            };
            keywords(opts, &["path"])?;
            deps.push((atom(dep)?.to_owned(), path(get(opts, "path")?)?));
        }
    }
    Some(Manifest { app, paths, deps })
}

pub(super) fn read(root: &Path, warnings: &mut Vec<Diagnostic>) -> Result<Manifest, String> {
    let file = root.join("mix.exs");
    let file = file.to_str().ok_or("project path must be UTF-8")?;
    let text = fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
    let (forms, diagnostics) = parse(file, &text)?;
    warnings.extend(diagnostics);
    literal(&forms).ok_or_else(|| format!("{file}: unsupported Mix project definition"))
}
