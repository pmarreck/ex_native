//! Lower the Rust expander's module payloads directly to the analyzer's
//! input. This build has no fallback to the Elixir frontend.
mod bindings;
mod bits;
mod branches;
mod closures;
mod debug;
mod delegates;
mod entry;
mod enumerable;
mod explain;
mod exports;
pub(crate) use explain::{explain, source_aliases};
mod call_types;
mod expressions;
mod float_frames;
mod function;
use function::function;
mod handlers;
mod helpers;
mod library;
mod map_paths;
mod on_load;
use expressions::expression;
mod patterns;
mod project;
mod provenance;
pub(crate) use provenance::verify_independent;
#[cfg(test)]
mod protocol_tests;
pub(crate) use project::runtime::{BootValue, BootWrite};
mod receivers;
mod regex;
mod remote;
mod specs;
mod structs;
mod updates;
use crate::diagnostic::{Diagnostic, Span};
use crate::wire::{Function, Implementation};
use exnative_expander::derived_inspect::DerivedInspect;
use exnative_expander::meta::{atom, get, list, triple};
use exnative_expander::{
    Diagnostic as ExpansionError, Expansion, Stop, definitions::expand_file_from,
};
use exnative_syntax::aliases::{references, table::Table};
mod source;
use exnative_syntax::term::{Integer, Term};
use source::{parse, parse_source};
use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::Path;
// Preserve structured source diagnostics across the project loader. Internal
// lowering failures still carry only a frontend message.
#[derive(Debug)]
pub(crate) struct Failure(pub Diagnostic);

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self(Diagnostic::error("EXN-FRONTEND", message))
    }
}

impl From<&str> for Failure {
    fn from(message: &str) -> Self {
        Self::from(message.to_owned())
    }
}

#[derive(Default)]
pub(crate) struct References {
    source: Table,
    tuple_sites: crate::wire::TupleSites,
    pub(crate) boot: std::rc::Rc<[BootWrite]>,
    // Build-time settings are already evaluated. Track the sites that
    // provided them separately from possible startup replacements.
    // Sequence numbers interleave writes from nested imports.
    settings: Vec<(usize, BootWrite)>,
    // Runtime dependencies are separate from source calls. Some calls
    // lower directly to primitives. Captures can link without a call site.
    linked_modules: BTreeSet<String>,
    behaviour_queries: BTreeSet<String>,
    helpers: BTreeSet<helpers::Helper>,
    unicode_conversion: bool,
    exception_message: bool,
    application_metadata: bool,
    definitions: BTreeSet<String>,
    // Keep the raw module atom. Removing the Elixir prefix here would
    // conflate distinct atoms. A macro may generate calls at the same site.
    calls: BTreeSet<(usize, usize, String)>,
    receivers: BTreeSet<(usize, usize, String)>,
    // Conditional results can share their enclosing case's diagnostic
    // location. Retain each alias separately from that source map.
    result_sites: std::collections::BTreeMap<(usize, usize), (usize, usize)>,
    start_tuples: std::collections::BTreeMap<(usize, usize), (usize, usize)>,
    structs: BTreeSet<(usize, usize, String)>,
}

fn expansion_error(file: &str, diagnostic: ExpansionError) -> String {
    let message = diagnostic.message.unwrap_or(diagnostic.reason);
    format!(
        "{file}:{}:{}: {message}",
        diagnostic.line,
        diagnostic.column.unwrap_or(1)
    )
}

fn stopped(file: &str, reason: Stop) -> String {
    match reason {
        Stop::Unsupported(feature) => format!("{file}: unsupported {feature}"),
        Stop::Error(error) => expansion_error(file, error),
        Stop::Raised(error) => match error.detail {
            Some(detail) => expansion_error(file, *detail),
            None => format!("{file}: {} raised during expansion", error.module),
        },
    }
}

fn warning(file: &str, line: u32, column: Option<u32>, message: String) -> Diagnostic {
    let span = Span {
        file: file.to_owned(),
        line,
        column: column.unwrap_or(1),
        end_line: None,
        end_column: None,
    };
    let mut diagnostic = Diagnostic::error("EXN-FRONTEND", message).at(&span);
    diagnostic.severity = "warning".into();
    diagnostic
}

#[derive(Default)]
pub(crate) struct Compilation {
    pub project: crate::wire::Project,
    pub functions: Vec<Function>,
    pub script_entry: Option<crate::wire::ScriptEntry>,
    pub references: Vec<References>,
    pub warnings: Vec<Diagnostic>,
}

