//! Load a local project without starting Mix or reading its build products.
mod configuration;
mod files;
mod headers;
mod manifest;
mod resources;
pub(super) mod runtime;

use super::{
    Compilation, Diagnostic, Expansion, Failure, Lowering, References, Span, Term, expression,
    parse, receivers, references, stopped, translate,
};
use crate::wire::{ApplicationEnv, ApplicationSpec, ApplicationStart};
use exnative_expander::{
    project::{Project, Source},
    settings::Settings,
};
use exnative_syntax::aliases::config_references;
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::{Path, PathBuf},
    rc::Rc,
};

const DEFAULT_CONFIG: &str = "config/config.exs";

fn release_apps(root: &str, specs: &[ApplicationSpec]) -> BTreeSet<String> {
    let apps: BTreeMap<_, _> = specs.iter().map(|spec| (spec.app.as_str(), spec)).collect();
    let mut pending = vec![root];
    let mut runtime = BTreeSet::new();
    while let Some(app) = pending.pop() {
        if runtime.insert(app.to_owned())
            && let Some(spec) = apps.get(app)
        {
            pending.extend(
                spec.dependencies
                    .iter()
                    .chain(&spec.included)
                    .map(String::as_str),
            );
        }
    }
    runtime
}

struct Unit {
    app: String,
    file: String,
    relative: String,
    attributes: Option<Rc<super::exports::ErlangAttributes>>,
    forms: Rc<Term>,
}

impl Unit {
    fn source(&self) -> Source<'_> {
        Source {
            file: &self.file,
            relative: &self.relative,
            forms: &self.forms,
        }
    }
}

fn files(dir: &Path, extension: &str, result: &mut BTreeSet<PathBuf>) -> Result<(), String> {
    let children = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for child in children {
        let child = child.map_err(|e| e.to_string())?;
        let path = child.path();
        let kind = child.file_type().map_err(|e| e.to_string())?;
        if kind.is_symlink() {
            return Err(format!("unsupported source link {}", path.display()));
        }
        if kind.is_dir() {
            files(&path, extension, result)?
        } else if kind.is_file() && path.extension().is_some_and(|e| e == extension) {
            result.insert(path);
        }
    }
    Ok(())
}

fn utf8(path: &Path) -> Result<&str, String> {
    path.to_str()
        .ok_or_else(|| "project path must be UTF-8".to_owned())
}

#[derive(Default)]
struct Graph {
    // Only the root project loads build and runtime configuration.
    config_path: PathBuf,
    deps_root: PathBuf,
    optional: BTreeMap<String, Vec<String>>,
    paths: BTreeMap<String, PathBuf>,
    versions: BTreeMap<String, String>,
    header_apps: BTreeMap<String, BTreeSet<String>>,
    active: BTreeSet<PathBuf>,
    units: Vec<Unit>,
    build_modules: Vec<Unit>,
    specs: Vec<ApplicationSpec>,
    defaults: Vec<ApplicationEnv>,
    warnings: Vec<Diagnostic>,
}

