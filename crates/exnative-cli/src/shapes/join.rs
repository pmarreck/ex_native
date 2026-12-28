//! Each runtime variant can carry several different atom refinements.
//! Their join loses correlations between fields but must retain every
//! possible input. A recursive name is nominal and joins only with itself.
use super::atoms::LIMIT as ATOM_LIMIT;
use super::{Repr, Shape, ShapeLayout, Shapes, StartTargets, Type, TypeKey};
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
    fn intern_joined(&mut self, layout: ShapeLayout) -> Type {
        if let Shape::ListPrefix { element, facts } = layout.shape {
            self.list_layout(element, facts)
        } else {
            self.intern_layout(layout)
        }
    }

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
                // A homogeneous list and a list with a more precise prefix
                // share storage. Align positions only if both inputs prove
                // the same prefix length and tail. Otherwise join elements.
                let mismatch = match (&self.shapes[a.0].shape, &self.shapes[b.0].shape) {
                    (Shape::ListPrefix { facts: x, .. }, Shape::ListPrefix { facts: y, .. }) => {
                        x.head.len() != y.head.len() || x.rest.is_some() != y.rest.is_some()
                    }
                    (Shape::ListPrefix { .. }, Shape::List(_))
                    | (Shape::List(_), Shape::ListPrefix { .. }) => true,
                    _ => false,
                };
                if mismatch {
                    let x = self.list_element(left).flatten().expect("list element");
                    let y = self.list_element(right).flatten().expect("list element");
                    let item = self.join_fields(x, y, memo);
                    let joined = self.list(Some(item));
                    memo.insert(key, joined);
                    return joined;
                }
                // Equal storage keys establish identical field order. Join
                // target pairs separately below. Use the interner's exhaustive traversal
                // for both sides so new shape fields cannot be missed here.
                let layout = self.shapes[a.0].clone();
                let mut fields = Vec::new();
                self.shapes[b.0].shape.project(|ty| fields.push(ty));
                let mut fields = fields.into_iter();
                let mut merged = layout.map_fields(|ty| {
                    let other = fields.next().expect("matching layout field");
                    self.join_fields(ty, other, memo)
                });
                assert!(fields.next().is_none());
                merged.partial_fields =
                    self.shapes[a.0].partial_fields || self.shapes[b.0].partial_fields;
                merged.start_targets = self.shapes[a.0]
                    .start_targets
                    .as_ref()
                    .zip(self.shapes[b.0].start_targets.as_ref())
                    .and_then(|(x, y)| {
                        let pairs = x.as_ref() | y.as_ref();
                        (pairs.len() <= ATOM_LIMIT).then(|| pairs.into())
                    });
                self.intern_joined(merged)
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
    pub(super) fn map_fields(mut self, field: impl FnMut(Type) -> Type) -> Self {
        let merged = self.shape.project(field);
        // Argument widening discards correlated facts. A join may restore
        // them only when both sides supplied complete target information.
        self.start_targets = None;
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
    pub(crate) fn has_keyword_atoms(&self, ty: Type) -> bool {
        self.alternatives(&ty).iter().any(|&variant| {
            let item = self.list_element(variant).flatten().unwrap_or(variant);
            self.alternatives(&item).iter().any(|&entry| {
                let Some(Shape::Tuple(pair)) = self.get(entry) else {
                    return false;
                };
                matches!(pair.as_slice(), [key @ Type::Atom(_), value]
                    if self.exact_atoms(*key).is_some() || self.exact_atoms(*value).is_some())
            })
        })
    }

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
        let parameter = self.intern_joined(layout);
        assert!(self.same_repr(parameter, ty));
        self.parameters.insert(repr, parameter);
        parameter
    }
}

pub(crate) struct Registration<'a> {
    pub directory: Option<&'a str>,
    pub key: Type,
    pub index: usize,
}

impl Shapes {
    // Only a proven tuple tag selects a registration protocol. Unknown
    // or mixed choices must never borrow the first caller's directory.
    pub(crate) fn via_layout(&self, ty: Type) -> Option<(Type, Type)> {
        let Shape::Tuple(fields) = self.get(ty)? else {
            return None;
        };
        match fields.as_slice() {
            [tag, provider, key] if self.singleton_atom(*tag) == Some("via") => {
                Some((*provider, *key))
            }
            _ => None,
        }
    }

