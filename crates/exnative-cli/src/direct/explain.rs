//! Connect source occurrences to calls and configuration fields used by the program.
use super::{References, project};
use crate::analysis::{EnvKey, Program};
use exnative_syntax::aliases::Role;
use serde_json::json;
pub(crate) fn explain(program: &Program, files: &[References]) -> serde_json::Result<String> {
    let mut report = serde_json::to_value(&program.reachability)?;
    report["source_aliases"] = source_aliases(program, files).into();
    serde_json::to_string_pretty(&report)
}

// The same table accompanies emitted source and the interactive report.
// Keep it separate from runtime metadata and generated Rust.
pub(crate) fn source_aliases(program: &Program, files: &[References]) -> Vec<serde_json::Value> {
    let mut occurrences = Vec::new();
    let written: std::collections::BTreeSet<_> = program
        .application_env
        .iter()
        .flat_map(|cell| &cell.written_receivers)
        .chain(&program.local_dispatch.origins)
        .map(|atom| {
            (
                atom.file.as_str(),
                atom.line,
                atom.column,
                atom.name.as_str(),
            )
        })
        .collect();
    // A tuple may carry the same module atom as data. Only the first
    // element of a startup tuple actually selected by a supervisor plan
    // acts as a receiver. Keep the file in the join for Mix projects.
    let mut startups = std::collections::BTreeSet::new();
    for function in program.functions.values() {
        function.body.walk(&mut |expr| {
            if let crate::analysis::ExprKind::SupervisorStart(plan) = &expr.kind {
                for child in &plan.children {
                    for (span, module) in child.arguments.startup_sites() {
                        startups.insert((
                            span.file.as_str(),
                            span.line as usize,
                            span.column as usize,
                            module.as_str(),
                        ));
                    }
                }
            }
        });
    }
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
                    && (written.contains(&(
                        refs.source.files[fact.file].as_str(),
                        fact.line,
                        fact.column,
                        module.as_str(),
                    )) || refs
                        .result_sites
                        .get(&(fact.line, fact.column))
                        .is_some_and(|&(line, column)| {
                            written.contains(&(
                                refs.source.files[fact.file].as_str(),
                                line,
                                column,
                                module.as_str(),
                            ))
                        })
                        || refs
                            .receivers
                            .contains(&(fact.line, fact.column, module.clone()))
                        || refs
                            .start_tuples
                            .get(&(fact.line, fact.column))
                            .is_some_and(|&(line, column)| {
                                startups.contains(&(
                                    refs.source.files[fact.file].as_str(),
                                    line,
                                    column,
                                    module.as_str(),
                                ))
                            }));
                let structure = fact.role == Role::Struct
                    && !fact.assumed
                    && fact.site.is_some_and(|(line, column)| {
                        refs.structs.contains(&(line, column, module.clone()))
                    });
                let site = (fact.line, fact.column);
                let receives = |path: &[String]| {
                    let [app, key, keys @ ..] = path else {
                        return false;
                    };
                    if fact.assumed {
                        return false;
                    }
                    let Some(cell) = program.application_env.iter().find(|cell| {
                        matches!(&cell.name, EnvKey::Application(a, k) if a == app && k == key)
                    }) else {return false};
                    if cell.replaced_defaults.contains(keys) {
                        return false;
                    }
                    if !cell
                        .module_receivers
                        .get(keys)
                        .is_some_and(|names| names.contains(module))
                    {
                        return false;
                    }
                    if let Some(rows) = cell.map_rows.get(keys)
                        && let Some((owner, write)) =
                            project::runtime::last_setting(files, &path[..2])
                        && std::ptr::eq(owner, refs)
                        && let Some((row, None)) = write.element_sites.get(&site)
                    {
                        return rows.contains(row);
                    }
                    // A winning keyword list may contain several aliases
                    // at one key path. Use the selected row within that list.
                    if let Some(rows) = cell.keyword_receivers.get(keys) {
                        return project::runtime::keyword_active(files, refs, path, site, rows);
                    }
                    project::runtime::active(files, refs, path, site)
                };
                // Inside a configuration expression (for example Keyword.put)
                // the parser knows the enclosing setting. Only the loader
                // knows which nested field receives this particular alias.
                let selected = || {
                    refs.boot.iter().chain(refs.settings.iter().map(|(_, write)| write)).find_map(|write| {
                        if !fact.assumed && let Some(field) = write.element_sites.get(&site)
                            && let [app, key] = write.path.as_slice()
                            && project::runtime::last_setting(files, &write.path).is_some_and(|(_, w)| std::ptr::eq(w, write))
                            && program.application_env.iter().any(|cell| {
                                matches!(&cell.name, EnvKey::Application(a, k) if a == app && k == key)
                                    && cell.element_receivers.get(field) == Some(module)
                            })
                        { return Some(write.path.as_slice()); }
                        let names = write.value.source_atoms()?;
                        let from_here = names
                            .iter()
                            .any(|(name, at)| name == module && *at == Some(site));
                        (from_here && receives(&write.path)).then_some(write.path.as_slice())
                    })
                };
                let (path, configured) = match &fact.role {
                    Role::Config(path) => match selected() {
                        Some(actual) => (Some(actual), true),
                        None => (Some(path.as_slice()), receives(path)),
                    },
                    Role::Value => {
                        let path = selected();
                        (path, path.is_some())
                    }
                    _ => (None, false),
                };
                occurrences.push(json!({
                    "file":refs.source.files[fact.file], "line":fact.line, "column":fact.column,
                    "atom":module, "role":role, "confirmed_call":confirmed,
                    "receiver_argument":forwarded, "confirmed_struct":structure,
                    "config_path":path, "config_receiver":configured, "assumed":fact.assumed
                }));
            }
        }
    }
    occurrences
}
