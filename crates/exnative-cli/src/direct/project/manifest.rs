//! Read Mix.Project definitions. Literal and evaluated options pass
//! through the same closed set of supported project settings.
mod app_src;
mod computed;
mod requirement;
use super::super::{Diagnostic, Term, atom, get, list, parse, triple, tuple};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

pub(super) const PROJECT_BOOL_METADATA_KEYS: &[&str] = &[
    "start_permanent",
    "consolidate_protocols",
    "build_embedded",
    "build_per_environment",
];

pub(super) const PROJECT_IGNORED_KEYS: &[&str] = &[
    "aliases",
    "compilers",
    "listeners",
    "docs",
    "package",
    "description",
    "name",
    "source_url",
    "homepage_url",
    "dialyzer",
    "preferred_cli_env",
    "elixirc_options",
    "xref",
    "releases",
    "test_coverage",
    "test_paths",
    "test_ignore_filters",
    "test_options",
    "yecc_options",
    "leex_options",
    "erlc_options",
    "lockfile",
    "deps_lockfile",
    "make_targets",
    "make_clean",
    "make_cwd",
    "make_env",
    "make_error_message",
    "make_precompiler",
    "make_precompiler_filename",
    "make_precompiler_nif_versions",
    "make_precompiler_url",
    "cc_precompiler",
    "language",
];

const DEP_OPTION_KEYS: &[&str] = &[
    "path",
    "only",
    "targets",
    "env",
    "runtime",
    "optional",
    "override",
    "hex",
    "organization",
    "repo",
    "manager",
    "app",
    "compile",
    "system_env",
    "subdir",
    "git",
    "github",
    "ref",
    "branch",
    "tag",
    "sparse",
    "depth",
    "submodules",
    "in_umbrella",
    "warn_if_outdated",
];

const DEP_SOURCE_KEYS: &[&str] = &["path", "git", "github", "hex", "in_umbrella"];

pub(super) struct Manifest {
    pub app: String,
    pub version: String,
    pub config_path: PathBuf,
    pub deps_path: Option<PathBuf>,
    elixir: Option<String>,
    pub application: Application,
    pub paths: Vec<PathBuf>,
    pub erlang_paths: Vec<PathBuf>,
    pub deps: Vec<Dependency>,
}

#[derive(Clone, Debug)]
pub(super) struct Profile {
    pub environment: String,
    pub target: String,
    library: exnative_expander::library::Library,
}

impl Profile {
    pub fn root(library: &exnative_expander::library::Library) -> Self {
        Self {
            environment: std::env::var("MIX_ENV").unwrap_or_else(|_| "dev".into()),
            target: std::env::var("MIX_TARGET").unwrap_or_else(|_| "host".into()),
            library: library.clone(),
        }
    }
}

fn flag(options: &Term, key: &str, default: bool) -> Option<bool> {
    match get(options, key) {
        None => Some(default),
        Some(value) => match atom(value)? {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        },
    }
}

pub(super) struct Dependency {
    pub runtime: bool,
    pub optional: bool,
    pub compile: bool,
    pub app: String,
    pub path: Option<PathBuf>,
    pub profile: Profile,
}

fn flag_or_string(options: &Term, key: &str, default: bool) -> Option<bool> {
    match get(options, key) {
        None => Some(default),
        Some(value) => {
            if let Some(name) = atom(value) {
                match name {
                    "true" => Some(true),
                    "false" => Some(false),
                    _ => None,
                }
            } else if string(value).is_some() {
                Some(true)
            } else {
                None
            }
        }
    }
}

// Validate every member even when an earlier atom selected the dependency.
fn selected(options: &Term, key: &str, value: &str) -> Option<bool> {
    let Some(filter) = get(options, key) else {
        return Some(true);
    };
    if let Some(name) = atom(filter) {
        return Some(name == value);
    }
    let mut matched = false;
    for item in list(filter)? {
        matched |= atom(item)? == value;
    }
    Some(matched)
}

