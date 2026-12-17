//! Lower the Rust expander's module payloads directly to the analyzer's
//! input. This build has no fallback to the Elixir frontend.
mod bindings;
mod bits;
mod branches;
mod closures;
mod delegates;
mod enumerable;
mod expressions;
mod float_frames;
mod handlers;
mod helpers;
mod library;
mod map_paths;
use expressions::expression;
mod patterns;
mod project;
mod receivers;
mod regex;
mod specs;
mod structs;
use crate::analysis::{EnvKey, ExprKind, Program};
use crate::diagnostic::{Diagnostic, Span};
use crate::wire::{Function, Implementation};
use exnative_expander::meta::{atom, get, list, triple};
use exnative_expander::{
    Diagnostic as ExpansionError, Expansion, Stop, definitions::expand_file_from,
};
use exnative_syntax::aliases::{Role, references, table::Table};
use exnative_syntax::parse::{Options, ParseError, string_to_quoted_with_warnings};
use exnative_syntax::term::{Integer, Term};
use serde_json::json;
use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::Path;

#[derive(Default)]
pub(crate) struct References {
    source: Table,
    captures: BTreeSet<String>,
    unicode_conversion: bool,
    exception_message: bool,
    definitions: BTreeSet<String>,
    // Keep the raw module atom. Removing the Elixir prefix here would
    // conflate distinct atoms. A macro may generate calls at the same site.
    calls: BTreeSet<(usize, usize, String)>,
    receivers: BTreeSet<(usize, usize, String)>,
    structs: BTreeSet<(usize, usize, String)>,
}

