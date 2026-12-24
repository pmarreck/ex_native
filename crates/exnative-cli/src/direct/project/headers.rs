//! Resolve header requests within the selected application graph or the
//! pinned OTP standard library headers embedded at compiler build time.
//! Never search the host code path, a build directory or a sibling dependency.
use super::{Graph, Term, utf8};
use exnative_expander::state::Loader;
use exnative_syntax::erlang::{Module, module_at};
use std::{
    collections::BTreeMap,
    fs,
    io::ErrorKind,
    path::{Component, Path, PathBuf},
    rc::Rc,
};

include!(concat!(env!("EXN_OTP_HEADERS"), "/headers.rs"));

#[derive(Clone)]
enum Owner<'a> {
    App(&'a str),
    Otp(String),
}

fn normalize_otp_subpath(rest: &str) -> Result<String, String> {
    let mut parts = Vec::new();
    for part in Path::new(rest).components() {
        match part {
            Component::CurDir => continue,
            Component::Normal(seg) => {
                let text = seg
                    .to_str()
                    .ok_or_else(|| format!("expected UTF-8 Erlang header path: {rest}"))?;
                parts.push(text);
            }
            _ => return Err(format!("Erlang header outside application: {rest}")),
        }
    }
    Ok(parts.join("/"))
}

/// Allow compile-time `File.read!/1` (e.g. `@external_resource` READMEs)
/// and `Record.extract/2` (`otp_lib:` embedded OTP 28 headers) only for
/// UTF-8 text files inside the project root, its loaded deps, or embedded OTP.
pub(super) fn project_resource_loader(
    root: &Path,
    dep_paths: &BTreeMap<String, PathBuf>,
) -> Loader {
    let mut allowed: Vec<PathBuf> = Vec::with_capacity(dep_paths.len() + 1);
    if let Ok(canon) = fs::canonicalize(root) {
        allowed.push(canon);
    }
    for dir in dep_paths.values() {
        if let Ok(canon) = fs::canonicalize(dir)
            && !allowed.contains(&canon)
        {
            allowed.push(canon);
        }
    }
    let root_dir = root.to_path_buf();
    Loader(Rc::new(move |requested| {
        if let Some(lib_path) = requested.strip_prefix("otp_lib:") {
            let (app, rest) = lib_path.split_once('/')?;
            return otp_header(app, rest).ok().flatten().map(|(_, text)| text);
        }
        let candidate = Path::new(requested);
        let full = if candidate.is_absolute() {
            candidate.to_path_buf()
        } else {
            root_dir.join(candidate)
        };
        let canon = fs::canonicalize(&full).ok()?;
        if !allowed.iter().any(|base| canon.starts_with(base)) {
            return None;
        }
        fs::read_to_string(&canon).ok()
    }))
}

fn otp_header(app: &str, rest: &str) -> Result<Option<(String, String)>, String> {
    let prefix = format!("{app}/");
    if !OTP_HEADERS
        .iter()
        .any(|(path, _)| path.starts_with(&prefix))
    {
        return Ok(None);
    }
    let normalized = normalize_otp_subpath(rest)?;
    let key = format!("{app}/{normalized}");
    if let Some((_, contents)) = OTP_HEADERS.iter().find(|(path, _)| *path == key) {
        return Ok(Some((format!("otp:{key}"), (*contents).to_owned())));
    }
    Err(format!("missing Erlang header {app}/{rest}"))
}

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
    let mut owners: BTreeMap<String, Owner<'_>> = BTreeMap::new();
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
                None => (Owner::App(app), Some(source)),
                Some(id) => (
                    owners[id].clone(),
                    (!id.starts_with("otp:")).then(|| Path::new(id)),
                ),
            };
            let path = Path::new(name);
            if path.is_absolute() || path.extension().is_none_or(|ext| ext != "hrl") {
                return Err(format!("expected relative Erlang .hrl path: {name}"));
            }
            if library {
                let (package, rest) = name
                    .split_once('/')
                    .ok_or_else(|| format!("missing Erlang application name: {name}"))?;
                if let Owner::App(owner_app) = owner
                    && let Some(target) = graph.header_apps[owner_app].get(package)
                {
                    let root = &graph.paths[target];
                    let found = candidate(root, root, Path::new(rest))?;
                    let file = found.ok_or_else(|| format!("missing Erlang header {name}"))?;
                    let contents = fs::read_to_string(&file)
                        .map_err(|e| format!("{}: {e}", file.display()))?;
                    let id = utf8(&file)?.to_owned();
                    owners.insert(id.clone(), Owner::App(target));
                    return Ok((id, contents));
                }
                if let Some((id, contents)) = otp_header(package, rest)? {
                    owners.insert(id.clone(), Owner::Otp(package.to_owned()));
                    return Ok((id, contents));
                }
                return Err(format!("unknown Erlang header application {package}"));
            }
            match owner {
                Owner::Otp(otp_app) => {
                    let rest = format!("include/{name}");
                    let (id, contents) = otp_header(&otp_app, &rest)?
                        .ok_or_else(|| format!("missing Erlang header {name}"))?;
                    owners.insert(id.clone(), Owner::Otp(otp_app));
                    Ok((id, contents))
                }
                Owner::App(owner_app) => {
                    let root = &graph.paths[owner_app];
                    let dir = from
                        .and_then(Path::parent)
                        .ok_or("missing Erlang source directory")?;
                    let mut found = candidate(root, dir, path)?;
                    if found.is_none()
                        && !path.components().any(|part| part == Component::ParentDir)
                    {
                        found = candidate(root, root, path)?;
                        if found.is_none() {
                            found = candidate(root, root, &Path::new("include").join(path))?;
                        }
                    }
                    let file = found.ok_or_else(|| format!("missing Erlang header {name}"))?;
                    let contents = fs::read_to_string(&file)
                        .map_err(|e| format!("{}: {e}", file.display()))?;
                    let id = utf8(&file)?.to_owned();
                    owners.insert(id.clone(), Owner::App(owner_app));
                    Ok((id, contents))
                }
            }
        },
    )
}