impl Profile {
    fn dependencies(&self, project: &Term) -> Option<Vec<Dependency>> {
        let mut deps = Vec::new();
        let Some(entries) = get(project, "deps") else {
            return Some(deps);
        };
        for entry in list(entries)? {
            let (dep, opts) = match tuple(entry) {
                [dep, second] if string(second).is_some() => (dep, None),
                [dep, opts] => (dep, Some((opts, true))),
                [dep, req, opts] if string(req).is_some() => (dep, Some((opts, false))),
                _ => return None,
            };
            let app = atom(dep)?;
            let Some((opts, require_source)) = opts else {
                deps.push(Dependency {
                    runtime: true,
                    optional: false,
                    compile: true,
                    app: app.to_owned(),
                    path: None,
                    profile: Profile {
                        environment: "prod".to_owned(),
                        target: self.target.clone(),
                        library: self.library.clone(),
                    },
                });
                continue;
            };
            keywords(opts, DEP_OPTION_KEYS)?;
            if require_source && !DEP_SOURCE_KEYS.iter().any(|key| get(opts, key).is_some()) {
                return None;
            }
            let path = match get(opts, "path") {
                Some(value) => Some(path(value)?),
                None => None,
            };
            let environment = match get(opts, "env") {
                Some(value) => atom(value)?,
                None => "prod",
            };
            // Select the edge in its parent's environment. The child
            // evaluates its own callbacks and dependencies in its env.
            let active = selected(opts, "only", &self.environment)?;
            let targeted = selected(opts, "targets", &self.target)?;
            let compile = flag_or_string(opts, "compile", true)?;
            let app_flag = flag_or_string(opts, "app", true)?;
            let runtime = compile && app_flag && flag(opts, "runtime", true)?;
            let optional = flag(opts, "optional", false)?;
            if active && targeted {
                deps.push(Dependency {
                    runtime,
                    optional,
                    compile,
                    app: app.to_owned(),
                    path,
                    profile: Profile {
                        environment: environment.to_owned(),
                        target: self.target.clone(),
                        library: self.library.clone(),
                    },
                });
            }
        }
        Some(deps)
    }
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

fn definition<'a>(def: &'a Term, expected: &str) -> Option<&'a Term> {
    let [head, opts] = call(def, "def")? else {
        return None;
    };
    let (method, _, args) = triple(head)?;
    if atom(method)? != expected || !(atom(args) == Some("nil") || list(args) == Some(&[])) {
        return None;
    }
    keywords(opts, &["do"])?;
    get(opts, "do")
}

// Accept data that already has the same representation in quoted and
// expanded expressions. Calls and variable reads need evaluation first.
fn data(value: &Term) -> bool {
    match value {
        Term::Atom(_)
        | Term::Integer(_)
        | Term::Float(_)
        | Term::Binary(_)
        | Term::BitBinary { .. } => true,
        Term::List { items, tail: None } => items.iter().all(data),
        Term::Tuple(items) => items.len() == 2 && items.iter().all(data),
        Term::List { .. } | Term::Map(_) => false,
    }
}

fn defaults(options: &Term) -> Option<Vec<(String, Term)>> {
    let Some(values) = get(options, "env") else {
        return Some(Vec::new());
    };
    let mut keys = BTreeSet::new();
    list(values)?
        .iter()
        .map(|item| {
            let [Term::Atom(key), value] = tuple(item) else {
                return None;
            };
            (keys.insert(key) && data(value)).then(|| (key.clone(), value.clone()))
        })
        .collect()
}

#[derive(Default)]
pub(super) struct Application {
    pub defaults: Vec<(String, Term)>,
    pub start: Option<(String, Term)>,
    pub extra: Vec<(String, bool)>,
    pub included: Vec<String>,
}

fn extra_applications(options: &Term) -> Option<Vec<(String, bool)>> {
    let Some(items) = get(options, "extra_applications") else {
        return Some(vec![]);
    };
    let mut out = Vec::new();
    for item in list(items)? {
        if let Some(name) = atom(item) {
            out.push((name.to_owned(), false));
        } else if let [name, mode] = tuple(item)
            && let Some(app) = atom(name)
            && matches!(atom(mode), Some("optional" | "required"))
        {
            out.push((app.to_owned(), atom(mode) == Some("optional")));
        } else {
            return None;
        }
    }
    Some(out)
}

