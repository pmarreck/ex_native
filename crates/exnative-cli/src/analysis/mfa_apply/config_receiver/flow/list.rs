//! Capture pair order before a list layout joins the keys and values.
use super::{ExprKind, Sources, Trace, TypedExpr, insert};
use std::collections::BTreeMap;

impl<'a> Trace<'a, '_> {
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
        if tail.is_none()
            && items.iter().all(|item| {
                item.ty.is_atom()
                    || matches!(
                        self.shapes.get(item.ty),
                        Some(crate::shapes::Shape::ActorPid)
                    )
            })
        {
            // A list of pids can select the actor that receives a message.
            // apply/2 passes keys through a list even in the read-only
            // trace. Keep each position so a lookup can exclude unrelated
            // fields. Writers also need distinct sites for repeated atoms.
            use super::super::sources::Side;
            for (i, item) in items.iter().enumerate() {
                let side = match (i == 0, i + 1 == items.len()) {
                    (true, true) => Side::Both,
                    (true, false) => Side::First,
                    (false, true) => Side::Last,
                    (false, false) => Side::Each,
                };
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
                super::writes::duplicates(&entries, expr.ty.canonical_key(), &mut roots);
            }
            self.entries.insert(std::ptr::from_ref(expr), entries);
        }
        roots
    }
}
