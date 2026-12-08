//! The whole-program alias fact table (docs/plan_context/native-frontend.md):
//! every alias written in any file of a program, gathered under the module
//! it names, so that each module atom has one record of where it is
//! defined, used as a module, used as a name and configured. Each fact keeps
//! its file and position, which is how a later stage joins it with the
//! expanded program (`aliases/join.rs`).

use super::{Reference, Role, config_references, references};
use crate::parse::{Options, ParseError, string_to_quoted};
use crate::term::Term;
use std::collections::{BTreeMap, HashMap};

/// One appearance of a module's alias.
#[derive(Clone, Debug, PartialEq)]
pub struct Fact {
    /// An index into the table's files.
    pub file: usize,
    pub line: usize,
    pub column: usize,
    pub role: Role,
    /// For a remote call, the position of the call; for a struct, of its `%`.
    pub site: Option<(usize, usize)>,
    /// The resolution assumes that a `use` set up no alias for its first
    /// segment.
    pub assumed: bool,
    pub typespec: bool,
    pub template: bool,
}

/// An alias whose module the parser cannot know, with the reason.
#[derive(Clone, Debug, PartialEq)]
pub struct Unresolved {
    pub file: usize,
    pub line: usize,
    pub column: usize,
    pub role: Role,
    pub reason: &'static str,
}

/// Where a call or struct was written: a file, a line and a column.
pub type Site = (usize, usize, usize);

/// The modules facts name at each site.
pub type SiteIndex<'a> = HashMap<Site, Vec<&'a str>>;

/// The facts of a whole program, by the module each alias names.
#[derive(Debug, Default)]
pub struct Table {
    pub files: Vec<String>,
    pub modules: BTreeMap<String, Vec<Fact>>,
    pub unresolved: Vec<Unresolved>,
    /// The files that could not be read or parsed, with the reason.
    pub failures: Vec<(usize, String)>,
}

/// Whether a file is read as configuration, whose `config` calls give the
/// key paths of their values: Mix's convention of `.exs` files directly
/// inside a `config` directory (`config/config.exs`, `config/runtime.exs`).
pub fn is_config_file(path: &str) -> bool {
    let path = std::path::Path::new(path);
    path.extension().is_some_and(|extension| extension == "exs")
        && path
            .parent()
            .and_then(|parent| parent.file_name())
            .is_some_and(|name| name == "config")
}

impl Table {
    /// The table of `files`, each a path and its source.
    pub fn build<'a>(files: impl IntoIterator<Item = (&'a str, &'a str)>) -> Table {
        let mut table = Table::default();
        for (path, source) in files {
            let file = table.files.len();
            table.files.push(path.to_owned());
            match file_references(path, source) {
                Ok(references) => table.add(file, references),
                Err(error) => table.failures.push((file, format!("{error:?}"))),
            }
        }
        table
    }

    /// Adds the references of the file at `file`, an index into `files`.
    pub fn add(&mut self, file: usize, references: Vec<Reference>) {
        for reference in references {
            match reference.module {
                Ok(module) => self.modules.entry(module).or_default().push(Fact {
                    file,
                    line: reference.line,
                    column: reference.column,
                    role: reference.role,
                    site: reference.site,
                    assumed: reference.assumed,
                    typespec: reference.typespec,
                    template: reference.template,
                }),
                Err(reason) => self.unresolved.push(Unresolved {
                    file,
                    line: reference.line,
                    column: reference.column,
                    role: reference.role,
                    reason,
                }),
            }
        }
    }

    /// The modules of the remote calls and of the structs, by where the call
    /// or the struct's `%` was written: one module a site, unless two facts
    /// claim the same site, which the join reports.
    pub fn sites(&self) -> (SiteIndex<'_>, SiteIndex<'_>) {
        let (mut calls, mut structs) = (HashMap::new(), HashMap::new());
        for (module, facts) in &self.modules {
            for fact in facts {
                let Some((line, column)) = fact.site else {
                    continue;
                };
                let by_site = match fact.role {
                    Role::Call => &mut calls,
                    Role::Struct => &mut structs,
                    _ => continue,
                };
                by_site
                    .entry((fact.file, line, column))
                    .or_insert_with(Vec::new)
                    .push(module.as_str());
            }
        }
        (calls, structs)
    }

    pub fn fact_count(&self) -> usize {
        self.modules.values().map(Vec::len).sum()
    }
}

/// The aliases written in the file at `path`, parsed with columns, as
/// configuration when `path` names a configuration file.
pub fn file_references(path: &str, source: &str) -> Result<Vec<Reference>, ParseError> {
    let options = Options {
        columns: true,
        token_metadata: true,
    };
    let tree: Term = string_to_quoted(source, path, options)?;
    Ok(if is_config_file(path) {
        config_references(&tree)
    } else {
        references(&tree)
    })
}
