//! Track lookup defaults independently of the configured field.
//! Evaluating a fallback can have effects even when its value cannot
//! be selected. An atom guard can also reject a present numeric key.
#[cfg(feature = "independent")]
use super::Source;
use super::{ExprKind, Sources, Trace, TypedExpr, lookup};
use std::collections::BTreeMap;
#[cfg(feature = "independent")]
use std::collections::BTreeSet;

impl<'a> Trace<'a, '_> {
    pub(super) fn environment_read(
        &mut self,
        cell: usize,
        expr: &'a TypedExpr,
        vars: &BTreeMap<u32, Sources>,
        subjects: &[Sources],
    ) -> Sources {
        for child in expr.children() {
            self.visit(child, vars, subjects);
        }
        #[cfg(feature = "independent")]
        let site = self.traces_reads(cell).then(|| std::ptr::from_ref(expr));
        #[cfg(not(feature = "independent"))]
        let site = None;
        // get_env/3 eagerly evaluates its default as a case subject.
        // Save its rows for the absent branch only. Evaluating it again
        // would duplicate effects and lose the original alias sites.
        #[cfg(feature = "independent")]
        if self.writes.is_some()
            && let ExprKind::EnvRead {
                absent: Some(absent),
                ..
            } = &expr.kind
            && let ExprKind::CaseValue { subject, steps } = &absent.kind
            && steps.is_empty()
            && let Some(default) = subjects.get(*subject)
        {
            self.record_default(cell, expr, default);
        }
        Sources::from([super::Source::Cell(cell, None, Vec::new(), site)])
    }

    #[cfg(feature = "independent")]
    pub(super) fn record_default(&mut self, cell: usize, expr: &TypedExpr, default: &Sources) {
        if self.writes.is_some() {
            let read = super::writes::WriteSite {
                store: std::ptr::from_ref(expr),
                caller: None,
                heads: None,
            };
            self.fallbacks
                .extend(default.iter().cloned().map(|v| (cell, v, read)));
        }
    }

    pub(super) fn lookup_default(
        &mut self,
        expr: &'a TypedExpr,
        vars: &BTreeMap<u32, Sources>,
        subjects: &[Sources],
    ) -> Sources {
        let (input, key, default) = match &expr.kind {
            ExprKind::KeywordGet {
                list, key, default, ..
            } => (list, key, default),
            ExprKind::MapGet {
                map, key, default, ..
            } => (map, key, default),
            _ => unreachable!(),
        };
        let roots = self.visit(input, vars, subjects);
        let keys = self.visit(key, vars, subjects);
        let mut values = default
            .as_deref()
            .map(|e| self.visit(e, vars, subjects))
            .unwrap_or_default();
        #[cfg(feature = "independent")]
        if self.writes.is_some()
            && matches!(expr.kind, ExprKind::KeywordGet { .. })
            && let Some(choices) = self.keyword_choice(input, key)
        {
            self.endpoints.insert(std::ptr::from_ref(expr), choices);
            return lookup(&roots, &keys, self.paths);
        }
        #[cfg(feature = "independent")]
        if self.writes.is_some()
            && !values.is_empty()
            && matches!(expr.kind, ExprKind::KeywordGet { .. })
            && let Some(names) = self.shapes.exact_atoms(key.ty)
            && !names.is_empty()
        {
            // The fallback is evaluated even if its value cannot
            // be the result. Preserve all effects of visiting it.
            let mut present = std::collections::BTreeSet::new();
            self.definite(self.literal(input).unwrap_or(input), &mut present);
            if names.is_subset(&present) {
                values.clear();
            }
        }
        #[cfg(feature = "independent")]
        if matches!(expr.kind, ExprKind::MapGet { .. })
            && !values.is_empty()
            && self.writes.is_some()
            && key.ty.is_atom()
        {
            // The default was evaluated above. A known field of an
            // immutable configuration map cannot yield that value.
            if let Some(Source::Cell(cell, None, path, _)) =
                roots.first().filter(|_| roots.len() == 1)
                && path.is_empty()
                && let Some(names) = self.shapes.exact_atoms(key.ty)
                && !names.is_empty()
                && self
                    .paths
                    .required
                    .get(cell)
                    .is_some_and(|fields| names.is_subset(fields))
            {
                values.clear();
            } else {
                values = map_defaults(values, &roots, self.shapes.exact_atoms(key.ty), false);
            }
        }
        #[cfg(feature = "independent")]
        if self.writes.is_none()
            && !values.is_empty()
            && matches!(expr.kind, ExprKind::MapGet { .. })
            && default.as_ref().is_some_and(|value| value.ty.is_atom())
            && let Some(name) = self.shapes.singleton_atom(key.ty)
        {
            values = Source::map_fallback(&roots, name, values, self.paths);
        }
        values.extend(lookup(&roots, &keys, self.paths));
        values
    }
}