pub(crate) fn explain(program: &Program, files: &[References]) -> serde_json::Result<String> {
    let mut report = serde_json::to_value(&program.reachability)?;
    let mut occurrences = Vec::new();
    for refs in files {
        for (module, facts) in &refs.source.modules {
            for fact in facts {
                let role = match fact.role {
                    Role::Definition => "definition",
                    Role::Call => "call",
                    Role::Struct => "struct",
                    Role::Behaviour => "behaviour",
                    Role::Use => "use",
                    Role::Directive => "directive",
                    Role::Name => "name",
                    Role::Config(_) => "config",
                    Role::Value => "value",
                };
                let confirmed = fact.role == Role::Call
                    && !fact.assumed
                    && fact.site.is_some_and(|(line, column)| {
                        refs.calls.contains(&(line, column, module.clone()))
                    });
                let forwarded = fact.role == Role::Value
                    && !fact.assumed
                    && !fact.typespec
                    && refs
                        .receivers
                        .contains(&(fact.line, fact.column, module.clone()));
                let structure = fact.role == Role::Struct
                    && !fact.assumed
                    && fact.site.is_some_and(|(line, column)| {
                        refs.structs.contains(&(line, column, module.clone()))
                    });
                let path = match &fact.role {
                    Role::Config(path) => Some(path.as_slice()),
                    _ => None,
                };
                let configured = !fact.assumed && path.is_some_and(|path|{
                    let [app,key]=path else{return false};
                    program.application_env.iter().any(|cell|{
                        cell.module_receiver &&
                        matches!(&cell.name,EnvKey::Application(a,k) if a==app && k==key) &&
                        matches!(cell.initial.as_ref().map(|v|&v.kind),Some(ExprKind::Atom(name)) if name==module)
                    })
                });
                occurrences.push(json!({
                    "file":refs.source.files[fact.file], "line":fact.line, "column":fact.column,
                    "atom":module, "role":role, "confirmed_call":confirmed,
                    "receiver_argument":forwarded, "confirmed_struct":structure,
                    "config_path":path, "config_receiver":configured, "assumed":fact.assumed
                }));
            }
        }
    }
    report["source_aliases"] = occurrences.into();
    serde_json::to_string_pretty(&report)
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
        Stop::Raised(name) => format!("{file}: {name} raised during expansion"),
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

pub(crate) fn compile(path: &Path, actor: bool) -> Result<Compilation, String> {
    let file = path.to_str().ok_or("source path must be UTF-8")?;
    let (lib, modules) = library::compile()?;
    let mut result = if path.is_dir() {
        project::compile(path, &lib)?
    } else {
        let text = fs::read_to_string(path).map_err(|e| format!("{file}: {e}"))?;
        lower(file, &text, Some(lib))?
    };
    result.project.available_modules = library::available(&modules, &result.references);
    helpers::link(&mut result, actor)?;
    library::link(modules, &mut result)?;
    enumerable::add(&mut result.functions);
    Ok(result)
}

fn parse(file: &str, text: &str) -> Result<(Term, Vec<Diagnostic>), String> {
    let options = Options {
        columns: true,
        token_metadata: true,
    };
    let (parsed, warnings) = string_to_quoted_with_warnings(text, file, options);
    let forms = parsed.map_err(|error| match error {
        ParseError::Unsupported(reason) => format!("{file}: unsupported syntax: {reason}"),
        ParseError::Syntax(reason) => format!("{file}: syntax error: {reason}"),
    })?;
    let diagnostics: Vec<_> = warnings
        .into_iter()
        .map(|w| warning(file, w.line as u32, w.column.map(|c| c as u32), w.message))
        .collect();
    Ok((forms, diagnostics))
}

fn lower(
    file: &str,
    text: &str,
    library: Option<exnative_expander::library::Library>,
) -> Result<Compilation, String> {
    let helper = library.is_none();
    let (forms, diagnostics) = parse(file, text)?;
    if !helper {
        crate::explicit_else::check_source(file, &forms)?;
    }
    let mut refs = Lowering::default();
    refs.report.source.files.push(file.to_owned());
    refs.report.source.add(0, references(&forms));
    let mut flow = receivers::Flow::default();
    flow.enter(0, &forms);
    let (forms, entry) = if helper {
        (forms, None)
    } else {
        exnative_expander::scripts::split_script_entry(&forms, file)
            .map_err(|e| stopped(file, e))?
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
    let result = if let Some(lib) = library {
        expand_file_from(&forms, file, &cwd, lib)
    } else {
        exnative_expander::definitions::expand_file_with(&forms, file, bundled())
    }
    .map_err(|e| stopped(file, e))?;
    let mut compilation = translate(file, result, diagnostics, refs, &mut flow, helper)?;
    flow.apply(&mut compilation.functions, &mut compilation.references);
    compilation.script_entry = script_entry;
    Ok(compilation)
}

fn translate(
    file: &str,
    result: Expansion,
    mut diagnostics: Vec<Diagnostic>,
    mut refs: Lowering,
    flow: &mut receivers::Flow,
    helper: bool,
) -> Result<Compilation, String> {
    let mut functions = Vec::new();
    let (modules, warnings) = match result {
        Expansion::Modules { modules, warnings } => (modules, warnings),
        Expansion::Rejected(reason) => {
            let mut errors: Vec<_> = reason
                .errors
                .into_iter()
                .map(|e| expansion_error(file, e))
                .collect();
            if let Some(name) = reason.raised {
                errors.push(format!("{file}: {name} raised during expansion"));
            }
            return Err(errors.join("\n"));
        }
    };
    if let Some(reason) = warnings.unsupported {
        return Err(format!("{file}: unsupported warning: {reason}"));
    }
    for w in warnings.list {
        diagnostics.push(warning(
            &w.file,
            w.line as u32,
            w.column.map(|c| c as u32),
            w.message,
        ));
    }
    for w in warnings.missing_require {
        diagnostics.push(warning(
            file,
            w.line as u32,
            w.column.map(|c| c as u32),
            w.message,
        ));
    }
    let delegates = delegates::Plan::build(&modules);
    refs.source_reducers |= modules.iter().any(|m| enumerable::implementation(&m.name));
    for mut module in modules {
        if helper && module.name == "Elixir.ExNative.Std.BadArityError" {
            module.name = "Elixir.BadArityError".into();
        }
        if helper && module.name == "Elixir.ExNative.Std.UnicodeConversionError" {
            module.name = "Elixir.UnicodeConversionError".into();
        }
        if helper
            && !matches!(
                module.name.as_str(),
                "Elixir.ExNative.Native.BinaryDevice"
                    | "Elixir.ExNative.Native.IoRequest"
                    | "Elixir.ExNative.Native.IoOutput"
                    | "Elixir.ExNative.Native.ListUnicode"
                    | "Elixir.ExNative.Native.StringCharlist"
                    | "Elixir.ExNative.Native.UnicodeError"
                    | "Elixir.UnicodeConversionError"
                    | "Elixir.BadArityError"
            )
        {
            continue;
        }
        refs.report.definitions.insert(module.name.clone());
        let payload = module.payload.map_err(|e| stopped(file, e))?;
        if let Some(fields) = exnative_expander::structs::payload_fields(&payload) {
            refs.declared.insert(module.name.clone(), fields);
        }
        let Some((kind, Term::Map(info), specs)) = triple(&payload) else {
            return Err("invalid expansion".into());
        };
        if atom(kind) != Some("elixir_v1") {
            return Err("unknown module format".into());
        }
        let first_function = functions.len();
        let mut signatures = specs::collect(specs, file)?;
        let definitions = info
            .iter()
            .find(|(key, _)| atom(key) == Some("definitions"))
            .and_then(|(_, v)| list(v))
            .ok_or("missing definitions")?;
        refs.module.clone_from(&module.name);
        let float_calls = float_frames::Calls::collect(definitions);
        refs.reserved.clear();
        for entry in definitions {
            if let Some(signature) = tuple(entry).first()
                && let Some(name) = tuple(signature).first().and_then(atom)
            {
                refs.reserved.insert(name.to_owned());
            }
        }
        for definition in definitions {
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
            let module = module_name(module_atom);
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
            flow.definition(module_atom, name, clauses);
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
        functions.append(&mut refs.lifted);
        bindings::normalize(&mut functions[first_function..], refs.binding_limit);
        refs.next = 0;
    }
    Ok(Compilation {
        functions,
        references: vec![refs.report],
        warnings: diagnostics,
        ..Compilation::default()
    })
}

#[derive(Default)]
struct Lowering {
    declared: std::collections::BTreeMap<String, structs::Declaration>,
    report: References,
    module: String,
    parent: (String, usize),
    next_anonymous: usize,
    origins: closures::Origins,
    frame_file: Option<String>,
    reserved: BTreeSet<String>,
    next: usize,
    binding_limit: u32,
    source_reducers: bool,
    lifted: Vec<Function>,
    scope: Option<closures::Scope>,
}

fn function(
    module_atom: &str,
    name: &str,
    arity: usize,
    span: Span,
    implementation: Implementation,
) -> Function {
    Function {
        module: module_name(module_atom).into(),
        module_atom: Some(module_atom.into()),
        name: name.into(),
        arity,
        public: false,
        span,
        implementation: Some(implementation),
        entry_source: None,
        function_mfa: None,
        inspect_ignores_options: false,
        adapter_fallback: false,
        native_helper: false,
        provenance: None,
        // No stock macro can execute on this source path. The compiler's
        // dependency check also excludes precompiled frontend inputs.
        original_macro_expansions: Some(Default::default()),
        direct_float_frame: None,
        native_frame_file: None,
        lifted: false,
        stack_origin: None,
        enumerable_source: None,
        enumerable_reduce_wrapper: false,
        enumerable_completion: None,
        enumerable_origin: None,
        module_params: vec![],
        struct_constructor: None,
        specs: vec![],
    }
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
    Span {
        file: parent.file.clone(),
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
