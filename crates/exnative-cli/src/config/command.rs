//! `exn config` (also `exn configs`): each setting's value and the layer it
//! came from, where the project and global files live and whether they
//! exist, and the keys the files hold that this compiler does not use. With
//! `--save` or `--save-global` it first writes the settings given on its
//! command line, as a build command does.

use super::{Config, File, GLOBAL_FILE, Key, Layer, PROJECT_FILE, Resolved};
use serde_json::{Value, json};
use std::ffi::OsString;
use std::fmt::Write;
use std::path::{Path, PathBuf};

/// Where `--save` and `--save-global` write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Destination {
    Project,
    Global,
}

impl Destination {
    /// The destination a save option names, with its alternative spelling.
    pub fn of_option(option: &str) -> Option<Destination> {
        match option {
            "--save" | "--persist" => Some(Destination::Project),
            "--save-global" | "--persist-global" => Some(Destination::Global),
            _ => None,
        }
    }
}

/// The setting a setting option names, consuming its value from `next`.
pub fn setting_option(
    option: &str,
    next: &mut dyn FnMut() -> Option<String>,
) -> Option<Result<(Key, &'static str), String>> {
    Some(match option {
        "--native" => Ok((Key::Target, "native")),
        "--actor" => Ok((Key::Target, "actor")),
        "--target" => match next() {
            Some(value) => Key::Target
                .parse(&value, "--target")
                .map(|value| (Key::Target, value)),
            None => Err("--target requires a value".into()),
        },
        _ => return None,
    })
}

