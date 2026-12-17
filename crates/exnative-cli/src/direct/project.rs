//! Load a local project without starting Mix or reading its build products.
mod manifest;

use super::{
    Compilation, Diagnostic, Expansion, Lowering, References, Span, Term, expression, parse,
    receivers, references, stopped, translate,
};
use crate::wire::{ApplicationEnv, ApplicationSpec};
use exnative_expander::{
    project::{Project, Source},
    settings::Settings,
    state::Loader,
};
use exnative_syntax::aliases::config_references;
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::{Path, PathBuf},
    rc::Rc,
};

struct Unit {
    app: String,
    file: String,
    relative: String,
    forms: Term,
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

fn files(dir: &Path, result: &mut BTreeSet<PathBuf>) -> Result<(), String> {
    let children = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for child in children {
        let child = child.map_err(|e| e.to_string())?;
        let path = child.path();
        let kind = child.file_type().map_err(|e| e.to_string())?;
        if kind.is_symlink() {
            return Err(format!("unsupported source link {}", path.display()));
        }
        if kind.is_dir() {
            files(&path, result)?
        } else if kind.is_file() && path.extension().is_some_and(|e| e == "ex") {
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
    paths: BTreeMap<String, PathBuf>,
    active: BTreeSet<PathBuf>,
    units: Vec<Unit>,
    specs: Vec<ApplicationSpec>,
    warnings: Vec<Diagnostic>,
}

impl Graph {
    fn load(&mut self, path: &Path, expected: Option<&str>) -> Result<String, String> {
        let root = path
            .canonicalize()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if self.active.contains(&root) {
            return Err(format!("cyclic dependency at {}", root.display()));
        }
        if let Some(name) = expected
            && let Some(previous) = self.paths.get(name)
        {
            if previous != &root {
                return Err(format!("conflicting paths for {name}"));
            }
            return Ok(name.to_owned());
        }
        let manifest = manifest::read(&root, &mut self.warnings)?;
        let app = manifest.app;
        if let Some(name) = expected
            && name != app
        {
            return Err(format!("expected dependency {name}, found {app}"));
        }
        self.active.insert(root.clone());
        self.paths.insert(app.clone(), root.clone());
        let mut dependencies = vec![];
        for (name, dep) in manifest.deps {
            if dependencies.contains(&name) {
                return Err(format!("duplicate dependency {name}"));
            }
            dependencies.push(self.load(&root.join(dep), Some(&name))?);
        }
        let mut sources = BTreeSet::new();
        for path in manifest.paths {
            let dir = root.join(path);
            let dir = dir
                .canonicalize()
                .map_err(|e| format!("{}: {e}", dir.display()))?;
            if !dir.starts_with(&root) {
                return Err("source path outside application".into());
            }
            files(&dir, &mut sources)?;
        }
        if sources.is_empty() {
            return Err(format!("no Elixir sources for {app}"));
        }
        for path in sources {
            let file = utf8(&path)?.to_owned();
            let relative = utf8(path.strip_prefix(&root).map_err(|e| e.to_string())?)?.to_owned();
            let text = fs::read_to_string(&path).map_err(|e| format!("{file}: {e}"))?;
            let (forms, warnings) = parse(&file, &text)?;
            if expected.is_none() {
                crate::explicit_else::check_source(&file, &forms)?;
            }
            self.warnings.extend(warnings);
            self.units.push(Unit {
                app: app.clone(),
                file,
                relative,
                forms,
            });
        }
        self.specs.push(ApplicationSpec {
            app: app.clone(),
            dependencies,
            included: vec![],
            start: None,
            modules: vec![],
            metadata: BTreeMap::new(),
            defaults: BTreeMap::new(),
            persisted: BTreeMap::new(),
        });
        self.active.remove(&root);
        Ok(app)
    }
}

fn configuration(
    root: &Path,
    lib: &exnative_expander::library::Library,
    out: &mut Compilation,
) -> Result<Settings, String> {
    let config = root.join("config");
    if config
        .join("runtime.exs")
        .try_exists()
        .map_err(|e| e.to_string())?
    {
        return Err("unsupported config/runtime.exs".into());
    }
    let source = config.join("config.exs");
    if !source.try_exists().map_err(|e| e.to_string())? {
        return Ok(Settings::default());
    }
    let file = utf8(&source)?;
    let text = fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
    let (forms, warnings) = parse(file, &text)?;
    out.warnings.extend(warnings);
    let mut refs = References::default();
    refs.source.files.push(file.into());
    refs.source.add(0, config_references(&forms));
    out.references.push(refs);
    let environment = env::var("MIX_ENV").unwrap_or_else(|_| "dev".into());
    let settings = Settings::read(&text, &environment, lib).map_err(|e| stopped(file, e))?;
    let span = Span {
        file: file.into(),
        line: 1,
        column: 1,
        end_line: None,
        end_column: None,
    };
    for (app, key, term) in settings.entries().map_err(|e| stopped(file, e))? {
        let value = expression(
            &term,
            format!("application_env.{app}.{key}"),
            &span,
            &mut Lowering::default(),
        )?;
        out.project
            .application_env
            .push(ApplicationEnv { app, key, value });
    }
    Ok(settings)
}

pub(super) fn compile(
    path: &Path,
    lib: &exnative_expander::library::Library,
) -> Result<Compilation, String> {
    let source_path = utf8(path)?;
    let mut graph = Graph::default();
    let root = graph.load(path, None)?;
    let mut out = Compilation {
        warnings: graph.warnings,
        ..Default::default()
    };
    let settings = configuration(&graph.paths[&root], lib, &mut out)?;
    let loader = Loader(Rc::new(|_| None));
    let sources: Vec<_> = graph.units.iter().map(Unit::source).collect();
    let project = Project::prepare(lib, &sources, loader.clone(), settings)
        .map_err(|e| stopped(source_path, e))?;
    let mut declared = BTreeMap::new();
    let mut expanded = vec![];
    let mut modules = BTreeSet::new();
    for unit in &graph.units {
        let result = project
            .expand(lib, &unit.source(), loader.clone())
            .map_err(|e| stopped(&unit.file, e))?;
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
                if !modules.insert(module.name.clone()) {
                    return Err(format!("duplicate project module {}", module.name));
                }
                spec.modules.push(module.name.clone());
                if let Ok(payload) = &module.payload
                    && let Some(fields) = exnative_expander::structs::payload_fields(payload)
                {
                    declared.insert(
                        module.name.clone(),
                        fields
                            .into_iter()
                            .map(|(key, _, _)| key)
                            .collect::<Vec<_>>(),
                    );
                }
            }
        }
        expanded.push(result);
    }
    let mut flow = receivers::Flow::default();
    for (unit, result) in graph.units.iter().zip(expanded) {
        flow.enter(out.references.len(), &unit.forms);
        let mut refs = Lowering {
            declared: declared.clone(),
            source_reducers: modules.iter().any(|m| super::enumerable::implementation(m)),
            ..Default::default()
        };
        refs.report.source.files.push(unit.file.clone());
        refs.report.source.add(0, references(&unit.forms));
        let mut file = translate(&unit.file, result, vec![], refs, &mut flow, false)?;
        if unit.app == root {
            for f in &mut file.functions {
                f.entry_source = Some(source_path.to_owned());
            }
        }
        out.functions.extend(file.functions);
        out.warnings.extend(file.warnings);
        out.references.extend(file.references);
    }
    flow.apply(&mut out.functions, &mut out.references);
    out.project.available_modules = modules.into_iter().collect();
    out.project.applications = graph.paths.into_keys().collect();
    out.project.application_specs = graph.specs;
    Ok(out)
}
