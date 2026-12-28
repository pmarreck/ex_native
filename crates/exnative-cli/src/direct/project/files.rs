//! Project-scoped resources for compile-time File, Record and Path calls.
//! Enumerate only directories a project loader may read. No host cwd fallback.
use exnative_eval::{Evaluated, Host, Value, unsupported};
use exnative_expander::state::{ExtraHost, Loader};
use std::{
    collections::BTreeMap,
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    rc::Rc,
};

// Keep filename syntax and Unicode matching identical to the emitted runtime.
include!("../../runtime/wildcard_pattern.rs");

#[derive(Debug)]
struct Files {
    root: PathBuf,
    allowed: Vec<PathBuf>,
}

pub(super) fn project_resources(
    root: &Path,
    deps: &BTreeMap<String, PathBuf>,
) -> (Loader, ExtraHost) {
    let mut allowed = Vec::with_capacity(deps.len() + 1);
    for path in std::iter::once(root).chain(deps.values().map(PathBuf::as_path)) {
        if let Ok(path) = fs::canonicalize(path)
            && !allowed.contains(&path)
        {
            allowed.push(path);
        }
    }
    let files = Rc::new(Files {
        root: root.to_owned(),
        allowed,
    });
    let host = ExtraHost(files.clone());
    let loader = Loader(Rc::new(move |requested| {
        if let Some(lib_path) = requested.strip_prefix("otp_lib:") {
            let (app, rest) = lib_path.split_once('/')?;
            return super::headers::otp_header(app, rest)
                .ok()
                .flatten()
                .map(|(_, text)| text);
        }
        fs::read_to_string(files.resolve(Path::new(requested)).ok()??).ok()
    }));
    (loader, host)
}

impl Files {
    // A directory entry may be a dangling link. Elixir can list it,
    // but there is no target whose scope we can verify for a later read.
    fn resolved_match(&self, path: &Path) -> Evaluated<bool> {
        if self.resolve(path)?.is_some() {
            return Ok(true);
        }
        if let Some(parent) = path.parent()
            && let Some(dir) = self.resolve(parent)?
            && let Some(name) = path.file_name()
            && dir.join(name).is_symlink()
        {
            return unsupported("dangling symbolic link in compile-time wildcard");
        }
        Ok(false)
    }

    fn resolve(&self, path: &Path) -> Evaluated<Option<PathBuf>> {
        Ok(self.scoped_path(path)?.ok())
    }

    fn scoped_path(&self, path: &Path) -> Evaluated<Result<PathBuf, &'static str>> {
        let full = self.root.join(path);
        match fs::canonicalize(full) {
            Ok(real) if self.allowed.iter().any(|base| real.starts_with(base)) => Ok(Ok(real)),
            Ok(_) => unsupported("resource outside the project and its dependencies"),
            Err(err) if err.kind() == ErrorKind::NotFound => Ok(Err("enoent")),
            Err(err) if err.kind() == ErrorKind::NotADirectory => Ok(Err("enotdir")),
            Err(_) => unsupported("cannot resolve project resource"),
        }
    }

    fn read(&self, path: &str) -> Evaluated<Value> {
        let error = |reason| Value::tuple(vec![Value::atom("error"), Value::atom(reason)]);
        if path.is_empty() {
            return Ok(error("enoent"));
        }
        let path = match self.scoped_path(Path::new(path))? {
            Ok(path) => path,
            Err(reason) => return Ok(error(reason)),
        };
        if path.is_dir() {
            return Ok(error("eisdir"));
        }
        if !path.is_file() {
            return unsupported("compile-time File.read needs a regular project file");
        }
        match fs::read(path) {
            Ok(bytes) => Ok(Value::tuple(vec![Value::atom("ok"), Value::Binary(bytes)])),
            Err(e) if e.kind() == ErrorKind::PermissionDenied => Ok(error("eacces")),
            Err(_) => unsupported("cannot read project resource"),
        }
    }

    // @big_o {"function":"direct::project::files::Files::wildcard","id":"project_template_names","n":"directory entries and literal candidates visited","m":"maximum path length plus one","p":"pattern size plus one","work":"path matching and sorting excluding filesystem calls and root checks","model":"O(n*m*(p+log(n+1)))"}
    fn wildcard(&self, pattern: &str, dots: bool) -> Evaluated<Value> {
        // Resolve the whole literal prefix before enumerating anything.
        // In particular the ancestors of an absolute project path, and
        // the parent in ../dependency, need not themselves be readable.
        let prefix = if pattern.starts_with('/') { "/" } else { "" };
        let mut paths = vec![PathBuf::from(prefix)];
        let mut parts = pattern.split('/').peekable();
        let mut enumerated = false;
        while let Some(part) = parts.next() {
            if (part.is_empty() || part == ".") && parts.peek().is_some() {
                continue;
            }
            let component = compile_component(part)?;
            if let WildcardComponent::Literal(name) = &component {
                if enumerated && name == "." {
                    return unsupported("trailing dot after a compile-time wildcard");
                }
                for path in &mut paths {
                    path.push(name);
                }
                continue;
            }
            enumerated = true;
            let mut next = Vec::new();
            for dir in paths {
                let Some(real) = self.resolve(&dir)? else {
                    continue;
                };
                if !real.is_dir() {
                    continue;
                }
                let Ok(entries) = fs::read_dir(real) else {
                    return unsupported("cannot enumerate project resources");
                };
                for entry in entries {
                    let Some(name) = entry.ok().and_then(|e| e.file_name().into_string().ok())
                    else {
                        return unsupported("cannot read a UTF-8 project filename");
                    };
                    if (dots || !name.starts_with('.')) && component.matches(&name) {
                        let path = dir.join(name);
                        if self.resolved_match(&path)? {
                            next.push(path);
                        }
                    }
                }
            }
            paths = next;
        }
        // PathBuf orders components individually. Elixir compares whole
        // path strings, so "en-GB/..." precedes "en/...".
        let mut names = Vec::new();
        for path in paths {
            if self.resolved_match(&path)? {
                names.push(
                    path.to_string_lossy()
                        .replace(std::path::MAIN_SEPARATOR, "/"),
                );
            }
        }
        names.sort_unstable();
        Ok(Value::list(
            names
                .into_iter()
                .map(|name| Value::Binary(name.into_bytes()))
                .collect(),
        ))
    }
}

