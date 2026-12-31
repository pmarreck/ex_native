//! Read project configuration in import order, preserving source locations.
use super::{
    ApplicationEnv, ApplicationSpec, BTreeSet, Compilation, DEFAULT_CONFIG, Lowering, Path,
    PathBuf, References, Settings, Span, config_references, expression, fs, manifest, parse,
    runtime, stopped, utf8,
};
use exnative_expander::{library::Library, settings::ConfigFile};

struct Input {
    path: PathBuf,
    file: ConfigFile,
    reference: usize,
    sites: runtime::SettingSites,
}

fn load(
    root: &Path,
    source: &Path,
    profile: &manifest::Profile,
    library: &Library,
    out: &mut Compilation,
) -> Result<Settings, String> {
    let mut loaded = BTreeSet::new();
    let mut open = |path: &Path, out: &mut Compilation| -> Result<Input, String> {
        let path = path
            .canonicalize()
            .map_err(|err| format!("{}: {err}", path.display()))?;
        let file = utf8(&path)?;
        if !path.starts_with(root) {
            return Err(format!("{file}: configuration outside application"));
        }
        if !loaded.insert(path.clone()) {
            return Err(format!(
                "attempting to load configuration {file} recursively"
            ));
        }
        let text = fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
        let (forms, warnings) = parse(file, &text)?;
        crate::explicit_else::check_source(file, &forms)?;
        out.warnings.extend(warnings);
        let mut refs = References::default();
        refs.source.files.push(file.into());
        refs.source.add(0, config_references(&forms));
        let sites = runtime::SettingSites::new(&refs.source);
        let reference = out.references.len();
        out.references.push(refs);
        let build_path = std::env::var("MIX_BUILD_PATH")
            .ok()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| {
                root.join("_build")
                    .join(&profile.environment)
                    .to_string_lossy()
                    .into_owned()
            });
        Ok(Input {
            sites,
            file: ConfigFile::new(forms, file, &profile.environment, &profile.target, library)
                .with_build_path(build_path),
            path,
            reference,
        })
    };
    let mut settings = Settings::default();
    let mut sequence = 0;
    let mut inputs = vec![open(source, out)?];
    while let Some(mut input) = inputs.pop() {
        let file = utf8(&input.path)?;
        let mut writes = Vec::new();
        let next = input
            .file
            .evaluate(&mut settings, |step| input.sites.observe(step, &mut writes))
            .map_err(|err| stopped(file, err))?;
        // Record only the writes before this import. After the child
        // returns, later writes in the parent can replace its values.
        for write in writes {
            if write.path.len() >= 2 {
                out.references[input.reference]
                    .settings
                    .push((sequence, write));
                sequence += 1;
            }
        }
        if let Some((relative, resume)) = next {
            let directory = input
                .path
                .parent()
                .ok_or("missing configuration directory")?;
            let child = open(&directory.join(relative), out)?;
            inputs.push(Input {
                file: resume,
                ..input
            });
            inputs.push(child);
        }
    }
    Ok(settings)
}

/// Persist the merged values in both the environment and application resources.
pub(super) fn apply(
    relative: &Path,
    profile: &manifest::Profile,
    root: &Path,
    lib: &Library,
    out: &mut Compilation,
    specs: &mut [ApplicationSpec],
) -> Result<Settings, String> {
    let for_project = |settings: Settings| {
        settings
            .with_environment(profile.environment.clone())
            .with_project_root(root)
    };
    let source = root.join(relative);
    if relative.as_os_str() == DEFAULT_CONFIG && !source.try_exists().map_err(|e| e.to_string())? {
        return Ok(for_project(Settings::default()));
    }
    let file = utf8(&source)?;
    let settings = for_project(load(root, &source, profile, lib, out)?);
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
        if let Some(spec) = specs.iter_mut().find(|spec| spec.app == app) {
            spec.persisted.insert(
                key.clone(),
                expression(
                    &term,
                    format!("persistent_application_env.{app}.{key}"),
                    &span,
                    &mut Lowering::default(),
                )?,
            );
        }
        out.project
            .application_env
            .push(ApplicationEnv { app, key, value });
    }
    Ok(settings)
}
