//! Supply runtime calls from the program that evaluated its macros.
//! A source definition shadows an entire module, even if it defines
//! none of the functions that were called.
use super::{
    Compilation, Expansion, LIBRARY, Lowering, References, bundled, helpers::Helper, receivers,
    stopped, translate,
};
use exnative_expander::{ExpandedModule, library::Library};
use std::collections::{BTreeMap, BTreeSet};

type Modules = BTreeMap<String, (String, ExpandedModule)>;
// Adapter-only modules have no expanded Elixir declaration. Register a
// public operation from each one so tests can verify that the compiler
// implements it. Private compiler hooks such as exnative_bif stay hidden.
const ADAPTER_MODULES: &[(&str, &str, usize)] = &[
    ("application", "stop", 1),
    ("binary", "compile_pattern", 1),
    ("calendar", "universal_time", 0),
    ("elixir_utils", "read_file_type", 1),
    ("erlang", "atom_to_binary", 1),
    ("erts_internal", "cmp_term", 2),
    ("ets", "new", 2),
    ("file", "write", 2),
    ("filelib", "safe_relative_path", 2),
    ("filename", "basename", 1),
    ("gen_tcp", "listen", 2),
    ("gen_udp", "open", 2),
    ("inet", "port", 1),
    ("init", "get_argument", 1),
    ("io", "put_chars", 1),
    ("lists", "map", 2),
    ("maps", "get", 2),
    ("math", "pi", 0),
    ("os", "getenv", 1),
    ("persistent_term", "get", 1),
    ("rand", "uniform", 0),
    ("random", "seed", 1),
    ("re", "run", 2),
    ("string", "length", 1),
    ("sys", "suspend", 1),
    ("unicode", "characters_to_nfc_binary", 1),
    ("unicode_util", "cp", 1),
];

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

// A helper can call a library function and a library function can select
// another helper. Drain both sets together. Keep their references out of
// the application's source report.
#[derive(Default)]
struct Pending {
    application_metadata: bool,
    modules: BTreeSet<String>,
    behaviour_queries: BTreeSet<String>,
    helpers: BTreeSet<Helper>,
    defined: BTreeSet<String>,
}

impl Pending {
    fn request(&mut self, files: &[References]) {
        for file in files {
            self.application_metadata |= file.application_metadata;
            self.modules.extend(file.linked_modules.iter().cloned());
            self.behaviour_queries
                .extend(file.behaviour_queries.iter().cloned());
            // Raising a struct or interpolating it may reach a callback
            // with no explicit call to the implementing module.
            for (_, _, name) in &file.structs {
                self.modules.insert(name.clone());
                self.modules
                    .insert(format!("Elixir.String.Chars.{}", super::module_name(name)));
                self.modules
                    .insert(format!("Elixir.List.Chars.{}", super::module_name(name)));
            }
            self.helpers.extend(file.helpers.iter().copied());
            if file.unicode_conversion {
                self.helpers.insert(Helper::Unicode);
            }
            if file.exception_message && !self.defined.contains("Elixir.BadArityError") {
                self.helpers.insert(Helper::BadArity);
            }
        }
    }
}

pub(super) fn link(
    mut modules: Modules,
    out: &mut Compilation,
    actor: bool,
) -> Result<bool, String> {
    let mut pending = Pending::default();
    for file in &out.references {
        for name in &file.definitions {
            modules.remove(name);
            pending.defined.insert(name.clone());
        }
    }
    if actor {
        pending
            .helpers
            .extend([Helper::BinaryDevice, Helper::Output, Helper::Input]);
    }
    // Application.start/2 is called by the controller, even when no
    // source expression names the callback module as a receiver.
    for start in out
        .project
        .application_specs
        .iter()
        .filter_map(|s| s.start.as_ref())
    {
        pending.modules.insert(format!("Elixir.{}", start.module));
    }
    pending.request(&out.references);
    let mut linked = BTreeSet::new();
    loop {
        let result = if let Some(name) = pending.modules.pop_first() {
            if !pending.defined.contains(&name)
                && let Some(helper) = super::helpers::provider(&name)
            {
                pending.helpers.insert(helper);
            }
            let Some((file, module)) = modules.remove(&name) else {
                continue;
            };
            definition(file, module)?
        } else if let Some(helper) = pending.helpers.pop_first() {
            if !linked.insert(helper) {
                continue;
            }
            let mut result = helper.compile()?;
            result.functions.retain(|f| {
                f.module_atom
                    .as_ref()
                    .is_none_or(|m| !pending.defined.contains(m))
            });
            result
        } else {
            for module in pending.behaviour_queries.difference(&pending.defined) {
                if let Some(interface) = exnative_eval::behaviour::Behaviour::otp(module) {
                    add_behaviour(out, module, interface)?;
                }
            }
            return Ok(pending.application_metadata);
        };
        pending.request(&result.references);
        out.project.static_atoms.extend(result.project.static_atoms);
        out.functions.extend(result.functions);
    }
}

