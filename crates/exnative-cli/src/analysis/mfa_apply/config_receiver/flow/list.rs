//! Capture pair order before a list layout joins the keys and values.
#[cfg(feature = "independent")]
use super::super::sources::projection::Ordinal;
use super::{ExprKind, Sources, Trace, TypedExpr, insert};
use std::collections::BTreeMap;

impl<'a> Trace<'a, '_> {
    #[cfg(feature = "independent")]
    fn map_pair(&self, item: &TypedExpr) -> bool {
        use crate::shapes::Shape;
        self.shapes.alternatives(&item.ty).iter().any(|&ty| {
            let Some(Shape::Tuple(parts)) = self.shapes.get(ty) else {
                return false;
            };
            let [key, value] = parts.as_slice() else {
                return false;
            };
            key.is_atom()
                && self
                    .shapes
                    .alternatives(value)
                    .iter()
                    .any(|&part| matches!(self.shapes.get(part), Some(Shape::Map(..))))
        })
    }

    // An improper list with an atom terminal lowers to ConsVariants.
    // Keep that final atom after the heads so tl/1 can return it once
    // the last cons has been consumed. It is never itself a cons.
    #[cfg(feature = "independent")]
    pub(super) fn terminated_list(
        &mut self,
        items: &'a [TypedExpr],
        tail: &'a TypedExpr,
        vars: &BTreeMap<u32, Sources>,
        subjects: &[Sources],
    ) -> Sources {
        let mut roots = Sources::new();
        for (i, item) in items.iter().chain([tail]).enumerate() {
            let values = self.visit(item, vars, subjects);
            roots.extend(super::Source::elements(
                Some(Ordinal::new(i, items.len() + 1)),
                values,
            ));
        }
        roots
    }

    #[cfg(feature = "independent")]
    pub(super) fn tail_result(&self, expr: &TypedExpr, roots: Sources) -> Sources {
        if expr.ty.is_atom() {
            super::Source::list_projection(
                &roots,
                Some(crate::analysis::ListEnd::First),
                self.paths,
            )
        } else {
            roots
        }
    }

    pub(super) fn list(
        &mut self,
        expr: &'a TypedExpr,
        vars: &BTreeMap<u32, Sources>,
        subjects: &[Sources],
    ) -> Sources {
        let ExprKind::List { items, tail } = &expr.kind else {
            unreachable!()
        };
        #[cfg(feature = "independent")]
        if items.iter().all(|item| {
            item.ty.is_atom()
                || (tail.is_none()
                    && matches!(
                        self.shapes.get(item.ty),
                        Some(crate::shapes::Shape::ActorPid | crate::shapes::Shape::Map(..))
                    ))
        }) {
            let mut roots = Sources::new();
            // A list of pids can select the actor that receives a message.
            // apply/2 passes keys through a list even in the read-only
            // trace. Keep each position so a lookup can exclude unrelated
            // fields. Writers also need distinct sites for repeated atoms.
            for (i, item) in items.iter().enumerate() {
                let values = self.visit(item, vars, subjects);
                if self.writes.is_some() && item.ty.is_atom() {
                    self.remember_atom(item, &values);
                }
                roots.extend(super::Source::elements(
                    Some(Ordinal::new(i, items.len())),
                    values,
                ));
            }
            let prefix = literal_roots(roots, items.len());
            let Some(rest) = tail else {
                return prefix;
            };
            // The head occupies physical positions before the tail.
            let suffix = self.visit(rest, vars, subjects);
            if self.writes.is_some() {
                let key = std::ptr::from_ref(expr);
                if let Some(known) =
                    super::writes::heads::prefix(&prefix, items.len(), &suffix, self.paths)
                {
                    self.cons.direct.insert(key, known);
                } else {
                    self.cons.direct.remove(&key);
                }
            }
            if let Some(rows) = self.append_positions(&prefix, &suffix) {
                return rows;
            }
            // Atoms cannot shadow a key. Keep the tail's keyword and
            // parameter projections intact when it has no atom layout.
            let mut roots = super::Source::slice(&prefix, false, None, self.paths);
            roots.extend(suffix);
            return roots;
        }
        let mut roots = tail
            .as_ref()
            .map(|t| self.visit(t, vars, subjects))
            .unwrap_or_default();
        let mut entries = Vec::new();
        #[cfg(feature = "independent")]
        let mut batches = Vec::new();
        #[cfg(feature = "independent")]
        let mut alternative_atoms = Vec::new();

        for (row, item) in items.iter().enumerate() {
            #[cfg(not(feature = "independent"))]
            let _ = row;
            if let ExprKind::Tuple(pair) = &item.kind
                && let [key, value] = pair.as_slice()
            {
                let keys = self.visit(key, vars, subjects);
                let fields = self.visit(value, vars, subjects);
                entries.push((keys, fields));
            } else {
                let values = self.visit(item, vars, subjects);
                #[cfg(feature = "independent")]
                if self.writes.is_none()
                    && matches!(self.shapes.get(item.ty),
                        Some(crate::shapes::Shape::Tuple(fields))
                        if fields.len()==2 && fields[0].is_atom())
                {
                    use super::super::sources::field;
                    entries.push((field(0, &values), field(1, &values)));
                    continue;
                }
                #[cfg(feature = "independent")]
                if self.writes.is_some() && item.ty.is_atom() {
                    self.remember_atom(item, &values);
                    // Plain atoms next to a pair still occupy a physical
                    // slot. They contribute no keyword lookup.
                    alternative_atoms.push((row, values));
                    entries.push((Sources::new(), Sources::new()));
                    continue;
                }
                #[cfg(feature = "independent")]
                if self.writes.is_some() && self.map_pair(item) {
                    // The pair may already have been evaluated in a binding.
                    // Project its fields without revisiting its expression.
                    use super::super::sources::field;
                    // A binding can return a pair on one path and a
                    // module atom on another. Tuple projections lose the
                    // atom, which a separate list pattern can still use.
                    let (atoms, pair): (Sources, Sources) =
                        values.into_iter().partition(|source| {
                            matches!(source, super::Source::Stored(..) | super::Source::Cell(..))
                        });
                    if !atoms.is_empty() {
                        alternative_atoms.push((row, atoms));
                    }
                    entries.push((field(0, &pair), field(1, &pair)));
                    continue;
                }
                #[cfg(feature = "independent")]
                if self.writes.is_some() && self.shapes.is_list_domain(item.ty) {
                    batches.push((item, values));
                }
                #[cfg(not(feature = "independent"))]
                let _ = values;
            }
        }
        #[cfg(feature = "independent")]
        if !batches.is_empty() {
            roots.extend(super::Source::batch(
                expr.ty.canonical_key(),
                self.join(&batches),
            ));
        }
        #[cfg(feature = "independent")]
        if tail.is_none() {
            // Non-pair data also consumes positions in a mixed list.
            for (row, atoms) in alternative_atoms {
                roots.extend(super::Source::elements(
                    Some(Ordinal::new(row, items.len())),
                    atoms,
                ));
            }
        }
        // Keep the named and physical views separate. A prepended
        // keyword pair shadows the old name but preserves its position.
        #[cfg(feature = "independent")]
        if self.writes.is_none() && entries.len() == items.len() && !entries.is_empty() {
            use super::Source;
            let rows: Vec<_> = items
                .iter()
                .zip(&entries)
                .map(|(item, (keys, fields))| {
                    Source::local_pair(item.ty.canonical_key(), keys, fields)
                })
                .collect();
            if tail.is_none() {
                roots.insert(Source::LocalPairs(rows.into()));
            } else {
                Source::prepend_pairs(&mut roots, rows, self.paths.max_list);
            }
        }
        // A keyword lookup chooses the first match. A map
        // collector consumes the very same list in forward order.
        for (keys, fields) in entries.iter().rev() {
            roots = insert(roots, keys, fields.clone(), expr.ty.canonical_key());
        }
        if tail.is_none() && entries.len() == items.len() && !entries.is_empty() {
            #[cfg(feature = "independent")]
            if self.writes.is_some() {
                super::writes::duplicates(&entries, expr.ty.canonical_key(), &mut roots);
                // Preserve physical positions in addition to the first
                // and last occurrence used by name-based selectors.
                for (i, (keys, fields)) in entries.iter().enumerate() {
                    // A parameter can supply a map at the call site.
                    // Delay the field projection through substitution.
                    if !self.map_pair(&items[i])
                        && !fields
                            .iter()
                            .any(|v| matches!(v, super::Source::Member(..)))
                    {
                        continue;
                    }
                    let pair = insert(
                        Sources::new(),
                        keys,
                        fields.clone(),
                        expr.ty.canonical_key(),
                    );
                    roots.extend(super::Source::elements(
                        Some(Ordinal::new(i, items.len())),
                        pair,
                    ));
                }
            }
            self.entries.insert(std::ptr::from_ref(expr), entries);
        }
        #[cfg(feature = "independent")]
        if tail.is_none() {
            return literal_roots(roots, items.len());
        }
        roots
    }
}