impl Graph {
    fn load(
        &mut self,
        path: &Path,
        expected: Option<&str>,
        profile: &manifest::Profile,
    ) -> Result<String, Failure> {
        let root = path.canonicalize().map_err(|e| match expected {
            Some(name) => Failure(Diagnostic::error(
                "EXN-SOURCE",
                format!(
                    "cannot load project dependencies: {name} at {}: {e}",
                    path.display()
                ),
            )),
            None => Failure::from(format!("{}: {e}", path.display())),
        })?;
        if self.active.contains(&root) {
            return Err(format!("cyclic dependency at {}", root.display()).into());
        }
        if let Some(name) = expected
            && let Some(previous) = self.paths.get(name)
        {
            if previous != &root {
                return Err(format!("conflicting paths for {name}").into());
            }
            return Ok(name.to_owned());
        }
        let (manifest, helpers) = manifest::read(&root, expected, profile, &mut self.warnings)?;
        if expected.is_none() {
            self.config_path = manifest.config_path;
            self.deps_root = match env::var_os("MIX_DEPS_PATH").filter(|v| !v.is_empty()) {
                Some(dir) => PathBuf::from(dir),
                None => root.join(manifest.deps_path.unwrap_or_else(|| PathBuf::from("deps"))),
            };
        }
        let app = manifest.app;
        if let Some(forms) = helpers {
            self.build_modules.push(Unit {
                app: app.clone(),
                file: utf8(&root.join("mix.exs"))?.to_owned(),
                relative: "mix.exs".into(),
                attributes: None,
                forms: Rc::new(forms),
            });
        }
        if let Some(name) = expected
            && name != app
        {
            return Err(format!("expected dependency {name}, found {app}").into());
        }
        self.active.insert(root.clone());
        self.paths.insert(app.clone(), root.clone());
        self.versions.insert(app.clone(), manifest.version.clone());
        let mut selected = BTreeSet::new();
        let mut header_apps = BTreeSet::from([app.clone()]);
        for dep in &manifest.deps {
            let name = &dep.app;
            if !selected.insert(name) {
                return Err(format!("duplicate dependency {name}").into());
            }
            if !dep.compile {
                continue;
            }
            // A transitive optional edge is recorded in the resource but
            // leaves selection to another edge in the project graph.
            if expected.is_some() && dep.optional {
                continue;
            }
            // Compile-only dependencies still provide modules, resources
            // and application defaults, even when absent from startup.
            let dep_dir = match &dep.path {
                Some(rel) => root.join(rel),
                None => self.deps_root.join(&dep.app),
            };
            self.load(&dep_dir, Some(name), &dep.profile)?;
            header_apps.extend(self.header_apps[&dep.app].iter().cloned());
        }
        self.header_apps.insert(app.clone(), header_apps);
        let mut sources = BTreeSet::new();
        for path in manifest.paths {
            let dir = root.join(path);
            // Mix can emit an application resource with no modules. Only
            // permit the absent default directory for local dependencies.
            if expected.is_some()
                && dir == root.join("lib")
                && !dir.try_exists().map_err(|e| e.to_string())?
            {
                continue;
            }
            let dir = dir
                .canonicalize()
                .map_err(|e| format!("{}: {e}", dir.display()))?;
            if !dir.starts_with(&root) {
                return Err("source path outside application".into());
            }
            files(&dir, "ex", &mut sources)?;
        }
        for path in manifest.erlang_paths {
            // Mix skips missing Erlang source directories. An explicit
            // list replaces src, including when the list is empty.
            let src = root.join(path);
            if src.is_symlink() {
                return Err(format!("unsupported source link {}", src.display()).into());
            }
            if !src.try_exists().map_err(|e| e.to_string())? {
                continue;
            }
            let src = src
                .canonicalize()
                .map_err(|e| format!("{}: {e}", src.display()))?;
            if !src.starts_with(&root) {
                return Err("source path outside application".into());
            }
            files(&src, "erl", &mut sources)?;
        }
        if sources.is_empty() && expected.is_none() {
            return Err(format!("no project sources for {app}").into());
        }
        for path in sources {
            let file = utf8(&path)?.to_owned();
            let relative = utf8(path.strip_prefix(&root).map_err(|e| e.to_string())?)?.to_owned();
            let text = fs::read_to_string(&path).map_err(|e| format!("{file}: {e}"))?;
            let (forms, attributes) = if path.extension().is_some_and(|e| e == "erl") {
                let module = headers::erlang_module(&path, &file, &text, self, &app)?;
                let forms = Rc::new(module.forms);
                let attributes =
                    super::exports::ErlangAttributes::new(forms.clone(), module.attributes);
                (forms, Some(Rc::new(attributes)))
            } else {
                let (forms, warnings) = super::parse_source(&file, &text)?;
                if expected.is_none() {
                    crate::explicit_else::check_source(&file, &forms)?;
                }
                self.warnings.extend(warnings);
                (Rc::new(forms), None)
            };
            self.units.push(Unit {
                app: app.clone(),
                file,
                relative,
                attributes,
                forms,
            });
        }
        let span = Span {
            file: utf8(&root.join("mix.exs"))?.to_owned(),
            line: 1,
            column: 1,
            end_line: None,
            end_column: None,
        };
        let mut defaults = BTreeMap::new();
        for (key, value) in manifest.application.defaults {
            let expr = expression(
                &value,
                format!("application_defaults.{app}.{key}"),
                &span,
                &mut Lowering::default(),
            )?;
            self.defaults.push(ApplicationEnv {
                app: app.clone(),
                key: key.clone(),
                value: expression(
                    &value,
                    format!("application_env.{app}.{key}"),
                    &span,
                    &mut Lowering::default(),
                )?,
            });
            defaults.insert(key, expr);
        }
        let start = if let Some((module, argument)) = &manifest.application.start {
            Some(ApplicationStart {
                module: super::module_name(module).to_owned(),
                argument: expression(
                    argument,
                    format!("application_specs.{app}.argument"),
                    &span,
                    &mut Lowering::default(),
                )?,
            })
        } else {
            None
        };
        // Included applications are loaded by their parent, not started
        // as independent prerequisites by ensure_all_started.
        let included = manifest.application.included;
        let mut applications = vec![
            "kernel".to_owned(),
            "stdlib".to_owned(),
            "elixir".to_owned(),
        ];
        let mut optional = vec![];
        // Mix preserves the first position, but a required declaration
        // wins over an optional one regardless of their order.
        for (name, is_optional) in manifest.application.extra {
            if included.contains(&name) {
                continue;
            }
            if !applications.contains(&name) {
                if is_optional {
                    optional.push(name.clone());
                }
                applications.push(name);
            } else if !is_optional {
                optional.retain(|app| app != &name);
            }
        }
        for dep in manifest.deps {
            if !dep.runtime || included.contains(&dep.app) {
                continue;
            }
            if applications.contains(&dep.app) {
                if !dep.optional {
                    optional.retain(|app| app != &dep.app);
                }
                continue;
            }
            if dep.optional {
                optional.push(dep.app.clone());
            }
            applications.push(dep.app);
        }
        let metadata = resources::metadata(
            &app,
            &manifest.version,
            &applications,
            &optional,
            &included,
            &manifest.application.start,
            &span,
        )?;
        if !optional.is_empty() {
            self.optional.insert(app.clone(), optional);
        }
        self.specs.push(ApplicationSpec {
            app: app.clone(),
            dependencies: applications,
            included,
            start,
            modules: vec![],
            metadata,
            defaults,
            persisted: BTreeMap::new(),
        });
        self.active.remove(&root);
        Ok(app)
    }
}

