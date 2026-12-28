//! ExNative's standard library, interpreted from its expanded sources.
//! The evaluator and backend consume the same public declarations.

use crate::definitions::{Expansion, expand_in};
use crate::state::{Env, Loader};
use crate::{Expanded, Stop, require_file, unsupported};
use exnative_eval::{Program, program::ModuleInfo};
use exnative_syntax::term::Term;
use std::rc::Rc;

/// The host directory is for diagnostics only and never supplies code.
#[derive(Debug, Default, Clone)]
pub(crate) enum HostModules {
    #[default]
    Unknown,
    None,
    Bootstrap,
    Elixir(Rc<str>),
}

#[derive(Debug, Default, Clone)]
pub struct Library {
    program: Rc<Program>,
    pub(crate) host: HostModules,
}

impl Library {
    /// Library files can use their own public struct layouts before any
    /// source modules are loaded. User code needs its own defstruct.
    pub fn bootstrap() -> Self {
        Self {
            host: HostModules::Bootstrap,
            ..Self::default()
        }
    }

    /// Compile each source in an independent environment. Only the
    /// supplied loader can answer requests for files. During bootstrap
    /// the evaluator uses its built-in functions for macro dependencies.
    pub fn compile(files: &[String], loader: Loader) -> Expanded<Self> {
        Self::compile_with(files, loader, |_, _| {})
    }

    /// Hand the backend the same expanded definitions used by the
    /// compile-time evaluator. The caller decides which modules to link.
    pub fn compile_with(
        files: &[String],
        loader: Loader,
        mut collect: impl FnMut(&str, crate::ExpandedModule),
    ) -> Expanded<Self> {
        let mut env = Env::new("frontend/stdlib");
        env.library = Self::bootstrap();
        env.loader = Some(loader);
        let mut program = Program::new();
        for file in files {
            let modules = require_file::require(file, &env)?;
            if modules.is_empty() {
                return unsupported(format!("no library module defined in {file}"));
            }
            let expected = module_for_file(file)?;
            for module in modules {
                let name = &module.name;
                if name != &expected {
                    return unsupported(format!("{file} defines {name}, expected {expected}"));
                }
                if program.has(name) {
                    return unsupported(format!("duplicate library module {name}"));
                }
                let payload = module.payload.as_ref().map_err(Clone::clone)?;
                program
                    .load_library(name, payload, public_info(name))
                    .map_err(|stop| {
                        Stop::Unsupported(format!("loading library module {name}: {stop:?}"))
                    })?;
                collect(file, module);
            }
        }
        Ok(Self {
            program: Rc::new(program),
            ..Self::default()
        })
    }

    /// In an independent compilation these definitions were loaded in
    /// memory from source. An oracle comparison instead reports the file
    /// the pinned VM loaded, even for names our library also provides.
    pub(crate) fn defined_in_memory(&self, module: &str) -> bool {
        !matches!(self.host, HostModules::Elixir(_)) && self.program.has(module)
    }

    /// Only the supplied sources are loaded. A name in the list of
    /// Elixir exports alone does not imply a redefinition.
    pub fn without_vm(mut self) -> Self {
        self.host = HostModules::None;
        self
    }

    /// Set the location displayed in warnings for an existing Elixir
    /// module. The path is supplied by the caller, like source paths.
    pub fn set_elixir_ebin(&mut self, path: &str) {
        self.host = HostModules::Elixir(Rc::from(path.trim_end_matches('/')));
    }

    /// Evaluate in an independent program. Loading a user definition
    /// there can shadow a library module without changing other callers.
    pub fn program(&self) -> Program {
        Program::with_modules_of(&self.program)
    }

    /// Expand a program with the compiled library available to macros
    /// and expressions evaluated in module bodies.
    pub fn expand(&self, forms: &Term, file: &str, loader: Loader) -> Expanded<Expansion> {
        self.expand_source(forms, file, file, loader)
    }

    /// A dependency file has a project path and a path relative to
    /// the application whose Mix compiler handles it.
    pub fn expand_source(
        &self,
        forms: &Term,
        file: &str,
        relative_file: &str,
        loader: Loader,
    ) -> Expanded<Expansion> {
        let mut top = Env::new(file);
        relative_file.clone_into(&mut top.relative_file);
        top.loader = Some(loader);
        top.library = self.clone();
        expand_in(forms, top)
    }
}

fn public_info(module: &str) -> ModuleInfo {
    use crate::modules_table::{BEHAVIOURS, MODULES};
    if !module.starts_with("Elixir.") {
        // module_for_file maps only frontend/stdlib/erlang to these names.
        return ModuleInfo::Erlang;
    }
    if MODULES.binary_search_by_key(&module, |row| row.0).is_err() {
        return ModuleInfo::Unknown;
    }
    let names = BEHAVIOURS
        .binary_search_by_key(&module, |row| row.0)
        .map(|at| BEHAVIOURS[at].1)
        .unwrap_or_default();
    ModuleInfo::Elixir(names.iter().map(|name| (*name).to_owned()).collect())
}