fn application(options: &Term) -> Option<Application> {
    keywords(
        options,
        &["env", "mod", "extra_applications", "included_applications"],
    )?;
    let start = match get(options, "mod") {
        None => None,
        Some(pair) => {
            let [module, argument] = tuple(pair) else {
                return None;
            };
            if !data(argument) {
                return None;
            }
            let module = match atom(module) {
                Some(name) => name.to_owned(),
                None => exnative_expander::dispatch::concat(call(module, "__aliases__")?).ok()?,
            };
            Some((module, argument.clone()))
        }
    };
    Some(Application {
        defaults: defaults(options)?,
        start,
        extra: extra_applications(options)?,
        included: match get(options, "included_applications") {
            None => vec![],
            Some(items) => list(items)?
                .iter()
                .map(|item| atom(item).map(str::to_owned))
                .collect::<Option<_>>()?,
        },
    })
}

fn declarations(forms: &Term) -> Option<(&Term, &[Term])> {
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
    let [using, defs @ ..] = call(get(body, "do")?, "__block__")? else {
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
    Some((name, defs))
}

fn literal(defs: &[Term], profile: &Profile) -> Option<Manifest> {
    let (project, app_options) = match defs {
        [project] => (definition(project, "project")?, Application::default()),
        [first, second] => {
            let (project, options) = if let Some(project) = definition(first, "project") {
                (project, definition(second, "application")?)
            } else {
                (
                    definition(second, "project")?,
                    definition(first, "application")?,
                )
            };
            (project, application(options)?)
        }
        _ => return None,
    };
    validate(project, app_options, profile)
}

fn validate(project: &Term, app_options: Application, profile: &Profile) -> Option<Manifest> {
    let mut allowed = vec![
        "app",
        "version",
        "elixir",
        "config_path",
        "deps",
        "elixirc_paths",
        "erlc_paths",
        "deps_path",
    ];
    allowed.extend_from_slice(PROJECT_BOOL_METADATA_KEYS);
    allowed.extend_from_slice(PROJECT_IGNORED_KEYS);
    keywords(project, &allowed)?;
    for key in PROJECT_BOOL_METADATA_KEYS {
        flag(project, key, false)?;
    }
    let app = atom(get(project, "app")?)?.to_owned();
    let version = string(get(project, "version")?)?.to_owned();
    let directories = |key, default: &str| match get(project, key) {
        None => Some(vec![PathBuf::from(default)]),
        Some(paths) => list(paths)?.iter().map(path).collect(),
    };
    Some(Manifest {
        config_path: match get(project, "config_path") {
            None => PathBuf::from(super::DEFAULT_CONFIG),
            Some(value) => path(value)?,
        },
        deps_path: match get(project, "deps_path") {
            None => None,
            Some(value) => Some(path(value)?),
        },
        elixir: match get(project, "elixir") {
            None => None,
            Some(value) => Some(string(value)?.to_owned()),
        },
        version,
        app,
        paths: directories("elixirc_paths", "lib")?,
        erlang_paths: directories("erlc_paths", "src")?,
        deps: profile.dependencies(project)?,
        application: app_options,
    })
}

pub(super) fn read(
    root: &Path,
    expected: Option<&str>,
    profile: &Profile,
    warnings: &mut Vec<Diagnostic>,
) -> Result<(Manifest, Option<Term>), String> {
    let application_source = expected.is_none();
    let file_path = root.join("mix.exs");
    if let Some(dep_name) = expected
        && (!file_path.try_exists().map_err(|e| e.to_string())?
            || root
                .join("rebar.config")
                .try_exists()
                .map_err(|e| e.to_string())?)
        && let Some(manifest) = app_src::read(root, dep_name)?
    {
        return Ok((manifest, None));
    }
    let file = file_path.to_str().ok_or("project path must be UTF-8")?;
    let text = fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
    let (forms, diagnostics) = parse(file, &text)?;
    warnings.extend(diagnostics);
    if application_source {
        crate::explicit_else::check_source(file, &forms)?;
    }
    let unsupported = || format!("{file}: unsupported Mix project definition");
    let (name, defs) = declarations(&forms).ok_or_else(unsupported)?;
    let manifest = match literal(defs, profile) {
        Some(manifest) => manifest,
        None => computed::evaluate(file, name, defs, profile, warnings)
            .map_err(|reason| format!("{} ({reason})", unsupported()))?,
    };
    requirement::check(file, &manifest, profile, application_source, warnings)?;
    Ok((manifest, computed::helpers(name, defs)))
}
