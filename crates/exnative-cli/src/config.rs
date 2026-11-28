//! Compiler settings resolved through layers (decision 0009), highest
//! first: a command-line argument, an environment variable, the project's
//! `exnative.json`, the global `config.json`, then the built-in default.
//!
//! A missing file is an empty layer. An unreadable or malformed file, an
//! invalid value, or an invalid environment variable is an error naming its
//! source. Keys this compiler does not know are kept when a file is
//! rewritten, so a newer compiler's settings survive an older one.

pub mod command;

use serde_json::{Map, Value};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The project configuration's file name.
pub const PROJECT_FILE: &str = "exnative.json";
/// The global configuration's file name.
pub const GLOBAL_FILE: &str = "config.json";

/// A setting. Every per-setting property is an exhaustive match, so a new
/// setting cannot be added without its variable, values, and description.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Key {
    Target,
}

impl Key {
    pub const ALL: [Key; 1] = [Key::Target];

    pub fn name(self) -> &'static str {
        match self {
            Key::Target => "target",
        }
    }

    pub fn variable(self) -> &'static str {
        match self {
            Key::Target => "EXN_TARGET",
        }
    }

    pub fn values(self) -> &'static [&'static str] {
        match self {
            Key::Target => &["native", "actor"],
        }
    }

    /// What the compiler does when no layer sets the setting.
    pub fn without_value(self) -> &'static str {
        match self {
            Key::Target => "required: choose --native or --actor",
        }
    }

    /// The accepted spelling of `value`, which outlives the input.
    pub fn parse(self, value: &str, source: &str) -> Result<&'static str, String> {
        self.values()
            .iter()
            .copied()
            .find(|accepted| *accepted == value)
            .ok_or_else(|| {
                format!(
                    "invalid {} {value:?} from {source}; use {}",
                    self.name(),
                    self.values().join(" or ")
                )
            })
    }
}

/// Where a resolved value came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Argument,
    Environment,
    Project,
    Global,
}

impl Layer {
    pub fn describe(self) -> &'static str {
        match self {
            Layer::Argument => "command line",
            Layer::Environment => "environment",
            Layer::Project => "project configuration",
            Layer::Global => "global configuration",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resolved {
    pub value: &'static str,
    pub layer: Layer,
}

/// A configuration file and the settings read from it.
#[derive(Debug, Default)]
pub struct File {
    pub path: Option<PathBuf>,
    pub exists: bool,
    pub settings: Map<String, Value>,
}

impl File {
    /// Reads `path`; a missing file is an empty layer.
    pub fn read(path: PathBuf) -> Result<File, String> {
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(File {
                    path: Some(path),
                    exists: false,
                    settings: Map::new(),
                });
            }
            Err(error) => return Err(format!("cannot read {}: {error}", path.display())),
        };
        let settings = match serde_json::from_slice(&bytes) {
            Ok(Value::Object(settings)) => settings,
            Ok(_) => return Err(format!("{} must hold a JSON object", path.display())),
            Err(error) => return Err(format!("{} is not valid JSON: {error}", path.display())),
        };
        let file = File {
            path: Some(path),
            exists: true,
            settings,
        };
        for key in Key::ALL {
            file.value(key)?;
        }
        Ok(file)
    }

    /// The file's value for `key`, checked.
    fn value(&self, key: Key) -> Result<Option<&'static str>, String> {
        let source = || {
            self.path
                .as_deref()
                .map_or_else(String::new, |path| path.display().to_string())
        };
        match self.settings.get(key.name()) {
            None => Ok(None),
            Some(Value::String(value)) => key.parse(value, &source()).map(Some),
            Some(other) => Err(format!(
                "{} in {} must be a string, not {other}",
                key.name(),
                source()
            )),
        }
    }

    /// Keys this compiler does not use, which it keeps on rewrite.
    pub fn unknown_keys(&self) -> Vec<&str> {
        self.settings
            .keys()
            .map(String::as_str)
            .filter(|name| Key::ALL.iter().all(|key| key.name() != *name))
            .collect()
    }
}

/// The global configuration directory and the variable that chose it.
pub fn global_directory(
    variable: &dyn Fn(&str) -> Option<OsString>,
) -> Option<(PathBuf, &'static str)> {
    let set = |name| variable(name).filter(|value: &OsString| !value.is_empty());
    if let Some(directory) = set("EXN_CONFIG_DIR") {
        return Some((PathBuf::from(directory), "EXN_CONFIG_DIR"));
    }
    if cfg!(windows) {
        return set("APPDATA").map(|data| (PathBuf::from(data).join("exnative"), "APPDATA"));
    }
    // The XDG specification ignores a relative XDG_CONFIG_HOME.
    if let Some(home) = set("XDG_CONFIG_HOME").filter(|home| Path::new(home).is_absolute()) {
        return Some((PathBuf::from(home).join("exnative"), "XDG_CONFIG_HOME"));
    }
    set("HOME").map(|home| (PathBuf::from(home).join(".config/exnative"), "HOME"))
}

