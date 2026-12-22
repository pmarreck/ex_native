//! Preserve atom fields in a whole-map replacement. Unlike a Map.put
//! update, a literal drops any field it does not name.
use super::{Analyzer, ExprKind, KeywordAssignment, KeywordNames, TypedExpr};
use std::collections::BTreeMap;

impl Analyzer<'_> {
    pub(super) fn literal_map_write(
        &self,
        entries: &[(TypedExpr, TypedExpr)],
    ) -> Option<KeywordAssignment> {
        let mut fields = KeywordAssignment::default();
        let mut inserted = BTreeMap::new();
        for (key, value) in entries {
            let ExprKind::Atom(name) = &key.kind else {
                return None;
            };
            if !value.ty.is_atom() {
                // An unrelated count or label must not erase the
                // handler. Never use this field for an atom dispatch.
                fields.non_atoms.insert(name.clone());
                continue;
            }
            let atoms = self.shapes.exact_atoms(value.ty);
            inserted.insert(
                Some(name.clone()),
                KeywordNames {
                    unknown: atoms.is_none(),
                    atoms: atoms.cloned().unwrap_or_default(),
                },
            );
        }
        fields.map_insertions = Some(inserted);
        Some(fields)
    }
}
