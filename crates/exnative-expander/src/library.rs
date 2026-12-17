//! ExNative's standard library, interpreted from its expanded sources.
//! Until the native frontend can use public names directly, mirror the
//! module name translation in frontend/stdlib.exs on the expanded terms.

use crate::definitions::{Expansion, expand_in};
use crate::state::{Env, Loader};
use crate::{Expanded, Stop, require_file, unsupported};
use exnative_eval::Program;
use exnative_syntax::term::Term;
use std::rc::Rc;

/// Only for diagnostics. The directory is never used to load code.
#[derive(Debug, Default, Clone)]
pub(crate) enum HostModules {
    #[default]
    Unknown,
    None,
    Elixir(Rc<str>),
}

#[derive(Debug, Default, Clone)]
pub struct Library {
    program: Rc<Program>,
    pub(crate) host: HostModules,
}

impl Library {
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
        env.loader = Some(loader);
        let mut program = Program::new();
        for file in files {
            let modules = require_file::require(file, &env)?;
            if modules.is_empty() {
                return unsupported(format!("no library module defined in {file}"));
            }
            for mut module in modules {
                let Some(name) = public_name(&module.name) else {
                    return unsupported(format!("unexpected library module {}", module.name));
                };
                if program.has(&name) {
                    return unsupported(format!("duplicate library module {name}"));
                }
                let mut payload = module.payload?;
                rename(&mut payload);
                program.load(&name, &payload).map_err(|stop| {
                    Stop::Unsupported(format!("loading library module {name}: {stop:?}"))
                })?;
                module.name = name;
                module.payload = Ok(payload);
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

fn public_name(name: &str) -> Option<String> {
    let name = name.strip_prefix("Elixir.ExNative.Std.")?;
    Some(match name.strip_prefix("Erlang.") {
        Some(erlang) => erlang.to_ascii_lowercase(),
        None => format!("Elixir.{name}"),
    })
}

/// Names can also occur in patterns, literal data and remote calls.
fn rename(term: &mut Term) {
    match term {
        Term::Atom(name) => {
            if let Some(public) = public_name(name) {
                *name = public;
            }
        }
        Term::Tuple(items) => items.iter_mut().for_each(rename),
        Term::List { items, tail } => {
            items.iter_mut().for_each(rename);
            if let Some(tail) = tail {
                rename(tail);
            }
        }
        Term::Map(entries) => {
            for (key, value) in entries {
                rename(key);
                rename(value);
            }
        }
        Term::Binary(_) | Term::BitBinary { .. } | Term::Integer(_) | Term::Float(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use exnative_eval::Value;

    fn source() -> Loader {
        Loader(Rc::new(|file| match file {
            "a.ex" => Some(
                "defmodule ExNative.Std.Example do
                def value(x), do: {__MODULE__, x + 1}
            end"
                .into(),
            ),
            "b.ex" => Some(
                "defmodule ExNative.Std.Erlang.Ordsets do
                def value(x), do: ExNative.Std.Example.value(x)
            end"
                .into(),
            ),
            "foreign.ex" => Some(
                "defmodule Other do
                def value, do: 1
            end"
                .into(),
            ),
            _ => None,
        }))
    }

    #[test]
    fn public_names_reach_calls_and_values_and_loads_are_isolated() {
        let library = Library::compile(&["a.ex".into(), "b.ex".into()], source()).expect("loads");
        let mut first = library.program();
        let result = first
            .call("ordsets", "value", vec![Value::Int(4)], false)
            .expect("calls across modules");
        let expected = Value::tuple(vec![Value::atom("Elixir.Example"), Value::Int(5)]);
        assert!(exnative_eval::order::exactly_equal(&result, &expected));
        let mut env = Env::new("user.ex");
        env.loader = Some(source());
        let mut modules = require_file::require("foreign.ex", &env).expect("user module");
        let payload = modules.remove(0).payload.expect("user payload");
        first
            .load("Elixir.Example", &payload)
            .expect("shadows module");
        assert!(first.call("Elixir.Example", "value", vec![], false).is_ok());
        assert!(
            library
                .program()
                .call("Elixir.Example", "value", vec![], false)
                .is_err()
        );
    }

    #[test]
    fn missing_foreign_and_duplicate_library_sources_fail() {
        for files in [
            vec!["missing.ex".into()],
            vec!["foreign.ex".into()],
            vec!["a.ex".into(), "a.ex".into()],
        ] {
            assert!(Library::compile(&files, source()).is_err());
        }
    }
}
