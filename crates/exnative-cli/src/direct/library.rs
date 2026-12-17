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