    pub(crate) fn registration(&self, ty: Type) -> Option<Registration<'_>> {
        let Shape::Tuple(fields) = self.get(ty)? else {
            return None;
        };
        let (directory, key, index) = match fields.as_slice() {
            [tag, key] if self.singleton_atom(*tag) == Some("global") => {
                (Some("Elixir.ExNative.Native.GlobalDirectory"), *key, 1)
            }
            [tag, key] if self.singleton_atom(*tag) == Some("local") && key.is_atom() => {
                (None, *key, 1)
            }
            [tag, provider, key] if self.singleton_atom(*tag) == Some("via") => {
                (Some(self.singleton_atom(*provider)?), *key, 2)
            }
            _ => return None,
        };
        Some(Registration {
            directory,
            key,
            index,
        })
    }

    // Keep the protocol and directory in the instance key. Widen the
    // registration key as for any ordinary parameter of the same layout.
    pub(crate) fn registration_parameter(&mut self, ty: Type) -> Option<Type> {
        let Type::Shape(index) = ty else { return None };
        if self.storage.is_nominal(index.0) {
            return None;
        }
        if matches!(self.get(ty), Some(Shape::Union(_))) {
            let layout = self.shapes[index.0].clone().map_fields(|member| {
                self.registration_parameter(member)
                    .unwrap_or_else(|| self.parameter(member))
            });
            let joined = self.intern_joined(layout);
            debug_assert!(self.same_repr(joined, ty));
            return Some(joined);
        }
        // Keep the :via tag even when a computed directory is unbounded.
        // Losing the tag would silently select ordinary name lookup.
        let field = if self.via_layout(ty).is_some() {
            2
        } else {
            self.registration(ty)?.index
        };
        let mut layout = self.shapes[index.0].clone();
        let Shape::Tuple(fields) = &mut layout.shape else {
            unreachable!()
        };
        fields[field] = self.parameter(fields[field]);
        Some(self.intern_layout(layout))
    }
}

impl Shapes {
    pub(crate) fn selected_directory(&mut self, ty: Type, provider: &str) -> Type {
        let Type::Shape(index) = ty else {
            unreachable!("via address")
        };
        let mut layout = self.shapes[index.0].clone();
        let Shape::Tuple(fields) = &mut layout.shape else {
            unreachable!("via tuple")
        };
        fields[1] = self.atom(provider);
        self.intern_layout(layout)
    }
}

impl Shapes {
    // Preserve the module, function and arity before joining children.
    // Their independent atom sets would admit pairs that no child returned.
    pub(crate) fn retain_start_targets(&mut self, tuple: Type) -> Type {
        let Type::Shape(index) = tuple else {
            return tuple;
        };
        let Some(targets) = self.start_targets(tuple) else {
            return tuple;
        };
        let mut layout = self.shapes[index.0].clone();
        layout.start_targets = Some(targets.into());
        self.intern_layout(layout)
    }

    pub(crate) fn start_targets(&self, tuple: Type) -> Option<StartTargets> {
        let Type::Shape(index) = tuple else {
            return None;
        };
        if let Some(pairs) = &self.shapes[index.0].start_targets {
            return Some(pairs.as_ref().clone());
        }
        let Shape::Tuple(parts) = self.get(tuple)? else {
            return None;
        };
        let [module, function, arguments] = parts.as_slice() else {
            return None;
        };
        let arity = match self.get(*arguments)? {
            Shape::List(None) => 0,
            Shape::ListPrefix { facts, .. } if facts.rest.is_none() => facts.head.len(),
            _ => return None,
        };
        Some(BTreeSet::from([(
            self.singleton_atom(*module)?.to_owned(),
            self.singleton_atom(*function)?.to_owned(),
            arity,
        )]))
    }
}

#[cfg(test)]
mod tests {
    use super::super::Shapes;
    use crate::analysis::Type;

    /// The start value and the function of a stream are written as a tuple.
    #[test]
    fn a_stream_does_not_take_its_start_for_a_tag() {
        let mut shapes = Shapes::default();
        let start = shapes.atom("nil");
        let next = shapes.atom("next");
        for stream in [
            shapes.stream_unfold(start, next),
            shapes.stream_iterate(start, next),
        ] {
            let tagged = shapes.union_with_tags([(stream, Some("nil")), (Type::Integer, None)]);
            assert!(!shapes.tuple_tags_covered(tagged, stream, &["nil"]));
            let plain = shapes.union([stream, Type::Integer]);
            assert_eq!(tagged.canonical_key(), plain.canonical_key());
        }
    }

    #[test]
    fn a_tuple_takes_the_tag_of_its_expression() {
        let mut shapes = Shapes::default();
        let tuple = shapes.tuple(vec![Type::ATOM, Type::Integer]);
        let tagged = shapes.union_with_tags([(tuple, Some("ok")), (Type::Integer, None)]);
        assert!(shapes.tuple_tags_covered(tagged, tuple, &["ok"]));
        assert!(!shapes.tuple_tags_covered(tagged, tuple, &["error"]));
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "only a tuple has a tag")]
    fn nothing_else_takes_a_tag() {
        Shapes::default().union_with_tags([(Type::Integer, Some("ok"))]);
    }
}
