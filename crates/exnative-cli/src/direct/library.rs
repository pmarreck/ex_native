//! Supply runtime calls from the program that evaluated its macros.
//! A source definition shadows an entire module, even if it defines
//! none of the functions that were called.
use super::{
    Compilation, Expansion, LIBRARY, Lowering, References, bundled, receivers, stopped, translate,
};
use exnative_expander::{ExpandedModule, library::Library};
use std::collections::{BTreeMap, BTreeSet};

type Modules = BTreeMap<String, (String, ExpandedModule)>;

pub(super) fn compile() -> Result<(Library, Modules), String> {
    let files = LIBRARY
        .iter()
        .map(|(file, _)| (*file).to_owned())
        .collect::<Vec<_>>();
    let mut modules = Modules::new();
    let lib = Library::compile_with(&files, bundled(), |path, module| {
        modules.insert(module.name.clone(), (path.to_owned(), module));
    })
    .map_err(|e| stopped("frontend/stdlib", e))?;
    Ok((lib.without_vm(), modules))
}

fn calls(files: &[References]) -> impl Iterator<Item = String> {
    files.iter().flat_map(|file| {
        file.calls
            .iter()
            .map(|(_, _, name)| name.clone())
            .chain(file.captures.iter().cloned())
    })
}

pub(super) fn link(mut modules: Modules, out: &mut Compilation) -> Result<(), String> {
    for file in &out.references {
        for name in &file.definitions {
            modules.remove(name);
        }
    }
    let mut pending: BTreeSet<_> = calls(&out.references).collect();
    while let Some(name) = pending.pop_first() {
        let Some((file, module)) = modules.remove(&name) else {
            continue;
        };
        let expanded = Expansion::Modules {
            modules: vec![module],
            warnings: Default::default(),
        };
        let mut flow = receivers::Flow::default();
        let mut result = translate(
            &file,
            expanded,
            vec![],
            Lowering::default(),
            &mut flow,
            false,
        )
        .map_err(|message| format!("{file}: {message}"))?;
        flow.apply(&mut result.functions, &mut result.references);
        pending.extend(calls(&result.references));
        for f in &mut result.functions {
            // Preserve the native adapters for primitive operations.
            f.adapter_fallback = true;
            f.native_helper = true;
            if !f.lifted {
                f.native_frame_file = Some(file.clone());
            }
        }
        out.functions.extend(result.functions);
    }
    Ok(())
}

/// UndefinedFunctionError distinguishes an absent module from a missing
/// export. Keep declarations even when they have no runtime functions.
/// A reference, including a raw atom with an Elixir prefix, proves nothing
/// about availability. The runtime binary-searches these exact atom names.
pub(super) fn available(modules: &Modules, files: &[References]) -> Vec<String> {
    let mut names: BTreeSet<_> = files
        .iter()
        .flat_map(|file| file.definitions.iter().cloned())
        .collect();
    names.extend(modules.keys().cloned());
    names.extend(
        exnative_expander::modules_table::MODULES
            .iter()
            .map(|(name, ..)| (*name).to_owned()),
    );
    names.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn module_availability_requires_a_definition() {
        let input = r#"
          defmodule Present do
          end
          defmodule Example do
            def names, do: {Present, Missing, :"Elixir.NotDefined", :ordinary}
          end
        "#;
        let compiled = super::super::lower("example.ex", input, Some(Library::default())).unwrap();
        let names = available(&Modules::new(), &compiled.references);
        assert!(names.windows(2).all(|pair| pair[0] < pair[1]));
        for name in ["Elixir.Example", "Elixir.Present", "Elixir.Enum"] {
            assert!(names.iter().any(|module| module == name), "{name}");
        }
        for name in ["Elixir.Missing", "Elixir.NotDefined", "ordinary", "Present"] {
            assert!(names.iter().all(|module| module != name), "{name}");
        }
    }
}
