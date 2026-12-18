//! Connect source occurrences to calls and configuration fields used by the program.
use super::{BootValue, References, project};
use crate::analysis::{EnvKey, Program};
use exnative_syntax::aliases::Role;
use serde_json::json;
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
                let site = (fact.line, fact.column);
                let receives = |path: &[String]| {
                    let [app, key, keys @ ..] = path else {
                        return false;
                    };
                    !fact.assumed
                        && project::runtime::active(files, refs, path, site)
                        && program.application_env.iter().any(|cell| {
                            matches!(&cell.name, EnvKey::Application(a, k) if a == app && k == key)
                                && cell
                                    .module_receivers
                                    .get(keys)
                                    .is_some_and(|names| names.contains(module))
                        })
                };
                // Inside a configuration expression (for example Keyword.put)
                // the parser knows the enclosing setting. Only the loader
                // knows which nested field receives this particular alias.
                let selected = || {
                    refs.boot.iter().chain(refs.settings.iter().map(|(_, write)| write)).find_map(|write| {
                        if !fact.assumed && let Some(field) = write.pair_sites.get(&site)
                            && let [app, key] = write.path.as_slice()
                            && project::runtime::last_setting(files, &write.path).is_some_and(|(_, w)| std::ptr::eq(w, write))
                            && program.application_env.iter().any(|cell| {
                                matches!(&cell.name, EnvKey::Application(a, k) if a == app && k == key)
                                    && cell.pair_receivers.get(field) == Some(module)
                            })
                        { return Some(write.path.as_slice()); }
                        let BootValue::Choices(names) = &write.value else {
                            return None;
                        };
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
    report["source_aliases"] = occurrences.into();
    serde_json::to_string_pretty(&report)
}