pub(crate) fn compile(path: &Path, actor: bool) -> Result<Compilation, Failure> {
    let file = path.to_str().ok_or("source path must be UTF-8")?;
    let (lib, modules) = library::compile()?;
    let mut exports = exports::Exports::default();
    for (_, module) in modules.values() {
        exports.record_library(module);
    }
    let mut result = if path.is_dir() {
        project::compile(path, &lib, exports)?
    } else {
        let text = fs::read_to_string(path).map_err(|e| format!("{file}: {e}"))?;
        lower(file, &text, Some((lib, exports)))?
    };
    result.index_source();
    result.project.available_modules = library::available(&modules, &result.references);
    let metadata = library::link(modules, &mut result, actor)?;
    project::bootstrap(&mut result, file, metadata)?;
    enumerable::add(&mut result.functions);
    if !actor {
        specs::native(&mut result.functions);
    }
    Ok(result)
}

fn lower(
    file: &str,
    text: &str,
    library: Option<(exnative_expander::library::Library, exports::Exports)>,
) -> Result<Compilation, Failure> {
    let helper = library.is_none();
    let (mut forms, diagnostics) = parse_source(file, text)?;
    if !helper {
        crate::explicit_else::check_source(file, &forms)?;
    }
    let tag = entry::extract(file, &mut forms)?;
    let mut refs = Lowering::default();
    refs.report.source.files.push(file.to_owned());
    let mut aliases = references(&forms);
    let mut flow = receivers::Flow::default();
    flow.enter(0, &forms);
    let (forms, entry) = if helper {
        (forms, None)
    } else {
        exnative_expander::scripts::split_script_entry(&forms, file)
            .map_err(|e| source::failure(file, e))?
    };
    let script_entry = if let Some(entry) = entry {
        Some(crate::wire::ScriptEntry {
            module: module_name(&entry.module).to_owned(),
            name: atom(&entry.function)
                .ok_or("invalid script entry")?
                .to_owned(),
        })
    } else {
        None
    };
    let cwd = env::current_dir().map_err(|error| error.to_string())?;
    refs.frame_file = Path::new(file)
        .strip_prefix(&cwd)
        .ok()
        .and_then(Path::to_str)
        .map(str::to_owned);
    let result = if let Some((lib, exports)) = library {
        refs.exports = exports;
        expand_file_from(&forms, file, &cwd, lib)
    } else {
        exnative_expander::definitions::expand_file_with(&forms, file, bundled())
    }
    .map_err(|e| source::failure(file, e))?;
    result.resolve_aliases(&mut aliases);
    refs.report.source.add(0, aliases);
    let mut compilation = translate(file, result, diagnostics, refs, &mut flow, helper)?;
    flow.apply(&mut compilation.functions, &mut compilation.references);
    compilation.script_entry = entry::resolve(file, tag, script_entry, &compilation.functions)?;
    Ok(compilation)
}