// Keep the default's effects. Only its contribution to the receiver
// can be discarded after checking every write that reaches this read.
#[cfg(feature = "independent")]
pub(super) fn map_defaults(
    values: Sources,
    roots: &Sources,
    keys: Option<&BTreeSet<String>>,
    guarded: bool,
) -> Sources {
    let Some(Source::Cell(cell, None, path, Some(read))) =
        roots.first().filter(|_| roots.len() == 1)
    else {
        return values;
    };
    if keys.is_some_and(BTreeSet::is_empty) || !path.is_empty() {
        return values;
    }
    values
        .into_iter()
        .map(|mut source| {
            if let Source::Stored(_, Some(origin)) = &mut source {
                origin.record_map_default(*cell, keys, *read, guarded);
            }
            source
        })
        .collect()
}

// An apply/3 receiver can come from a default even when the value
// inserted at a dynamic key is numeric. Check field presence separately
// from which values would be safe to specialize as callback modules.
#[cfg(feature = "independent")]
pub(super) fn startup_field(
    project: &crate::wire::Project,
    entry: &crate::analysis::EnvCell,
    key: &str,
    shapes: &crate::shapes::Shapes,
    reads_startup: bool,
    atom_guard: bool,
) -> Option<bool> {
    if !reads_startup
        && !entry
            .keyword_assignments
            .as_ref()
            .is_some_and(|w| w.updates_same_map)
    {
        return None;
    }
    if let Some(map) = project.startup_map(&entry.name) {
        return Some(map.get(key).is_some_and(|value| {
            if let crate::direct::BootValue::Partial {
                absent, non_atom, ..
            } = value
            {
                return !absent && !(atom_guard && *non_atom);
            }
            !atom_guard || !matches!(value, crate::direct::BootValue::NonAtom)
        }));
    }
    let crate::shapes::Shape::Map(_, Some(fields)) = shapes.get(entry.initial.as_ref()?.ty)? else {
        return None;
    };
    Some(
        fields
            .get(key)
            .is_some_and(|ty| !atom_guard || !(ty.is_integer() || ty.is_float())),
    )
}

#[cfg(feature = "independent")]
impl Source {
    pub(in super::super) fn fetch_defaults(
        payload: &Sources,
        values: Sources,
        guarded: bool,
    ) -> Sources {
        let Some(source) = payload.first() else {
            return values;
        };
        match source {
            Self::FieldParameter(index, 1, path) if path.is_empty() && payload.len() == 1 => values
                .into_iter()
                .map(|value| match value {
                    Self::Stored(_, Some(_)) => {
                        Self::FetchDefault(*index, guarded, Box::new(value))
                    }
                    other => other,
                })
                .collect(),
            Self::Cell(cell, None, path, Some(read)) if path.len() == 1 => {
                // A captured fetch can have multiple finite keys at one
                // read. Keep all of them when deciding if its default
                // can run. Independent snapshots need their own proof.
                let mut keys = Some(BTreeSet::new());
                for input in payload {
                    let Self::Cell(index, None, fields, Some(site)) = input else {
                        return values;
                    };
                    if cell != index || read != site || fields.len() != 1 {
                        return values;
                    }
                    if let Some(name) = fields[0].literal() {
                        if let Some(names) = &mut keys {
                            names.insert(name);
                        }
                    } else {
                        keys = None;
                    }
                }
                let root = Sources::from([Self::Cell(*cell, None, Vec::new(), Some(*read))]);
                map_defaults(values, &root, keys.as_ref(), guarded)
            }
            _ => values,
        }
    }
}

#[cfg(feature = "independent")]
impl Source {
    // Preserve evaluation of the default expression. Only prune its
    // receiver contribution once the map and key are both known.
    pub(in super::super) fn map_fallback(
        roots: &Sources,
        key: &str,
        values: Sources,
        paths: &super::Paths,
    ) -> Sources {
        let Some(root) = roots.first().filter(|_| roots.len() == 1) else {
            return values;
        };
        match root {
            Self::Cell(cell, None, path, _)
                if path.is_empty()
                    && paths
                        .required
                        .get(cell)
                        .is_some_and(|fields| fields.contains(key)) =>
            {
                Sources::new()
            }
            Self::Parameter(map, path) if path.is_empty() => values
                .into_iter()
                .map(|source| match source {
                    Self::Parameter(_, ref path) | Self::Cell(_, None, ref path, _)
                        if path.is_empty() =>
                    {
                        Self::MapFallback {
                            map: *map,
                            key: key.to_owned(),
                            fallback: Box::new(source),
                        }
                    }
                    other => other,
                })
                .collect(),
            _ => values,
        }
    }
}