// Even a list of integers or strings can be the shorter arm of a
// branch. Its length determines whether a default is reachable.
#[cfg(feature = "independent")]
pub(super) fn literal_roots(mut roots: Sources, len: usize) -> Sources {
    if roots.is_empty() {
        roots.insert(super::Source::ListLength(len));
    }
    roots
}

#[cfg(feature = "independent")]
pub(super) type Choices = std::sync::Arc<[crate::analysis::Type]>;

#[cfg(feature = "independent")]
impl<'a> Trace<'a, '_> {
    // Only return a summary if every possible result is a proper list
    // with a known endpoint or an explicitly supplied fallback. Do not
    // evaluate conditions, helpers or default expressions a second time.
    pub(super) fn endpoint_choices(
        &self,
        list: &'a TypedExpr,
        end: crate::analysis::ListEnd,
        default: Option<&TypedExpr>,
    ) -> Option<(Choices, bool)> {
        let mut choices = Vec::new();
        let mut uses_default = false;
        for value in self.alternatives(list)? {
            let ExprKind::List { items, tail: None } = &value.kind else {
                return None;
            };
            let selected = match end {
                crate::analysis::ListEnd::First => items.first(),
                crate::analysis::ListEnd::Last => items.last(),
            };
            uses_default |= selected.is_none();
            let ty = selected.or(default)?.ty;
            if !ty.is_atom() {
                return None;
            }
            choices.push(ty);
        }
        (!choices.is_empty()).then(|| (choices.into(), uses_default))
    }

    // The list and its index may both branch. Walk lowered results
    // only, without evaluating a condition or a fallback twice.
    pub(super) fn alternatives(&self, expr: &'a TypedExpr) -> Option<Vec<&'a TypedExpr>> {
        let mut pending = vec![self.literal(expr).unwrap_or(expr)];
        let mut results = Vec::new();
        while let Some(value) = pending.pop() {
            let value = self.literal(value).unwrap_or(value);
            match &value.kind {
                ExprKind::Case { clauses, .. } => {
                    pending.extend(clauses.iter().map(|c| &c.body));
                }
                ExprKind::Cond(clauses) => {
                    pending.extend(
                        super::clauses::conditions(self.shapes, clauses)
                            .filter_map(|(_, result)| result),
                    );
                }
                ExprKind::Block(items) => pending.push(items.last()?),
                _ => results.push(value),
            }
        }
        Some(results)
    }

    pub(super) fn endpoint(
        &mut self,
        expr: &'a TypedExpr,
        list: &'a TypedExpr,
        end: crate::analysis::ListEnd,
        default: Option<&'a TypedExpr>,
        vars: &BTreeMap<u32, Sources>,
        subjects: &[Sources],
    ) -> Sources {
        // Both arguments run, even if the fallback cannot be returned.
        let roots = self.visit(list, vars, subjects);
        let fallback = default.map(|other| self.visit(other, vars, subjects));
        let mut values = super::Source::list_projection(&roots, Some(end), self.paths);
        if let Some((types, uses_default)) = self.endpoint_choices(list, end, default) {
            if self.writes.is_some() {
                self.endpoints.insert(std::ptr::from_ref(expr), types);
            }
            if !uses_default {
                return values;
            }
        }
        // A projection with no tracked elements normally contributes
        // an unknown source. When every list is provably empty only
        // the fallback can be returned. Keep both operands' effects.
        let Some(fallback) = fallback else {
            return values;
        };
        if !roots.is_empty() {
            if roots.iter().all(|root| root.guarantees_item(self.paths, 0)) {
                return values;
            }
            if values.len() == 1
                && values.contains(&super::Source::Unknown)
                && roots.iter().all(|root| root.proven_empty(self.paths))
            {
                return fallback;
            }
        }
        values.extend(fallback);
        values
    }
}