fn is_reserved_for_erlang_lowering(name: &str) -> bool {
    matches!(
        name,
        "def" | "defp" | "@" | "if" | "and" | "or" | "not" | "in" | "div" | "rem" | "when"
    )
}

fn prepend_kernel_except(forms: &mut Term, except: Vec<(String, usize)>) {
    if except.is_empty() {
        return;
    }
    let Term::Tuple(parts) = forms else {
        return;
    };
    let [_, _, Term::List { items: args, .. }] = parts.as_mut_slice() else {
        return;
    };
    let [_, Term::List { items: kw, .. }] = args.as_mut_slice() else {
        return;
    };
    let Some(Term::Tuple(do_pair)) = kw.first_mut() else {
        return;
    };
    let [_, Term::Tuple(block)] = do_pair.as_mut_slice() else {
        return;
    };
    let [_, meta, Term::List { items: stmts, .. }] = block.as_mut_slice() else {
        return;
    };
    let pairs = except
        .into_iter()
        .map(|(name, arity)| Term::Tuple(vec![Term::Atom(name), Term::int(arity as i64)]))
        .collect();
    let import = Term::call(
        Term::atom("import"),
        meta.clone(),
        Term::list(vec![
            Term::atom("Elixir.Kernel"),
            Term::keywords(vec![
                ("except", Term::list(pairs)),
                ("warn", Term::atom("false")),
            ]),
        ]),
    );
    stmts.insert(0, import);
}

pub(super) fn erlang_module(
    path: &Path,
    file: &str,
    text: &str,
    graph: &Graph,
    app: &str,
) -> Result<Module, String> {
    use exnative_expander::kernel::{KERNEL_FUNCTIONS, KERNEL_MACROS, SPECIAL_FORMS, contains};
    let mut module = parse(graph, app, path, text).map_err(|e| format!("{file}:{e}"))?;
    if path.file_stem().and_then(|s| s.to_str()) != Some(module.name.as_str()) {
        return Err(format!("{file}: Erlang module must match its filename"));
    }
    let mut except = Vec::new();
    for (name, arity) in &module.definitions {
        if SPECIAL_FORMS.iter().any(|(special, _)| *special == name)
            || is_reserved_for_erlang_lowering(name)
        {
            return Err(format!(
                "{file}: Erlang function {name}/{arity} conflicts with an Elixir import or special form"
            ));
        }
        if contains(KERNEL_MACROS, name, *arity) || contains(KERNEL_FUNCTIONS, name, *arity) {
            except.push((name.clone(), *arity));
        }
    }
    prepend_kernel_except(&mut module.forms, except);
    Ok(module)
}

#[test]
fn embedded_otp_headers_resolve_and_reject_unknown_or_escaping_paths() {
    let (id, logger) = otp_header("kernel", "include/logger.hrl").unwrap().unwrap();
    assert_eq!(id, "otp:kernel/include/logger.hrl");
    assert!(logger.contains("LOG_ERROR"));

    let (_, pk) = otp_header("public_key", "include/public_key.hrl")
        .unwrap()
        .unwrap();
    assert!(pk.contains("OTPCertificate"));

    assert!(otp_header("absent", "include/other.hrl").unwrap().is_none());
    assert!(
        otp_header("kernel", "include/missing.hrl")
            .unwrap_err()
            .contains("missing Erlang header")
    );
    assert!(
        otp_header("kernel", "include/../../outside.hrl")
            .unwrap_err()
            .contains("outside application")
    );
}