// Check the declaration against its source file without touching atoms
// in the expanded program. A misplaced file must fail during bootstrap.
fn module_for_file(file: &str) -> Expanded<String> {
    let Some((directory, filename)) = file.rsplit_once('/') else {
        return unsupported(format!("invalid library path {file}"));
    };
    let Some(stem) = filename.strip_suffix(".ex") else {
        return unsupported(format!("invalid library source {file}"));
    };
    if directory == "frontend/stdlib/erlang" {
        return Ok(stem.to_owned());
    }
    if directory != "frontend/stdlib" {
        return unsupported(format!("unexpected library directory {directory}"));
    }
    let mut name = String::from("Elixir.");
    let mut upper = true;
    for c in stem.chars() {
        if c != '_' {
            name.push(if upper { c.to_ascii_uppercase() } else { c });
        }
        upper = c == '_' || c == '.';
    }
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use exnative_eval::Value;

    fn source() -> Loader {
        Loader(Rc::new(|file| {
            match file {
            "frontend/stdlib/map.ex" => Some(
                r#"defmodule Map do
                def value(x), do: {__MODULE__, x + 1, :"Elixir.ExNative.Std.PlainData", :"Elixir.ExNative.Std.Map"}
            end"#
                    .into(),
            ),
            "frontend/stdlib/erlang/ordsets.ex" => Some(
                "defmodule :ordsets do
                def value(x), do: Map.value(x)
            end"
                .into(),
            ),
            "frontend/stdlib/map_set.ex" => Some(
                "defmodule MapSet do
                   def empty, do: %MapSet{}
                 end"
                .into(),
            ),
            "frontend/stdlib/erlang/lists.ex" | "other/map.ex" => Some(
                "defmodule :ordsets do
 def empty, do: []
end".into(),
            ),
            "frontend/stdlib/foreign.ex" => Some(
                "defmodule Other do
                def value, do: 1
            end"
                .into(),
            ),
            _ => None,
        }
        }))
    }

    #[test]
    fn public_names_reach_calls_and_values_and_loads_are_isolated() {
        let library = Library::compile(
            &[
                "frontend/stdlib/map.ex".into(),
                "frontend/stdlib/erlang/ordsets.ex".into(),
            ],
            source(),
        )
        .expect("loads");
        let mut first = library.program();
        let result = first
            .call("ordsets", "value", vec![Value::Int(4)], false)
            .expect("calls across modules");
        let expected = Value::tuple(vec![
            Value::atom("Elixir.Map"),
            Value::Int(5),
            Value::atom("Elixir.ExNative.Std.PlainData"),
            Value::atom("Elixir.ExNative.Std.Map"),
        ]);
        assert!(exnative_eval::order::exactly_equal(&result, &expected));
        let mut env = Env::new("user.ex");
        env.loader = Some(source());
        let mut modules =
            require_file::require("frontend/stdlib/foreign.ex", &env).expect("user module");
        let payload = modules.remove(0).payload.expect("user payload");
        first.load("Elixir.Map", &payload).expect("shadows module");
        assert!(first.call("Elixir.Map", "value", vec![], false).is_ok());
        assert!(
            library
                .program()
                .call("Elixir.Map", "value", vec![], false)
                .is_err()
        );
    }

    #[test]
    fn library_layouts_do_not_leak_into_user_redefinitions() {
        let path = "frontend/stdlib/map_set.ex";
        let library = Library::compile(&[path.into()], source()).expect("public struct");
        let text = (source().0)(path).unwrap();
        let forms = exnative_syntax::parse::string_to_quoted(
            &text,
            "user.ex",
            exnative_syntax::parse::Options {
                columns: true,
                token_metadata: false,
            },
        )
        .unwrap();
        for user in [library.clone(), library.without_vm()] {
            let Expansion::Modules { modules, .. } =
                user.expand(&forms, "user.ex", source()).unwrap()
            else {
                panic!("expected a module payload");
            };
            assert!(matches!(&modules[0].payload, Err(Stop::Unsupported(reason))
                if reason == "a struct of the module being defined, which needs its defstruct"));
        }
    }

    #[test]
    fn missing_foreign_and_duplicate_library_sources_fail() {
        for files in [
            vec!["frontend/stdlib/missing.ex".into()],
            vec!["frontend/stdlib/foreign.ex".into()],
            vec!["frontend/stdlib/erlang/lists.ex".into()],
            vec!["other/map.ex".into()],
            vec![
                "frontend/stdlib/map.ex".into(),
                "frontend/stdlib/map.ex".into(),
            ],
        ] {
            assert!(Library::compile(&files, source()).is_err());
        }
    }
}
