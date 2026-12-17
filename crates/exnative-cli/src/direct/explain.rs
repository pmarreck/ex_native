//! Connect source occurrences to calls and configuration fields used by the program.
use super::{References, project};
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
                let path = match &fact.role {
                    Role::Config(path) => Some(path.as_slice()),
                    _ => None,
                };
                let configured = !fact.assumed
                    && path.is_some_and(|keys| {
                        project::runtime::active(files, refs, keys, (fact.line, fact.column))
                    })
                    && path.is_some_and(|path| {
                        let [app, key, keys @ ..] = path else {
                            return false;
                        };
                        program.application_env.iter().any(|cell| {
                            cell.module_receivers
                                .get(keys)
                                .is_some_and(|names| names.contains(module))
                                && matches!(&cell.name,EnvKey::Application(a,k) if a==app && k==key)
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