// Unlike source behaviours, the built-in OTP modules need no user
// declaration. Link the reflection function only when called or captured.
fn add_behaviour(
    out: &mut Compilation,
    module: &str,
    interface: exnative_eval::behaviour::Behaviour,
) -> Result<(), String> {
    let mut refs = Lowering::default();
    let id = format!("{}.behaviour_info/1", super::module_name(module));
    let span = crate::diagnostic::Span {
        file: "<generated>".into(),
        line: 1,
        column: 1,
        end_line: None,
        end_column: None,
    };
    let body = super::patterns::implementation(&interface.clauses(), 1, &id, &span, &mut refs)?;
    let mut function = super::function(module, "behaviour_info", 1, span, body);
    function.public = true;
    function.native_helper = true;
    function.function_mfa = exnative_expander::quoted::inspect_atom(module)
        .map(|receiver| format!("{receiver}.behaviour_info/1"));
    refs.literal_atoms.insert(module.to_owned());
    refs.literal_atoms.insert(function.name.clone());
    out.project.static_atoms.extend(refs.literal_atoms);
    out.functions.push(function);
    Ok(())
}

fn definition(file: String, module: ExpandedModule) -> Result<Compilation, String> {
    let expanded = Expansion::Modules {
        modules: vec![module],
        aliases: Default::default(),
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
    .map_err(|failure| format!("{file}: {}", failure.0.message))?;
    flow.apply(&mut result.functions, &mut result.references);
    for f in &mut result.functions {
        // Preserve the native adapters for primitive operations.
        f.adapter_fallback = true;
        f.native_helper = true;
        if !f.lifted {
            f.native_frame_file = Some(file.clone());
        }
    }
    Ok(result)
}

pub(super) fn known_module(atom: &str) -> bool {
    exnative_expander::kernel::exports(atom).is_some()
        || ADAPTER_MODULES.iter().any(|(module, ..)| *module == atom)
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
    names.extend(ADAPTER_MODULES.iter().map(|(name, ..)| (*name).to_owned()));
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
    fn supervisor_start_keeps_the_call_site_without_linking_unused_helpers() {
        let plan = |body: &str| {
            let source = format!("defmodule Example do\n def run, do: {body}\nend");
            let compiled = super::super::lower(
                "example.ex",
                &source,
                Some((Library::default(), Default::default())),
            )
            .unwrap();
            assert!(compiled.references.iter().any(|file| {
                file.calls
                    .iter()
                    .any(|(_, _, module)| module == "Elixir.Supervisor")
            }));
            let mut pending = Pending::default();
            pending.request(&compiled.references);
            pending
        };
        for body in [
            "Supervisor.start_link([], strategy: :one_for_one)",
            "Supervisor.start_link(Tree, :arg, [])",
        ] {
            let pending = plan(body);
            assert!(!pending.modules.contains("Elixir.Supervisor"));
            assert!(!pending.helpers.contains(&Helper::Supervisor));
        }
        for body in [
            "Supervisor.stop(self())",
            "{Supervisor.start_link(Tree, :arg, []), &Supervisor.stop/1}",
            "Supervisor.init([], strategy: :one_for_one)",
        ] {
            let pending = plan(body);
            assert!(
                pending.helpers.contains(&Helper::Supervisor)
                    || pending.modules.contains("Elixir.Supervisor")
            );
        }
    }

    #[test]
    fn module_availability_requires_a_definition() {
        let input = r#"
          defmodule Present do
          end
          defmodule Example do
            def names, do: {Present, Missing, :"Elixir.NotDefined", :ordinary}
          end
        "#;
        let compiled = super::super::lower(
            "example.ex",
            input,
            Some((Library::default(), Default::default())),
        )
        .unwrap();
        for &(module, name, arity) in ADAPTER_MODULES {
            let operation = crate::analysis::FunctionId::new(module, name, arity);
            assert!(operation.adapter().is_some(), "{module}.{name}/{arity}");
        }
        let names = available(&Modules::new(), &compiled.references);
        assert!(names.windows(2).all(|pair| pair[0] < pair[1]));
        for name in [
            "Elixir.Example",
            "Elixir.Present",
            "Elixir.Enum",
            "erlang",
            "maps",
        ] {
            assert!(names.iter().any(|module| module == name), "{name}");
        }
        for name in [
            "Elixir.Missing",
            "Elixir.NotDefined",
            "ordinary",
            "Present",
            "exnative_bif",
            "Elixir.erlang",
        ] {
            assert!(names.iter().all(|module| module != name), "{name}");
        }
    }
}

#[test]
fn static_atoms_include_unused_definitions_and_patterns_but_not_text_or_variables() {
    let source = r#"
    defmodule Seeds do
      def main, do: "only_text"
      def unused_export(:only_pattern, only_variable), do: {only_variable, {:only_literal, 1}}
    end
    "#;
    let compiled = super::lower(
        "seeds.ex",
        source,
        Some((Library::default(), Default::default())),
    )
    .unwrap();
    let seeds = compiled.project.static_atoms;
    for atom in [
        "Elixir.Seeds",
        "unused_export",
        "only_pattern",
        "only_literal",
    ] {
        assert!(seeds.iter().any(|name| name == atom), "{atom}");
    }
    for other in ["only_text", "only_variable", "Seeds"] {
        assert!(seeds.iter().all(|name| name != other), "{other}");
    }
}
