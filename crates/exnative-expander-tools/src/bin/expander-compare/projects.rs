//! Mix compiles each dependency from its own application root. Read
//! the same source directory that the scheduler oracle builds and use
//! the nearest mix.exs to determine the application-relative file.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path};

use crate::modules::{Kind, compare_source, loader};
use crate::{Args, Tally, read_recording, stdlib};
use exnative_expander::project::{Project, Source};
use exnative_expander::settings::Settings;
use exnative_syntax::parse::{Options, string_to_quoted};

pub(super) fn compare(args: &Args, tally: &mut Tally) {
    let mut names = BTreeSet::new();
    let before = (tally.modules, tally.matching.len());
    for root in &args.projects {
        let name = root
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        let result = if name.is_empty() || !names.insert(name) {
            Err(format!("invalid or repeated project {}", root.display()))
        } else {
            compare_project(args, root, name, tally)
        };
        if let Err(reason) = result {
            println!("FAILED project {name}: {reason}");
            tally.failures += 1;
        }
    }
    if !names.is_empty() {
        println!(
            "project expansion: {} projects, {} recorded modules, {} match",
            names.len(),
            tally.modules - before.0,
            tally.matching.len() - before.1
        );
    }
}

fn compare_project(args: &Args, root: &Path, name: &str, tally: &mut Tally) -> Result<(), String> {
    let dir = args.recordings.join("projects");
    let status = std::fs::read_to_string(dir.join(format!("{name}.etf.status")))
        .map_err(|error| format!("cannot read build status: {error}"))?;
    // The scheduler's two deliberate failures have no debug information.
    if status == "error\n" && matches!(name, "deadlock" | "raise") {
        return Ok(());
    }
    if status != "ok\n" {
        return Err(format!("unexpected build status {status:?}"));
    }
    let mut files = BTreeMap::<String, Vec<_>>::new();
    for (module, payload) in read_recording(&dir.join(format!("{name}.etf")))? {
        let path = stdlib::recorded_file(&payload)
            .ok_or_else(|| format!("{module} has no source file"))?;
        files.entry(path).or_default().push((module, payload));
    }
    if files.is_empty() {
        return Err("no modules recorded".into());
    }
    let mut inputs = Vec::new();
    for (file, modules) in files {
        let path = Path::new(&file);
        if !path.components().all(|c| matches!(c, Component::Normal(_))) {
            return Err(format!("invalid project source {file}"));
        }
        let app = path
            .ancestors()
            .skip(1)
            .find(|dir| root.join(dir).join("mix.exs").is_file())
            .ok_or_else(|| format!("no application for {file}"))?;
        let relative = path
            .strip_prefix(app)
            .ok()
            .and_then(Path::to_str)
            .ok_or_else(|| format!("invalid application path {file}"))?;
        let source = std::fs::read_to_string(root.join(path))
            .map_err(|error| format!("cannot read {file}: {error}"))?;
        let relative = relative.to_owned();
        let parsed = string_to_quoted(
            &source,
            &file,
            Options {
                columns: true,
                token_metadata: false,
            },
        );
        inputs.push((file, relative, source, modules, parsed));
    }
    let sources: Vec<_> = inputs
        .iter()
        .filter_map(|(file, relative, _, _, parsed)| {
            Some(Source {
                forms: parsed.as_ref().ok()?,
                file,
                relative,
            })
        })
        .collect();
    let settings = match std::fs::read_to_string(root.join("config/config.exs")) {
        Ok(source) => Settings::read(&source, "dev", &args.library)
            .map_err(|stop| format!("configuration: {stop:?}"))?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Settings::default(),
        Err(error) => return Err(format!("cannot read configuration: {error}")),
    };
    let project = Project::prepare(&args.library, &sources, loader(args), settings)
        .map_err(|stop| format!("project dependencies: {stop:?}"))?;
    for (file, relative, source, modules, _) in inputs {
        let label = format!("projects/{name}/{file}");
        compare_source(
            args,
            &label,
            &source,
            &modules,
            Kind::Project {
                project: &project,
                file: &file,
                relative: &relative,
            },
            tally,
        );
    }
    Ok(())
}