/// The project root of a build: the Mix project directory, or for a
/// single-file build, the directory that holds the file.
pub fn project_directory(source: &Path) -> PathBuf {
    if source.is_dir() {
        return source.to_path_buf();
    }
    match source.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    }
}

/// Every layer below the command line.
#[derive(Debug)]
pub struct Config {
    pub environment: Vec<(Key, &'static str)>,
    pub project: File,
    pub global: File,
    /// The variable that chose the global directory, if any did.
    pub global_source: Option<&'static str>,
}

impl Config {
    /// Reads the layers for a build of `source`, or with no source, for the
    /// project in the current directory.
    pub fn load(
        project: &Path,
        variable: &dyn Fn(&str) -> Option<OsString>,
    ) -> Result<Config, String> {
        let mut environment = Vec::new();
        for key in Key::ALL {
            let Some(value) = variable(key.variable()).filter(|value| !value.is_empty()) else {
                continue;
            };
            let source = format!("the {} environment variable", key.variable());
            let value = value
                .into_string()
                .map_err(|_| format!("{source} is not valid UTF-8"))?;
            environment.push((key, key.parse(&value, &source)?));
        }
        let (global, global_source) = match global_directory(variable) {
            Some((directory, source)) => (File::read(directory.join(GLOBAL_FILE))?, Some(source)),
            None => (File::default(), None),
        };
        Ok(Config {
            environment,
            project: File::read(project.join(PROJECT_FILE))?,
            global,
            global_source,
        })
    }

    /// The value of `key` from the highest layer that sets it.
    pub fn resolve(&self, key: Key, argument: Option<&'static str>) -> Option<Resolved> {
        let resolved = |value, layer| Resolved { value, layer };
        if let Some(value) = argument {
            return Some(resolved(value, Layer::Argument));
        }
        if let Some((_, value)) = self.environment.iter().find(|(set, _)| *set == key) {
            return Some(resolved(value, Layer::Environment));
        }
        // Loading checked both files, so their values are valid here.
        for (file, layer) in [
            (&self.project, Layer::Project),
            (&self.global, Layer::Global),
        ] {
            if let Ok(Some(value)) = file.value(key) {
                return Some(resolved(value, layer));
            }
        }
        None
    }
}

/// Writes `settings` into the configuration file at `path`, keeping its
/// other keys, through a temporary file and a rename. A symbolic link stays
/// and its target is replaced. Returns the path written.
pub fn save(path: &Path, settings: &[(Key, &'static str)]) -> Result<PathBuf, String> {
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut file = File::read(path.clone())?;
    for (key, value) in settings {
        file.settings
            .insert(key.name().to_owned(), Value::String((*value).to_owned()));
    }
    let directory = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    std::fs::create_dir_all(directory)
        .map_err(|error| format!("cannot create {}: {error}", directory.display()))?;
    let mut text =
        serde_json::to_string_pretty(&file.settings).map_err(|error| error.to_string())?;
    text.push('\n');
    let failed = |error: std::io::Error| format!("cannot write {}: {error}", path.display());
    let mut temporary = tempfile::NamedTempFile::new_in(directory).map_err(failed)?;
    std::io::Write::write_all(&mut temporary, text.as_bytes()).map_err(failed)?;
    temporary.as_file().sync_all().map_err(failed)?;
    // Keep an existing file's permissions; a new file is readable by others,
    // like other project files. WASI cannot set permissions at all.
    let permissions = match std::fs::metadata(&path) {
        _ if cfg!(target_os = "wasi") => None,
        Ok(metadata) => Some(metadata.permissions()),
        Err(_) => new_file_permissions(),
    };
    if let Some(permissions) = permissions {
        std::fs::set_permissions(temporary.path(), permissions).map_err(failed)?;
    }
    temporary
        .persist(&path)
        .map_err(|error| failed(error.error))?;
    Ok(path)
}

#[cfg(unix)]
fn new_file_permissions() -> Option<std::fs::Permissions> {
    use std::os::unix::fs::PermissionsExt;
    Some(std::fs::Permissions::from_mode(0o644))
}

#[cfg(not(unix))]
fn new_file_permissions() -> Option<std::fs::Permissions> {
    None
}

#[cfg(test)]
mod tests;
