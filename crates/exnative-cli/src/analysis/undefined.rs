//! Blame for an unloaded module can suggest a matching public export
//! even when its code was never reachable. Retain only the signatures
//! that an undefined call in this program could ask about.
use super::{Analyzer, BTreeSet, ExprKind};
use crate::analysis::Capability;

pub(super) fn exports(analyzer: &Analyzer<'_>) -> Option<Vec<(String, String, usize)>> {
    let mut needed = analyzer
        .reachability
        .capabilities
        .contains_key(&Capability::UNDEFINED_FUNCTION_MESSAGE);
    let mut names = BTreeSet::new();
    for function in analyzer.lowered.values() {
        function.body.walk(&mut |expr| match &expr.kind {
            ExprKind::UndefinedMfa { function, .. }
            | ExprKind::UndefinedExternalCall { function, .. } => {
                names.insert(function.as_str());
            }
            ExprKind::ErlangAtomRaise { reason, .. } => {
                // A relay can choose :undef at runtime. Its report must
                // still distinguish a loaded module from a missing one.
                needed |= analyzer.shapes.can_be_atom(reason.ty, "undef");
            }
            _ => {}
        });
    }
    if names.is_empty() {
        return needed.then(Vec::new);
    }
    let mut candidates = BTreeSet::new();
    for (id, def) in analyzer.definitions {
        if def.public && !def.lifted && !def.native_helper && names.contains(id.name.as_str()) {
            candidates.insert((
                def.module_atom.as_ref().unwrap_or(&id.module).clone(),
                id.name.clone(),
                id.arity,
            ));
        }
    }
    #[cfg(feature = "independent")]
    for module in &analyzer.project.available_modules {
        if analyzer.project.source_modules.contains(module) {
            continue;
        }
        if let Some((functions, _)) = exnative_expander::kernel::exports(module) {
            for &(name, arity) in functions {
                if names.contains(name) {
                    candidates.insert((module.clone(), name.into(), arity));
                }
            }
        }
    }
    Some(candidates.into_iter().collect())
}