#[cfg(feature = "independent")]
impl super::Summary<'_> {
    pub(super) fn atom_choices(
        &self,
        expr: &TypedExpr,
        ty: crate::analysis::Type,
    ) -> Option<Choices> {
        self.endpoints
            .get(&std::ptr::from_ref(expr))
            .cloned()
            .or_else(|| ty.is_atom().then(|| Choices::from([ty])))
    }
}

// Keyword.get and Keyword.fetch! use the first matching pair. A bare
// atom can occupy a list position without contributing any key. A
// possible earlier match with an unknown value prevents refinement.
#[cfg(feature = "independent")]
impl<'a> Trace<'a, '_> {
    pub(super) fn keyword_choice(&self, input: &'a TypedExpr, key: &TypedExpr) -> Option<Choices> {
        let sought = self.shapes.singleton_atom(key.ty)?;
        let ExprKind::List { items, tail: None } = &self.literal(input)?.kind else {
            return None;
        };
        let mut choices = Vec::new();
        for item in items {
            if self.shapes.lacks_tuple_key(item.ty) {
                continue;
            }
            let ExprKind::Tuple(pair) = &item.kind else {
                return None;
            };
            let [key, value] = pair.as_slice() else {
                return None;
            };
            if !key.ty.is_atom() {
                return None;
            }
            if self.shapes.can_be_atom(key.ty, sought) {
                if !value.ty.is_atom() {
                    return None;
                }
                choices.push(value.ty);
                if self.shapes.singleton_atom(key.ty) == Some(sought) {
                    return Some(choices.into());
                }
            }
        }
        None
    }
}

#[cfg(feature = "independent")]
impl Trace<'_, '_> {
    fn remember_atom(&mut self, item: &TypedExpr, values: &Sources) {
        if let Some(atoms) = self.list_atoms.as_mut() {
            atoms
                .entry(std::ptr::from_ref(item))
                .or_default()
                .extend(values.iter().cloned());
        }
    }
}