fn compile_component(part: &str) -> Evaluated<WildcardComponent> {
    let compiled = if part.is_empty() {
        Err(WildcardSyntax::Empty)
    } else {
        WildcardComponent::compile(part)
    };
    match compiled {
        Ok(WildcardComponent::Descendants) => unsupported("recursive compile-time wildcard"),
        Ok(component) => Ok(component),
        Err(WildcardSyntax::Empty) => unsupported("empty compile-time wildcard filename"),
        Err(WildcardSyntax::MissingDelimiter) => unsupported("unclosed wildcard alternatives"),
        Err(WildcardSyntax::NestedAlternatives { prefix, arms }) => unsupported(format!(
            "nested wildcard alternatives with {} prefix tokens and {} choices",
            prefix.len(),
            arms.len()
        )),
    }
}

impl Host for Files {
    fn call(&self, module: &str, function: &str, args: &[Value]) -> Option<Evaluated<Value>> {
        if let ("Elixir.File", "read", [Value::Binary(path)]) = (module, function, args) {
            return Some(self.read(std::str::from_utf8(path).ok()?));
        }
        if (module, function) != ("Elixir.Path", "wildcard") {
            return None;
        }
        let [Value::Binary(pattern), rest @ ..] = args else {
            return None;
        };
        let dots = match rest {
            [] => false,
            [Value::List { items, tail: None }] if items.is_empty() => false,
            [Value::List { items, tail: None }] => {
                let [Value::Tuple(pair)] = items.as_slice() else {
                    return None;
                };
                let [Value::Atom(key), Value::Atom(value)] = pair.as_slice() else {
                    return None;
                };
                if key != "match_dot" || !matches!(value.as_str(), "true" | "false") {
                    return None;
                }
                value == "true"
            }
            _ => return None,
        };
        Some(self.wildcard(std::str::from_utf8(pattern).ok()?, dots))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn binary(path: &str) -> Value {
        Value::Binary(path.as_bytes().to_vec())
    }

    #[test]
    fn project_file_reads_keep_bytes_and_distinguish_missing_from_disallowed() {
        let tmp = crate::test_support::sandbox();
        let root = tmp.path().join("app");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("catalog"), [255, 0]).unwrap();
        fs::write(tmp.path().join("private"), "").unwrap();
        let (_, host) = project_resources(&root, &BTreeMap::new());
        let read = |path| host.0.call("Elixir.File", "read", &[binary(path)]).unwrap();
        let ok = Value::tuple(vec![Value::atom("ok"), Value::Binary(vec![255, 0])]);
        assert_eq!(read("catalog").unwrap().to_term(), ok.to_term());
        for (name, reason) in [
            ("missing", "enoent"),
            ("catalog/sub", "enotdir"),
            (".", "eisdir"),
        ] {
            let expected = Value::tuple(vec![Value::atom("error"), Value::atom(reason)]);
            assert_eq!(read(name).unwrap().to_term(), expected.to_term());
        }
        assert!(read("../private").is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("../private", root.join("link")).unwrap();
            assert!(read("link").is_err());
        }
    }