/// Writes the settings given on a command line and returns the file written.
pub fn save(
    destination: Destination,
    project: &Path,
    settings: &[(Key, &'static str)],
    variable: &dyn Fn(&str) -> Option<OsString>,
) -> Result<PathBuf, String> {
    if settings.is_empty() {
        return Err("saving needs a setting on the command line, such as --actor".into());
    }
    let path = match destination {
        Destination::Project => project.join(PROJECT_FILE),
        Destination::Global => super::global_directory(variable)
            .ok_or(
                "no global configuration directory: set EXN_CONFIG_DIR, XDG_CONFIG_HOME, or HOME",
            )?
            .0
            .join(GLOBAL_FILE),
    };
    super::save(&path, settings)
}

/// A description of the settings saved, for the build's report.
pub fn describe_saved(settings: &[(Key, &'static str)], path: &Path) -> String {
    let settings: Vec<_> = settings
        .iter()
        .map(|(key, value)| format!("{}={value}", key.name()))
        .collect();
    format!("saved {} to {}", settings.join(", "), path.display())
}

struct Request {
    path: Option<PathBuf>,
    settings: Vec<(Key, &'static str)>,
    save: Option<Destination>,
    json: bool,
}

fn parse(args: &[String]) -> Result<Request, String> {
    let mut request = Request {
        path: None,
        settings: Vec::new(),
        save: None,
        json: false,
    };
    let mut remaining = args.iter();
    while let Some(argument) = remaining.next() {
        let mut next = || {
            remaining
                .next()
                .filter(|value| !value.starts_with("--"))
                .cloned()
        };
        if let Some(setting) = setting_option(argument, &mut next) {
            let (key, value) = setting?;
            if request.settings.iter().any(|(set, _)| *set == key) {
                return Err(format!("{} is given more than once", key.name()));
            }
            request.settings.push((key, value));
        } else if let Some(destination) = Destination::of_option(argument) {
            if request.save.replace(destination).is_some() {
                return Err("give one of --save and --save-global".into());
            }
        } else if argument == "--json" && !request.json {
            request.json = true;
        } else if !argument.starts_with('-') && request.path.is_none() {
            request.path = Some(PathBuf::from(argument));
        } else {
            return Err(format!("unexpected or repeated argument {argument}"));
        }
    }
    Ok(request)
}

/// Runs `exn config ARGS` and returns its output.
pub fn run(args: &[String], variable: &dyn Fn(&str) -> Option<OsString>) -> Result<String, String> {
    let request = parse(args)?;
    let source = request.path.clone().unwrap_or_else(|| PathBuf::from("."));
    let project = super::project_directory(&source);
    let mut notes = String::new();
    if let Some(destination) = request.save {
        let path = save(destination, &project, &request.settings, variable)?;
        writeln!(notes, "{}", describe_saved(&request.settings, &path)).unwrap();
    }
    let config = Config::load(&project, variable)?;
    let argument = |key| {
        request
            .settings
            .iter()
            .find(|(set, _)| *set == key)
            .map(|(_, value)| *value)
    };
    let resolved: Vec<_> = Key::ALL
        .into_iter()
        .map(|key| (key, config.resolve(key, argument(key))))
        .collect();
    Ok(if request.json {
        let mut text = render_json(&config, &resolved).to_string();
        text.push('\n');
        text
    } else {
        notes + &render_text(&config, &resolved)
    })
}

fn shown(path: &Path) -> String {
    std::path::absolute(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .display()
        .to_string()
}

fn render_text(config: &Config, resolved: &[(Key, Option<Resolved>)]) -> String {
    let mut text = String::new();
    let file_line = |file: &File, chosen: Option<&str>| match &file.path {
        Some(path) => format!(
            "{} ({}{})",
            shown(path),
            if file.exists { "exists" } else { "not found" },
            chosen.map_or_else(String::new, |variable| format!(
                "; directory from {variable}"
            ))
        ),
        None => "none: set EXN_CONFIG_DIR, XDG_CONFIG_HOME, or HOME".into(),
    };
    writeln!(
        text,
        "Project configuration: {}",
        file_line(&config.project, None)
    )
    .unwrap();
    writeln!(
        text,
        "Global configuration:  {}",
        file_line(&config.global, config.global_source)
    )
    .unwrap();
    writeln!(
        text,
        "Precedence: command line, environment, project, global, default\n"
    )
    .unwrap();
    let rows: Vec<[String; 5]> = resolved
        .iter()
        .map(|(key, resolved)| {
            let (value, source) = match resolved {
                Some(Resolved { value, layer }) => {
                    ((*value).to_owned(), layer.describe().to_owned())
                }
                None => ("(unset)".to_owned(), key.without_value().to_owned()),
            };
            [
                key.name().to_owned(),
                value,
                source,
                key.values().join(", "),
                key.variable().to_owned(),
            ]
        })
        .collect();
    let header = ["Setting", "Value", "Source", "Values", "Variable"].map(str::to_owned);
    let mut widths = [0; 5];
    for row in std::iter::once(&header).chain(&rows) {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.chars().count());
        }
    }
    for row in std::iter::once(&header).chain(&rows) {
        let mut line = String::new();
        for (index, cell) in row.iter().enumerate() {
            if index + 1 < row.len() {
                write!(line, "{cell:<width$}  ", width = widths[index]).unwrap();
            } else {
                line.push_str(cell);
            }
        }
        writeln!(text, "{}", line.trim_end()).unwrap();
    }
    for (file, layer) in [
        (&config.project, Layer::Project),
        (&config.global, Layer::Global),
    ] {
        let unknown = file.unknown_keys();
        if !unknown.is_empty() {
            writeln!(
                text,
                "\nKept but not used by this compiler ({}): {}",
                layer.describe(),
                unknown.join(", ")
            )
            .unwrap();
        }
    }
    text
}

fn render_json(config: &Config, resolved: &[(Key, Option<Resolved>)]) -> Value {
    let file = |file: &File, chosen: Option<&str>| match &file.path {
        Some(path) => json!({
            "path": shown(path),
            "exists": file.exists,
            "directory_from": chosen,
            "unknown_keys": file.unknown_keys(),
        }),
        None => Value::Null,
    };
    let settings: Vec<_> = resolved
        .iter()
        .map(|(key, resolved)| {
            json!({
                "name": key.name(),
                "value": resolved.map(|resolved| resolved.value),
                "source": resolved.map(|resolved| resolved.layer.describe()),
                "without_value": key.without_value(),
                "values": key.values(),
                "variable": key.variable(),
            })
        })
        .collect();
    json!({
        "project": file(&config.project, None),
        "global": file(&config.global, config.global_source),
        "precedence": ["command line", "environment", "project configuration", "global configuration", "default"],
        "settings": settings,
    })
}