fn translate(
    file: &str,
    result: Expansion,
    mut diagnostics: Vec<Diagnostic>,
    mut refs: Lowering,
    flow: &mut receivers::Flow,
    helper: bool,
) -> Result<Compilation, Failure> {
    refs.argument_sites = flow.argument_sites();
    let mut functions = Vec::new();
    let mut on_load = vec![];
    let (mut modules, warnings) = match result {
        Expansion::Modules {
            modules, warnings, ..
        } => (modules, warnings),
        Expansion::Rejected(reason) => return Err(source::rejected(file, reason)),
    };
    if let Some(reason) = warnings.unsupported {
        return Err(format!("{file}: unsupported warning: {reason}").into());
    }
    if !warnings.stdout.is_empty() {
        let mut output = Diagnostic::error(
            "EXN-FRONTEND-OUTPUT",
            format!(
                "stdout: {}",
                String::from_utf8_lossy(&warnings.stdout).trim_end()
            ),
        );
        output.severity = "info".into();
        diagnostics.push(output);
    }
    for w in warnings.list {
        diagnostics.push(warning(
            &w.file,
            w.line as u32,
            w.column.map(|c| c as u32),
            w.message,
        ));
    }
    for w in warnings.macro_warnings {
        diagnostics.push(warning(
            file,
            w.line as u32,
            w.column.map(|c| c as u32),
            w.message.unwrap_or(w.reason),
        ));
    }
    for w in warnings.checker {
        diagnostics.push(warning(
            file,
            w.line as u32,
            w.column.map(|c| c as u32),
            w.message,
        ));
    }
    // Expansion has already run each definition and produced redefinition
    // warnings. Only the last version supplies callable code and structs.
    // Keep expansion failures even when a later definition masks the name.
    let mut seen = BTreeSet::new();
    modules.reverse();
    modules.retain(|module| module.payload.is_err() || seen.insert(module.name.clone()));
    modules.reverse();
    for module in &modules {
        if module.is_protocol() {
            refs.report.helpers.insert(helpers::Helper::ProtocolError);
        }
        refs.exports.record(module);
        // Nested protocol implementations finish before the enclosing
        // module. Collect every struct before lowering their functions.
        let name = if helper {
            let Some(public) = helpers::public_name(&module.name) else {
                continue;
            };
            public
        } else {
            module.name.as_str()
        };
        if !refs.declared.contains_key(name)
            && let Ok(payload) = &module.payload
            && let Some(fields) = exnative_expander::structs::payload_fields(payload)
        {
            refs.declared.insert(name.to_owned(), fields);
            if let Some(derived) = &module.derived_inspect {
                refs.derived_inspect
                    .insert(name.to_owned(), derived.clone());
            }
        }
    }
    let delegates = delegates::Plan::build(&modules);
    refs.source_reducers |= modules.iter().any(|m| enumerable::implementation(&m.name));
    for mut module in modules {
        if helper {
            let Some(public) = helpers::public_name(&module.name) else {
                continue;
            };
            module.name = public.to_owned();
        }
        refs.report.definitions.insert(module.name.clone());
        let payload = module.payload.map_err(|e| source::failure(file, e))?;
        let Some((kind, Term::Map(info), specs)) = triple(&payload) else {
            return Err("invalid expansion".into());
        };
        if atom(kind) != Some("elixir_v1") {
            return Err("unknown module format".into());
        }
        let first_function = functions.len();
        let definitions = info
            .iter()
            .find(|(key, _)| atom(key) == Some("definitions"))
            .and_then(|(_, v)| list(v))
            .ok_or("missing definitions")?;
        let mut signatures = specs::collect(specs, file, definitions)?;
        refs.module.clone_from(&module.name);
        let float_calls = float_frames::Calls::collect(&module.name, definitions);
        refs.reserved.clear();
        for entry in definitions {
            if let Some(signature) = tuple(entry).first()
                && let Some(name) = tuple(signature).first().and_then(atom)
            {
                refs.reserved.insert(name.to_owned());
            }
        }
        let generated = exnative_eval::behaviour::Behaviour::from_specs(specs)
            .map(|interface| interface.definition());
        for definition in definitions.iter().chain(generated.iter()) {
            let [signature, kind, meta, clauses] = tuple(definition) else {
                return Err("invalid definition".into());
            };
            let public = match atom(kind) {
                Some("def") => true,
                Some("defp") => false,
                Some("defmacro" | "defmacrop") => continue,
                _ => return Err("unsupported definition".into()),
            };
            let [name, arity] = tuple(signature) else {
                return Err("invalid signature".into());
            };
            let name = atom(name).ok_or("missing function name")?;
            let arity = number(arity).ok_or("invalid arity")? as usize;
            let module_atom = &module.name;
            let module_id = refs.exports.module_id(module_atom);
            let module = module_id.as_ref();
            let id = format!("{module}.{name}/{arity}");
            let origin = Span {
                file: file.into(),
                line: 1,
                column: 1,
                end_line: None,
                end_column: None,
            };
            let span = location(meta, &origin);
            let clauses = list(clauses).ok_or("invalid clause list")?;
            let constructor = if name == "__struct__" && arity == 1 {
                structs::constructor(meta, clauses, &refs)?
            } else {
                None
            };
            let clauses = constructor
                .as_ref()
                .map_or(clauses, |(clause, _)| std::slice::from_ref(clause));
            flow.definition(module_atom, name, clauses, &refs.exports);
            refs.parent = (name.into(), arity);
            refs.next_anonymous = 0;
            let implementation = patterns::implementation(clauses, arity, &id, &span, &mut refs)?;
            let mut function = function(module_atom, name, arity, span, implementation);
            function.public = public;
            if let Some(relative) = &refs.frame_file
                && closures::ordinary_source(meta, clauses)
            {
                function.native_frame_file = Some(relative.clone());
            }
            function.struct_constructor = constructor.map(|(_, layout)| layout);
            function.direct_float_frame = float_calls.frame(&function);
            function.specs = signatures
                .remove(&(name.to_owned(), arity))
                .unwrap_or_default();
            if matches!(
                function.implementation,
                Some(Implementation::Clauses { .. })
            ) {
                // Identifiers in the analysis graph stay raw. Only the exception
                // text uses Elixir module and remote call spellings.
                let receiver = exnative_expander::quoted::inspect_atom(module_atom)
                    .unwrap_or_else(|| module.to_owned());
                let method =
                    exnative_expander::quoted::remote_name(name).unwrap_or_else(|| name.to_owned());
                function.function_mfa = Some(format!("{receiver}.{method}/{arity}"));
            }
            if let Some(companion) = delegates.lower(&function, &mut refs)? {
                functions.push(companion);
            }
            // Delegation can lift callbacks too. Resolve their names before
            // changing the parent or moving the module’s lifted functions.
            refs.finish_origins();
            functions.push(function);
        }
        if let Some((_, attrs)) = info.iter().find(|(key, _)| atom(key) == Some("attributes"))
            && let Some(callback) = get(attrs, "on_load")
        {
            let [Term::Atom(name), arity] = tuple(callback) else {
                return Err("invalid @on_load callback".into());
            };
            if number(arity) != Some(0) || helper {
                return Err("unsupported @on_load callback".into());
            }
            let check = on_load::check(&module.name, name, &functions[first_function..])?;
            on_load.push(refs.exports.module_id(&module.name).into_owned());
            functions.push(check);
        }
        diagnostics.append(&mut refs.call_warnings);
        float_calls.warnings(&functions[first_function..], &mut diagnostics);
        functions.append(&mut refs.lifted);
        if let std::borrow::Cow::Owned(key) = refs.exports.module_id(&module.name) {
            for function in &mut functions[first_function..] {
                function.module.clone_from(&key);
            }
        }
        bindings::normalize(&mut functions[first_function..], refs.binding_limit);
        refs.next = 0;
    }
    // Atom creation is observable even for functions pruned from the
    // executable. Collect names and literals before selecting an entry.
    for function in &functions {
        refs.literal_atoms
            .extend(function.module_atom.iter().cloned());
        refs.literal_atoms.insert(function.name.clone());
    }
    Ok(Compilation {
        project: crate::wire::Project {
            on_load,
            static_atoms: refs.literal_atoms.into_iter().collect(),
            ..Default::default()
        },
        functions,
        references: vec![refs.report],
        warnings: diagnostics,
        ..Compilation::default()
    })
}