pub(super) fn compile(
    path: &Path,
    lib: &exnative_expander::library::Library,
    mut exports: super::exports::Exports,
) -> Result<Compilation, Failure> {
    let source_path = utf8(path)?;
    let mut graph = Graph::default();
    let profile = manifest::Profile::root(lib);
    let root = graph.load(path, None, &profile)?;
    resources::add_bundled(&mut graph, utf8(&path.join("mix.exs"))?)?;
    // Keep application metadata intact. Only selected optional apps
    // participate in startup, even when selected by a later sibling.
    let available = graph
        .specs
        .iter()
        .map(|spec| spec.app.clone())
        .collect::<BTreeSet<_>>();
    for spec in &mut graph.specs {
        if let Some(optional) = graph.optional.get(&spec.app) {
            spec.dependencies
                .retain(|name| !optional.contains(name) || available.contains(name));
        }
    }
    let mut out = Compilation {
        warnings: std::mem::take(&mut graph.warnings),
        ..Default::default()
    };
    // A dependency's version requirement can warn before any of its
    // modules are compiled. Its manifest may have no helper module.
    for (app, path) in &graph.paths {
        if app != &root {
            out.project
                .dependency_sources
                .insert(utf8(&path.join("mix.exs"))?.to_owned());
        }
    }
    let settings = configuration::apply(
        &graph.config_path,
        &profile,
        &graph.paths[&root],
        lib,
        &mut out,
        &mut graph.specs,
    )?;
    // Loading configuration persists those keys across reloads and
    // replaces any .app default under the same application and key.
    for default in graph.defaults.drain(..) {
        if !out
            .project
            .application_env
            .iter()
            .any(|e| e.app == default.app && e.key == default.key)
        {
            out.project.application_env.push(default);
        }
    }
    runtime::prepare(&mut graph, &root, &mut out)?;
    let (loader, host) = files::project_resources(path, &graph.paths);
    // Dependency Mix projects stay loaded when the parent compiles. Only
    // real source units go through lowering and packaging below.
    let sources: Vec<_> = graph
        .build_modules
        .iter()
        .chain(&graph.units)
        .map(Unit::source)
        .collect();
    let packages: Vec<(String, String, String)> = graph
        .paths
        .iter()
        .filter_map(|(app, dir)| {
            Some((
                dir.to_str()?.to_owned(),
                app.clone(),
                graph.versions.get(app)?.clone(),
            ))
        })
        .collect();
    let settings = settings.with_packages(packages);
    let project = Project::prepare_with_host(lib, &sources, loader.clone(), settings, Some(host))
        .map_err(|e| stopped(source_path, e))?;
    let mut declared = BTreeMap::new();
    let mut derived_inspect = BTreeMap::new();
    let mut expanded = vec![];
    let mut modules = BTreeSet::new();
    for unit in &graph.units {
        let mut result = project
            .expand(lib, &unit.source(), loader.clone())
            .map_err(|e| stopped(&unit.file, e))?;
        // A bound Erlang size is already a read. Its translation shares
        // Elixir's expander, but the source language has no pin operator.
        // Use the parsed unit, not the file named by quoted metadata.
        if unit.attributes.is_some()
            && let Expansion::Modules { warnings, .. } = &mut result
        {
            warnings.list.retain(|warning| {
                warning.reason != exnative_expander::warnings::Reason::UnpinnedBitsizeVar
            });
        }
        if let Expansion::Modules {
            modules: definitions,
            ..
        } = &result
        {
            let spec = graph
                .specs
                .iter_mut()
                .find(|s| s.app == unit.app)
                .ok_or("missing application")?;
            for module in definitions {
                exports.record_source(module, unit.attributes.clone());
                if !modules.insert(module.name.clone()) {
                    return Err(format!("duplicate project module {}", module.name).into());
                }
                spec.modules.push(module.name.clone());
                if let Ok(payload) = &module.payload
                    && let Some(fields) = exnative_expander::structs::payload_fields(payload)
                {
                    declared.insert(module.name.clone(), fields);
                    if let Some(derived) = &module.derived_inspect {
                        derived_inspect.insert(module.name.clone(), derived.clone());
                    }
                }
            }
        }
        expanded.push(result);
    }
    let mut flow = receivers::Flow::default();
    let runtime_apps = release_apps(&root, &graph.specs);
    for (unit, result) in graph.units.iter().zip(expanded) {
        flow.enter(out.references.len(), &unit.forms);
        let mut refs = Lowering {
            // Frames are relative to the owning Mix application. Diagnostics
            // and explicit macro locations still use the original paths.
            frame_file: Some(unit.relative.clone()),
            exports: exports.clone(),
            declared: declared.clone(),
            derived_inspect: derived_inspect.clone(),
            source_reducers: modules.iter().any(|m| super::enumerable::implementation(m)),
            ..Default::default()
        };
        refs.report.source.files.push(unit.file.clone());
        let mut aliases = references(&unit.forms);
        result.resolve_aliases(&mut aliases);
        refs.report.source.add(0, aliases);
        let mut file = translate(&unit.file, result, vec![], refs, &mut flow, false)?;
        if unit.app == root {
            for f in &mut file.functions {
                f.entry_source = Some(source_path.to_owned());
            }
        } else {
            out.project.dependency_sources.insert(unit.file.clone());
        }
        out.project.static_atoms.extend(file.project.static_atoms);
        if runtime_apps.contains(&unit.app) {
            out.project.on_load.extend(file.project.on_load);
        }
        out.functions.extend(file.functions);
        out.warnings.extend(file.warnings);
        out.references.extend(file.references);
    }
    flow.apply(&mut out.functions, &mut out.references);
    for spec in &mut graph.specs {
        if let Some(root) = graph.paths.get(&spec.app) {
            resources::modules(spec, utf8(&root.join("mix.exs"))?.to_owned())?;
        }
    }
    out.project.applications = graph.specs.iter().map(|spec| spec.app.clone()).collect();
    out.project.applications.sort();
    out.project.application_specs = graph.specs;
    out.project.release_apps = Some(runtime_apps);
    Ok(out)
}

