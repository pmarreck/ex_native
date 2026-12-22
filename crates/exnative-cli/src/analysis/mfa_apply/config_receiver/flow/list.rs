//! Capture pair order before a list layout joins the keys and values.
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

    pub(super) fn list(
        &mut self,
        expr: &'a TypedExpr,
        vars: &BTreeMap<u32, Sources>,
        subjects: &[Sources],
    ) -> Sources {
        let ExprKind::List { items, tail } = &expr.kind else {
            unreachable!()
        };
        let mut roots = tail
            .as_ref()
            .map(|t| self.visit(t, vars, subjects))
            .unwrap_or_default();
        let mut entries = Vec::new();
        #[cfg(feature = "independent")]
        let mut batches = Vec::new();
        #[cfg(feature = "independent")]
        let mut alternative_atoms = Vec::new();
        #[cfg(feature = "independent")]
        if tail.is_none()
            && items.iter().all(|item| {
                item.ty.is_atom()
                    || matches!(
                        self.shapes.get(item.ty),
                        Some(crate::shapes::Shape::ActorPid | crate::shapes::Shape::Map(..))
                    )
            })
        {
            // A list of pids can select the actor that receives a message.
            // apply/2 passes keys through a list even in the read-only
            // trace. Keep each position so a lookup can exclude unrelated
            // fields. Writers also need distinct sites for repeated atoms.
            for (i, item) in items.iter().enumerate() {
                let side = side(i, items.len());
                let values = self.visit(item, vars, subjects);
                roots.extend(super::Source::elements(side, Some(i), values));
            }
            return roots;
        }
        for item in items {
            if let ExprKind::Tuple(pair) = &item.kind
                && let [key, value] = pair.as_slice()
            {
                let keys = self.visit(key, vars, subjects);
                let fields = self.visit(value, vars, subjects);
                entries.push((keys, fields));
            } else {
                let values = self.visit(item, vars, subjects);
                #[cfg(feature = "independent")]
                if self.writes.is_some() && item.ty.is_atom() {
                    // Plain atoms next to a pair still occupy a physical
                    // slot. They contribute no keyword lookup.
                    alternative_atoms.push((entries.len(), values));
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
                        alternative_atoms.push((entries.len(), atoms));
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
        // A keyword lookup chooses the first match. A map
        // collector consumes the very same list in forward order.
        for (keys, fields) in entries.iter().rev() {
            roots = insert(roots, keys, fields.clone(), expr.ty.canonical_key());
        }
        if tail.is_none() && entries.len() == items.len() && !entries.is_empty() {
            #[cfg(feature = "independent")]
            if self.writes.is_some() {
                for (row, atoms) in alternative_atoms {
                    roots.extend(super::Source::elements(
                        side(row, entries.len()),
                        Some(row),
                        atoms,
                    ));
                }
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
                    let side = side(i, entries.len());
                    let pair = insert(
                        Sources::new(),
                        keys,
                        fields.clone(),
                        expr.ty.canonical_key(),
                    );
                    roots.extend(super::Source::elements(side, Some(i), pair));
                }
            }
            self.entries.insert(std::ptr::from_ref(expr), entries);
        }
        roots
    }
}

#[cfg(feature = "independent")]
fn side(row: usize, count: usize) -> super::super::sources::Side {
    use super::super::sources::Side;
    match (row == 0, row + 1 == count) {
        (true, true) => Side::Both,
        (true, false) => Side::First,
        (false, true) => Side::Last,
        (false, false) => Side::Each,
    }
}
