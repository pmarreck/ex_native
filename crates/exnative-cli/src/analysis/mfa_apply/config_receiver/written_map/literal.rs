//! Preserve atom fields in a whole-map replacement. Unlike a Map.put
//! update, a literal drops any field it does not name.
use super::{Analyzer, ExprKind, KeywordAssignment, KeywordNames, TypedExpr};
use crate::analysis::Type;
use crate::shapes::{Shape, Shapes};
use std::collections::BTreeMap;

pub(in super::super) enum Projection<'a> {
    Fields(&'a BTreeMap<String, Type>),
    NoAtoms,
}

impl<'a> Projection<'a> {
    pub(in super::super) fn layout(shapes: &'a Shapes, ty: Type) -> Option<Self> {
        match shapes.get(ty)? {
            Shape::Map(_, Some(layout)) => Some(Self::Fields(layout)),
            // A homogeneous numeric map may carry no per-key layout.
            // A missing value and a non-atom both take the guarded default.
            Shape::Map(Some((_, value)), None) if value.is_integer() || value.is_float() => {
                Some(Self::NoAtoms)
            }
            _ => None,
        }
    }
}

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
        // A literal supplies each of its atom-valued fields. Joining it
        // with a snapshot must still require presence on both sides.
        for (name, names) in &inserted {
            if let Some(key) = name {
                fields.guaranteed.insert(key.clone(), names.clone());
            }
        }
        fields.map_insertions = Some(inserted);
        Some(fields)
    }
}

// A nested map can replace an entire setting. A field is guaranteed
// only if every possible result supplies it. Trace the original read
// separately to determine which of these atoms reaches dispatch.
impl Analyzer<'_> {
    pub(in super::super) fn projected_map_write(
        &self,
        value: &TypedExpr,
    ) -> Option<KeywordAssignment> {
        let mut fields = None;
        for &ty in self.shapes.alternatives(&value.ty) {
            let mut branch = KeywordAssignment::default();
            let mut inserted = BTreeMap::new();
            match Projection::layout(&self.shapes, ty)? {
                Projection::NoAtoms => branch.any_non_atom = true,
                Projection::Fields(layout) => {
                    for (key, member) in layout {
                        for &part in self.shapes.alternatives(member) {
                            if !part.is_atom() {
                                branch.non_atoms.insert(key.clone());
                                continue;
                            }
                            let atoms = self.shapes.exact_atoms(part);
                            let names = KeywordNames {
                                unknown: atoms.is_none(),
                                atoms: atoms.cloned().unwrap_or_default(),
                            };
                            if member.is_atom() {
                                branch.guaranteed.insert(key.clone(), names.clone());
                            }
                            inserted.insert(Some(key.clone()), names);
                        }
                    }
                }
            }
            branch.map_insertions = Some(inserted);
            match &mut fields {
                None => fields = Some(branch),
                Some(prev) => {
                    super::super::written_keyword::merge(prev, branch);
                }
            }
        }
        fields
    }
}