/// Runtime defaults for an independent program. The VM frontend initializes
/// the :elixir keys in Stdlib.bootstrap_application_env/0. Persisted project
/// configuration always wins, and the runtime script runs afterwards.
pub(super) fn bootstrap(out: &mut Compilation, file: &str, metadata: bool) -> Result<(), String> {
    const DEFAULTS: &str = r#"
      import Config
      config :elixir,
        ansi_enabled: false,
        ansi_syntax_colors: [
          atom: :cyan, binary: :default_color, boolean: :magenta,
          charlist: :yellow, list: :default_color, map: :default_color,
          nil: :magenta, number: :yellow, string: :green, tuple: :default_color,
          variable: :light_cyan, call: :default_color, operator: :default_color
        ],
        check_endianness: true,
        dbg_callback: {Macro, :dbg, []},
        time_zone_database: Calendar.UTCOnlyTimeZoneDatabase
    "#;
    let mut settings = Settings::read(DEFAULTS, "prod", &Default::default())
        .and_then(|settings| settings.entries())
        .map_err(|error| stopped("application defaults", error))?;
    // A standalone entry sees the loaded Logger environment before any
    // user writes. Mix projects always have a root application spec and
    // load Logger only through their declared dependencies.
    if out.project.application_specs.is_empty() {
        out.project.standalone = true;
        settings.extend(
            resources::logger_defaults()
                .into_iter()
                .map(|(key, term)| ("logger".into(), key.into(), term)),
        );
    }
    let span = Span {
        file: file.into(),
        line: 1,
        column: 1,
        end_line: None,
        end_column: None,
    };
    let project = &mut out.project;
    if metadata {
        resources::core(project, &span)?;
    }
    for (app, key, term) in settings {
        if !project.applications.contains(&app) {
            project.applications.push(app.clone());
        }
        if project
            .application_env
            .iter()
            .any(|entry| entry.app == app && entry.key == key)
        {
            continue;
        }
        let value = expression(
            &term,
            format!("application_env.{app}.{key}"),
            &span,
            &mut Lowering::default(),
        )?;
        project
            .application_env
            .push(ApplicationEnv { app, key, value });
    }
    Ok(())
}
