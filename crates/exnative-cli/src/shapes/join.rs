//! Each runtime variant can carry several different atom refinements.
//! Their join loses correlations between fields but must retain every
//! possible input. A recursive name is nominal and joins only with itself.
use super::{Repr, Shape, ShapeLayout, Shapes, Type, TypeKey};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct Members {
    variants: BTreeMap<Repr, (Type, Option<BTreeSet<String>>)>,
    pending: Vec<(Repr, Type)>,
}

impl Members {
    pub(super) fn insert(&mut self, repr: Repr, member: Type, tags: Option<BTreeSet<String>>) {
        use std::collections::btree_map::Entry;
        match self.variants.entry(repr) {
            Entry::Vacant(slot) => {
                slot.insert((member, tags));
            }
            Entry::Occupied(mut slot) => {
                let (prior, previous) = slot.get_mut();
                if prior.canonical_key() != member.canonical_key() {
                    self.pending.push((repr, member));
                }
                match (previous.as_mut(), tags) {
                    (Some(previous), Some(tags)) => previous.extend(tags),
                    (_, None) => *previous = None,
                    (None, Some(_)) => {}
                }
            }
        }
    }

    // Defer the joins until the input types no longer borrow the shape table.
    pub(super) fn finish(
        mut self,
        shapes: &mut Shapes,
    ) -> BTreeMap<Repr, (Type, Option<BTreeSet<String>>)> {
        let mut memo = BTreeMap::new();
        for (repr, right) in self.pending {
            let (left, _) = self.variants.get_mut(&repr).unwrap();
            *left = shapes.join_fields(*left, right, &mut memo);
        }
        self.variants
    }
}

impl Shapes {
    fn join_fields(
        &mut self,
        left: Type,
        right: Type,
        memo: &mut BTreeMap<(TypeKey, TypeKey), Type>,
    ) -> Type {
        let key = (left.canonical_key(), right.canonical_key());
        if key.0 == key.1 {
            return left;
        }
        if let Some(&joined) = memo.get(&key) {
            return joined;
        }
        assert!(self.same_repr(left, right));
        let joined = match (left, right) {
            (Type::Atom(a), Type::Atom(b)) => Type::Atom(self.atoms.join(a, b)),
            (Type::Shape(a), Type::Shape(b)) => {
                // Equal storage keys establish identical field order and
                // non-type metadata. Use the interner's exhaustive traversal
                // for both sides so new shape fields cannot be missed here.
                let layout = self.shapes[a.0].clone();
                let mut fields = Vec::new();
                self.shapes[b.0].shape.project(|ty| fields.push(ty));
                let mut fields = fields.into_iter();
                let merged = layout.map_fields(|ty| {
                    let other = fields.next().expect("matching layout field");
                    self.join_fields(ty, other, memo)
                });
                assert!(fields.next().is_none());
                self.intern_layout(merged)
            }
            _ => unreachable!("distinct scalars only share storage for atom sets"),
        };
        memo.insert(key, joined);
        joined
    }
}

impl ShapeLayout {
    // Tuple tag evidence is indexed by the original semantic type, which
    // changes when we join facts or discard them at a call boundary.
    fn map_fields(mut self, field: impl FnMut(Type) -> Type) -> Self {
        let merged = self.shape.project(field);
        if let (Shape::Union(original), Shape::Union(updated)) = (&self.shape, &merged) {
            self.tuple_tags = original
                .iter()
                .zip(updated)
                .filter_map(|(old, new)| {
                    self.tuple_tags
                        .get(&old.canonical_key())
                        .map(|tags| (new.canonical_key(), tags.clone()))
                })
                .collect();
        }
        self.shape = merged;
        self
    }
}

impl Shapes {
    /// One body serves all calls with the same storage and specialization
    /// evidence. Do not use the first call's atom set to analyze that body.
    pub(crate) fn parameter(&mut self, ty: Type) -> Type {
        let Type::Shape(index) = ty else {
            return if ty.is_atom() { Type::ATOM } else { ty };
        };
        if !self.atoms.has_facts() || self.storage.is_nominal(index.0) {
            return ty;
        }
        let repr = self.repr(ty);
        if let Some(&result) = self.parameters.get(&repr) {
            return result;
        }
        let layout = self.shapes[index.0]
            .clone()
            .map_fields(|field| self.parameter(field));
        let parameter = self.intern_layout(layout);
        assert!(self.same_repr(parameter, ty));
        self.parameters.insert(repr, parameter);
        parameter
    }
}