    #[test]
    fn gettext_catalogs_match_each_component_and_sort_whole_paths() {
        let tmp = crate::test_support::sandbox();
        let root = tmp.path().join("app");
        for locale in ["fr", "en", "en-GB", ".draft"] {
            let messages = root.join(locale).join("LC_MESSAGES");
            fs::create_dir_all(&messages).unwrap();
            for name in ["one.po", ".two.po", "old.pot"] {
                fs::write(messages.join(name), "").unwrap();
            }
        }
        fs::write(root.join("file"), "").unwrap();
        let (_, host) = project_resources(&root, &BTreeMap::new());
        let glob = |pattern: &str| {
            host.0
                .call("Elixir.Path", "wildcard", &[binary(pattern)])
                .unwrap()
        };
        let names = |pattern: &str| glob(pattern).unwrap().to_term();
        let expected =
            |paths: &[&str]| Value::list(paths.iter().map(|s| binary(s)).collect()).to_term();
        assert_eq!(
            names("./*/LC_MESSAGES/*.po"),
            expected(&[
                "en-GB/LC_MESSAGES/one.po",
                "en/LC_MESSAGES/one.po",
                "fr/LC_MESSAGES/one.po",
            ])
        );
        let two = expected(&["en/LC_MESSAGES/one.po", "fr/LC_MESSAGES/one.po"]);
        assert_eq!(names("{fr,en}/LC_*/one.po"), two);
        assert_eq!(names("??/LC_MESSAGES/one.po"), two);
        assert_eq!(names(".*/LC_MESSAGES/*.po"), expected(&[]));
        assert_eq!(
            names(".draft/*/*.po"),
            expected(&[".draft/LC_MESSAGES/one.po"])
        );
        assert_eq!(names("*/missing/*"), expected(&[]));
        assert!(glob("*/.").is_err());
        let dots = Value::list(vec![Value::tuple(vec![
            Value::atom("match_dot"),
            Value::atom("true"),
        ])]);
        let both = host
            .0
            .call(
                "Elixir.Path",
                "wildcard",
                &[binary(".*/LC_MESSAGES/*.po"), dots],
            )
            .unwrap()
            .unwrap();
        assert_eq!(
            both.to_term(),
            expected(&[".draft/LC_MESSAGES/.two.po", ".draft/LC_MESSAGES/one.po"])
        );
        let absolute = root
            .to_string_lossy()
            .replace(std::path::MAIN_SEPARATOR, "/");
        assert_eq!(
            names(&format!("{absolute}/f*/LC_MESSAGES/*.po")),
            expected(&[&format!("{absolute}/fr/LC_MESSAGES/one.po")])
        );
        assert!(glob(&root.join("**/*.po").to_string_lossy()).is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("missing", root.join("dangling.po")).unwrap();
            assert!(glob("*.po").is_err());
            assert!(glob("dangling.po").is_err());
            std::os::unix::fs::symlink(tmp.path(), root.join("escape")).unwrap();
            assert!(glob("esc*/LC_MESSAGES/*.po").is_err());
        }
    }

    #[test]
    fn templates_are_sorted_and_scoped_like_project_reads() {
        let tmp = crate::test_support::sandbox();
        let root = tmp.path().join("app");
        let templates = root.join("lib/views");
        fs::create_dir_all(&templates).unwrap();
        for name in [
            "page.html.heex",
            ".draft.html.eex",
            "page.html.eex",
            "page.html.txt",
        ] {
            fs::write(templates.join(name), "template").unwrap();
        }
        let dep = tmp.path().join("dependency");
        fs::create_dir(&dep).unwrap();
        fs::write(dep.join("other.heex"), "dependency").unwrap();
        let deps = BTreeMap::from([("view".into(), dep)]);
        let (loader, host) = project_resources(&root, &deps);
        let glob = |args: &[Value]| host.0.call("Elixir.Path", "wildcard", args).unwrap();
        let pattern = "lib/views/*.html.{heex,eex}";
        let names = |args: &[Value]| glob(args).unwrap().to_term();
        let expected =
            |paths: &[&str]| Value::list(paths.iter().map(|p| binary(p)).collect()).to_term();
        assert_eq!(
            names(&[binary(pattern)]),
            expected(&["lib/views/page.html.eex", "lib/views/page.html.heex"])
        );
        let dots = Value::list(vec![Value::tuple(vec![
            Value::atom("match_dot"),
            Value::atom("true"),
        ])]);
        assert_eq!(
            names(&[binary(pattern), dots]),
            expected(&[
                "lib/views/.draft.html.eex",
                "lib/views/page.html.eex",
                "lib/views/page.html.heex"
            ])
        );
        assert_eq!(names(&[binary("missing/*.eex")]), expected(&[]));
        assert_eq!(
            names(&[binary("../dependency/*.heex")]),
            expected(&["../dependency/other.heex"])
        );
        assert_eq!(
            (loader.0)("../dependency/other.heex").as_deref(),
            Some("dependency")
        );
        assert!(glob(&[binary("../*")]).is_err());
        assert!(glob(&[binary("**/*.heex")]).is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(tmp.path(), root.join("escape")).unwrap();
            assert!(glob(&[binary("escape/*")]).is_err());
        }
    }
}