#[derive(Default)]
struct Lowering {
    call_warnings: Vec<Diagnostic>,
    guarded_list: Option<u32>,
    argument_sites: receivers::ArgumentSites,
    exports: exports::Exports,
    literal_atoms: BTreeSet<String>,
    declared: std::collections::BTreeMap<String, structs::Declaration>,
    derived_inspect: std::collections::BTreeMap<String, DerivedInspect>,
    report: References,
    module: String,
    parent: (String, usize),
    next_anonymous: usize,
    origins: closures::Origins,
    frame_file: Option<String>,
    reserved: BTreeSet<String>,
    next: usize,
    literals: std::collections::BTreeMap<u32, call_types::condition::BoundLiteral>,
    directories: std::collections::BTreeMap<u32, remote::Directory>,
    child_modules: std::collections::BTreeMap<u32, remote::ChildTarget>,
    binding_limit: u32,
    source_reducers: bool,
    lifted: Vec<Function>,
    scope: Option<closures::Scope>,
}

fn tuple(term: &Term) -> &[Term] {
    match term {
        Term::Tuple(items) => items,
        _ => &[],
    }
}

fn number(term: &Term) -> Option<u32> {
    match term {
        Term::Integer(Integer::Small(n)) => u32::try_from(*n).ok(),
        _ => None,
    }
}

fn variable(term: &Term) -> Option<u32> {
    let (name, meta, context) = triple(term)?;
    atom(name)?;
    atom(context)?;
    get(meta, "version").and_then(number)
}

fn module_name(name: &str) -> &str {
    name.strip_prefix("Elixir.").unwrap_or(name)
}

fn location(meta: &Term, parent: &Span) -> Span {
    let pos = |key| get(meta, key).and_then(number);
    let closing = |key| {
        get(meta, "closing")
            .and_then(|m| get(m, key))
            .and_then(number)
    };
    let line = pos("line").unwrap_or(parent.line);
    let file = get(meta, "file")
        .or_else(|| get(meta, "keep"))
        .and_then(|location| match tuple(location) {
            [Term::Binary(file), line] if number(line).is_some() => std::str::from_utf8(file).ok(),
            _ => None,
        })
        .unwrap_or(&parent.file);
    Span {
        file: file.to_owned(),
        line,
        column: pos("column").unwrap_or(if line == parent.line {
            parent.column
        } else {
            1
        }),
        end_line: closing("line"),
        end_column: closing("column"),
    }
}

// Only the bootstrap and native helper environments get this loader.
// The user's code cannot require arbitrary files from the compiler.
const LIBRARY: &[(&str, &str)] = include!(env!("EXN_LIBRARY_SOURCES"));

fn bundled() -> exnative_expander::state::Loader {
    exnative_expander::state::Loader(std::rc::Rc::new(|path| {
        if path == "frontend/native_helpers/list_to_string_argument.txt" {
            return Some(
                include_str!("../../../frontend/native_helpers/list_to_string_argument.txt")
                    .to_owned(),
            );
        }
        if path == "frontend/kernel_conditionals.exs" {
            return Some(include_str!("../../../frontend/kernel_conditionals.exs").to_owned());
        }
        LIBRARY
            .iter()
            .find_map(|(file, text)| (*file == path).then(|| (*text).to_owned()))
    }))
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod atom_tests;
