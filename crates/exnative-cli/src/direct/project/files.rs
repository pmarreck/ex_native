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
    fn resolve(&self, path: &Path) -> Evaluated<Option<PathBuf>> {
        let full = self.root.join(path);
        match fs::canonicalize(full) {
            Ok(real) if self.allowed.iter().any(|base| real.starts_with(base)) => Ok(Some(real)),
            Ok(_) => unsupported("resource outside the project and its dependencies"),
            Err(err) if matches!(err.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
                Ok(None)
            }
            Err(_) => unsupported("cannot resolve project resource"),
        }
    }

    // @big_o {"function":"direct::project::files::Files::wildcard","id":"project_template_names","n":"directory entries","m":"maximum filename length plus one","p":"matcher size plus one","work":"filename matching and sorting excluding filesystem calls and root checks","model":"O(n*m*(p+log(n+1)))"}
    fn wildcard(&self, pattern: &str, dots: bool) -> Evaluated<Value> {
        let (parent, leaf) = match pattern.rsplit_once('/') {
            Some(("", leaf)) => ("/", leaf),
            Some((parent, leaf)) => (parent, leaf),
            None => ("", pattern),
        };
        if parent.contains(['*', '?', '[', '{', '\\']) {
            return unsupported("compile-time wildcard in a directory component");
        }
        let compiled = if leaf.is_empty() {
            Err(WildcardSyntax::Empty)
        } else {
            WildcardComponent::compile(leaf)
        };
        let component = match compiled {
            Ok(WildcardComponent::Descendants) => {
                return unsupported("recursive compile-time wildcard");
            }
            Ok(component) => component,
            Err(WildcardSyntax::Empty) => {
                return unsupported("empty compile-time wildcard filename");
            }
            Err(WildcardSyntax::MissingDelimiter) => {
                return unsupported("unclosed wildcard alternatives");
            }
            Err(WildcardSyntax::NestedAlternatives { prefix, arms }) => {
                return unsupported(format!(
                    "nested wildcard alternatives with {} prefix tokens and {} choices",
                    prefix.len(),
                    arms.len()
                ));
            }
        };
        let dir = Path::new(if parent == "." {
            ""
        } else {
            parent.strip_prefix("./").unwrap_or(parent)
        });
        let mut paths = vec![];
        if let WildcardComponent::Literal(name) = component {
            let path = dir.join(name);
            if self.resolve(&path)?.is_some() {
                paths.push(path);
            }
        } else if let Some(real) = self.resolve(dir)?
            && real.is_dir()
        {
            let Ok(entries) = fs::read_dir(real) else {
                return unsupported("cannot enumerate project resources");
            };
            for entry in entries {
                let Some(name) = entry.ok().and_then(|e| e.file_name().into_string().ok()) else {
                    return unsupported("cannot read a UTF-8 project filename");
                };
                if (dots || !name.starts_with('.')) && component.matches(&name) {
                    let path = dir.join(name);
                    if self.resolve(&path)?.is_some() {
                        paths.push(path);
                    }
                }
            }
        }
        paths.sort_unstable();
        Ok(Value::list(
            paths
                .into_iter()
                .map(|path| {
                    Value::Binary(
                        path.to_string_lossy()
                            .replace(std::path::MAIN_SEPARATOR, "/")
                            .into_bytes(),
                    )
                })
                .collect(),
        ))
    }
}

impl Host for Files {
    fn call(&self, module: &str, function: &str, args: &[Value]) -> Option<Evaluated<Value>> {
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
