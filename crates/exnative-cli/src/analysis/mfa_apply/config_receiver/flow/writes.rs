//! Resolve a written keyword value before tracing reads. The joined list
//! element layout loses the association between each key and its value.
//! Reuse call and clause summaries so a helper can supply either one.
use super::super::sources::{Key, Side};
use super::{ExprKind, Paths, Project, Source, Sources, Trace, TypedExpr};
use crate::analysis::Program;
use std::collections::{BTreeMap, BTreeSet};

pub(super) type Writes = BTreeSet<(usize, Source)>;

impl<'a> Trace<'a, '_> {
    pub(super) fn record(&mut self, cell: usize, values: Sources) {
        if let Some(writes) = &mut self.writes {
            writes.extend(
                values
                    .into_iter()
                    .filter(|v| !matches!(v, Source::Unknown))
                    .map(|v| (cell, v)),
            );
        }
    }

    pub(super) fn write(
        &mut self,
        expr: &'a TypedExpr,
        vars: &BTreeMap<u32, Sources>,
        subjects: &[Sources],
    ) -> bool {
        // The controller stores argument references, while a direct
        // update carries the same expressions inline. Visit each once.
        let (action, arguments) = match &expr.kind {
            ExprKind::EnvironmentCall(call) => (&call.action.kind, call.arguments.as_slice()),
            kind => (kind, &[][..]),
        };
        if !matches!(
            action,
            ExprKind::EnvWrite { .. } | ExprKind::EnvBatchWrite { .. }
        ) {
            return false;
        }
        let inputs: Vec<_> = arguments
            .iter()
            .map(|arg| self.visit(arg, vars, subjects))
            .collect();
        let mut store = |cell, value: &'a TypedExpr| {
            let sources = match value.kind {
                ExprKind::EnvironmentArgument { index, .. } => inputs[index].clone(),
                _ => self.visit(value, vars, subjects),
            };
            self.record(cell, sources);
        };
        match action {
            ExprKind::EnvWrite {
                cell,
                value: Some(value),
                ..
            } => store(*cell, value),
            ExprKind::EnvBatchWrite { cells, values, .. } => {
                for ((cell, _), value) in cells.iter().zip(values) {
                    store(*cell, value)
                }
            }
            _ => (),
        }
        true
    }
}
pub(super) fn include(program: &Program, project: &Project, paths: Paths) -> Paths {
    let cells = &program.application_env;
    let shapes = &program.shapes;
    let mut paths = paths.with_application_writes(cells, shapes);
    if !cells.iter().any(|cell| cell.written_by_application) {
        return paths;
    }
    let summaries = super::summary::summaries(shapes, &program.functions, &paths, Some(project));
    let writes: Writes = summaries
        .values()
        .flat_map(|s| s.writes.iter().cloned())
        .collect();
    let mut dynamic = Vec::new();
    let mut duplicates = Vec::new();
    for (cell, source) in &writes {
        if !cells[*cell].written_by_application {
            continue;
        }
        let mut keys = Vec::new();
        let mut leaf = source;
        let mut side = Side::Both;
        while let Source::Member(key, _, next, endpoint) = leaf {
            if *endpoint != Side::Both {
                side = *endpoint;
            }
            keys.push(key);
            leaf = next;
        }
        // Parameter keys and values are instantiated at their call sites.
        if !keys.is_empty()
            && let Source::Stored(ty, _) = leaf
        {
            if let Some(names) = keys
                .iter()
                .map(|k| match k {
                    Key::Literal(s) => Some(s.clone()),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()
            {
                if side == Side::Both {
                    paths.written_value(*cell, names, ty.ty(), shapes, &mut Vec::new());
                } else {
                    duplicates.push((*cell, names, ty.ty(), side));
                }
            } else if !keys.iter().any(|k| matches!(k, Key::Parameter(_))) {
                dynamic.push((*cell, keys, ty.ty()));
            }
        }
    }
    // A computed atom can hit a field even if the startup configuration
    // never mentioned it. Include paths named only at the consumer.
    if !dynamic.is_empty() {
        let mut candidates = paths.application_fields();
        for summary in summaries.values() {
            for source in summary.receivers.keys() {
                if let Source::Cell(cell, _, path) = source
                    && let Some(names) =
                        path.iter().map(|k| k.literal()).collect::<Option<Vec<_>>>()
                {
                    candidates.insert((*cell, names));
                }
            }
        }
        for (cell, keys, ty) in dynamic {
            for (candidate, names) in &candidates {
                if cell == *candidate
                    && keys.len() == names.len()
                    && keys.iter().zip(names).all(|(k, n)| match k {
                        Key::Literal(s) => s == n,
                        Key::Any => true,
                        Key::Parameter(_) => false,
                    })
                {
                    paths.written_value(cell, names.clone(), ty, shapes, &mut Vec::new());
                }
            }
        }
    }
    // Ordinary writes can run conditionally. Both projections also
    // include startup values and writes with only one occurrence.
    for (cell, names, ty, side) in &duplicates {
        if *side == Side::Last {
            paths.collect_last(*cell, names, *ty, shapes);
        }
    }
    for (cell, names, ty, side) in duplicates {
        if side == Side::First {
            paths.written_value(cell, names, ty, shapes, &mut Vec::new());
        }
    }
    paths
}

// Fold in both directions only for lists containing repeated literal
// atom keys. Retain the endpoints through parameter substitution.
pub(super) fn duplicates(
    entries: &[(Sources, Sources)],
    layout: crate::shapes::TypeKey,
    roots: &mut Sources,
) {
    let mut seen = BTreeSet::new();
    let mut repeated = BTreeSet::new();
    for (keys, _) in entries {
        let Some(Source::Stored(_, Some(name))) = keys.first().filter(|_| keys.len() == 1) else {
            return;
        };
        if !seen.insert(name) {
            repeated.insert(name);
        }
    }
    if repeated.is_empty() {
        return;
    }
    let mut last = Sources::new();
    for (keys, fields) in entries {
        last = super::insert(last, keys, fields.clone(), layout);
    }
    let duplicate = |value: &Source| matches!(value, Source::Member(Key::Literal(name), ..) if repeated.contains(name));
    *roots = std::mem::take(roots)
        .into_iter()
        .map(|v| {
            if duplicate(&v) {
                v.on_side(Side::First)
            } else {
                v
            }
        })
        .collect();
    roots.extend(
        last.into_iter()
            .filter(duplicate)
            .map(|v| v.on_side(Side::Last)),
    );
}
