//! Resolve header requests within the selected application graph. Never
//! search the host code path, a build directory or a sibling dependency.
use super::{Graph, utf8};
use exnative_syntax::erlang::{Module, module_at};
use std::{
    collections::BTreeMap,
    fs,
    io::ErrorKind,
    path::{Component, Path, PathBuf},
};

// Reject escapes and links before descending into each directory. Erlang
// sources commonly use "../include" to reach their application's headers.
fn candidate(root: &Path, dir: &Path, name: &Path) -> Result<Option<PathBuf>, String> {
    let mut path = dir.to_owned();
    let outside = || format!("Erlang header outside application: {}", name.display());
    for part in name.components() {
        match part {
            Component::CurDir => continue,
            Component::ParentDir if path != root => {
                path.pop();
                continue;
            }
            Component::Normal(part) => path.push(part),
            _ => return Err(outside()),
        }
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_symlink() => {
                return Err(format!("unsupported Erlang header link {}", path.display()));
            }
            Ok(_) => (),
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        }
    }
    if !path.is_file() {
        return Err(format!("expected regular Erlang header {}", path.display()));
    }
    Ok(Some(path))
}

pub(super) fn parse(graph: &Graph, app: &str, source: &Path, text: &str) -> Result<Module, String> {
    let mut owners = BTreeMap::new();
    // Mix passes application-relative source names to the Erlang compiler.
    // Keep the canonical path for resolving headers, outside the quoted data.
    let relative = source
        .strip_prefix(&graph.paths[app])
        .map_err(|e| e.to_string())?;
    module_at(
        text,
        Some(utf8(relative)?),
        Some(env!("EXN_OTP_RELEASE")),
        |parent, name, library| {
            let (owner, from) = match parent {
                None => (app, source),
                Some(id) => (owners[id], Path::new(id)),
            };
            let mut path = Path::new(name);
            if path.is_absolute() || path.extension().is_none_or(|ext| ext != "hrl") {
                return Err(format!("expected relative Erlang .hrl path: {name}"));
            }
            let mut target = owner;
            let found = if library {
                let (package, rest) = name
                    .split_once('/')
                    .ok_or_else(|| format!("missing Erlang application name: {name}"))?;
                target = graph.header_apps[owner]
                    .get(package)
                    .ok_or_else(|| format!("unknown Erlang header application {package}"))?;
                let root = &graph.paths[target];
                path = Path::new(rest);
                candidate(root, root, path)?
            } else {
                let root = &graph.paths[owner];
                let dir = from.parent().ok_or("missing Erlang source directory")?;
                let mut found = candidate(root, dir, path)?;
                if found.is_none() && !path.components().any(|part| part == Component::ParentDir) {
                    found = candidate(root, root, path)?;
                    if found.is_none() {
                        found = candidate(root, root, &Path::new("include").join(path))?;
                    }
                }
                found
            };
            let file = found.ok_or_else(|| format!("missing Erlang header {name}"))?;
            let contents =
                fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            let id = utf8(&file)?.to_owned();
            owners.insert(id.clone(), target);
            Ok((id, contents))
        },
    )
}
