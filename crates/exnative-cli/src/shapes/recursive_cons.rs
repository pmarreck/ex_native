use super::{Shape, Shapes, Type, TypeKey};
use std::collections::{BTreeMap, BTreeSet};

// A proper outer list can contain both the preceding result and a scalar.
// An improper cell can hold that same result as its head. The element type
// and the result are distinct recursive unions whenever a scalar is present.
struct Growth {
    constructors: BTreeSet<TypeKey>,
    elements: BTreeMap<TypeKey, Vec<Type>>,
    previous: TypeKey,
}

impl Growth {
    // Tags for a tuple-valued leaf live on the element union. Rebuild
    // them along with the unchanged leaves when replacing the inner list.
    fn element(shapes: &mut Shapes, source: TypeKey, extra: &[Type], inner: Type) -> Type {
        let mut fields = vec![(inner, None)];
        for &leaf in extra {
            match shapes.tuple_tags(source.ty(), leaf) {
                Some(tags) => fields.extend(tags.iter().map(|tag| (leaf, Some(tag.clone())))),
                None => fields.push((leaf, None)),
            }
        }
        shapes.union_with_tags(fields.iter().map(|(ty, tag)| (*ty, tag.as_deref())))
    }

    fn observe(shapes: &Shapes, prior: Type, current: Type) -> Option<Self> {
        let Shape::Union(before) = shapes.get(prior)? else {
            return None;
        };
        let Shape::Union(after) = shapes.get(current)? else {
            return None;
        };
        if before.len() != after.len()
            || shapes.is_mailbox_slot(prior)
            || shapes.has_tuple_tags(prior)
            || shapes.has_tuple_tags(current)
        {
            return None;
        }
        let old: BTreeSet<_> = before.iter().map(|x| x.canonical_key()).collect();
        let mut elements = BTreeMap::new();
        let mut constructors = BTreeSet::new();
        let previous = prior.canonical_key();
        for &branch in after {
            if old.contains(&branch.canonical_key()) {
                continue;
            }
            match shapes.get(branch)? {
                Shape::ImproperCons { head, .. } if head.canonical_key() == previous => {}
                Shape::List(Some(element)) | Shape::ListPrefix { element, .. } => {
                    let values: BTreeSet<_> = shapes
                        .alternatives(element)
                        .iter()
                        .map(|v| v.canonical_key())
                        .collect();
                    if !old.is_subset(&values) {
                        return None;
                    }
                    let extra = values.difference(&old).map(|k| k.ty()).collect();
                    elements.insert(element.canonical_key(), extra);
                }
                _ => return None,
            }
            constructors.insert(branch.canonical_key());
        }
        if !before.iter().any(|&ty| {
            matches!(shapes.get(ty), Some(Shape::List(None)))
                && !constructors.contains(&ty.canonical_key())
        }) || !after
            .iter()
            .any(|&ty| matches!(shapes.get(ty), Some(Shape::List(None))))
        {
            return None;
        }
        if constructors.is_empty() || constructors.len() == before.len() {
            return None;
        }
        Some(Self {
            constructors,
            elements,
            previous,
        })
    }

    fn substitute(
        &self,
        shapes: &mut Shapes,
        current: Type,
        slots: &BTreeMap<TypeKey, Type>,
    ) -> Type {
        let mut members = shapes.alternatives(&current).to_vec();
        for member in &mut members {
            if !self.constructors.contains(&member.canonical_key()) {
                continue;
            }
            let Type::Shape(i) = *member else {
                unreachable!()
            };
            let next = shapes.shapes[i.0]
                .clone()
                .map_fields(|ty| slots.get(&ty.canonical_key()).copied().unwrap_or(ty));
            *member = shapes.intern_layout(next);
        }
        shapes.union(members)
    }

    // Reconstruct the previous result exactly before reserving a name.
    // A new terminal, leaf or list prefix needs another inference pass.
    fn repeats(&self, shapes: &mut Shapes, current: Type) -> bool {
        let fixed: BTreeSet<_> = shapes
            .alternatives(&current)
            .iter()
            .map(|x| x.canonical_key())
            .collect();
        let previous = self.previous.ty();
        let old = shapes.alternatives(&previous);
        let mut inner = None;
        for &branch in old {
            if fixed.contains(&branch.canonical_key()) {
                continue;
            }
            match shapes.get(branch) {
                Some(Shape::ImproperCons { head, .. }) => {
                    inner = Some(*head);
                    break;
                }
                // With no scalar leaf, the element set is the entire prior result.
                Some(Shape::List(Some(element))) if self.elements.contains_key(&self.previous) => {
                    inner = Some(*element);
                    break;
                }
                _ => {}
            }
        }
        let Some(inner) = inner else { return false };
        let mut mapping = BTreeMap::from([(self.previous, inner)]);
        for (&key, extra) in &self.elements {
            if key != self.previous {
                mapping.insert(key, Self::element(shapes, key, extra, inner));
            }
        }
        self.substitute(shapes, current, &mapping).canonical_key() == self.previous
    }
}

impl Shapes {
    pub(crate) fn is_cons_slot(&self, ty: Type) -> bool {
        self.recursive_cons_unions
            .values()
            .any(|&slot| slot.canonical_key() == ty.canonical_key())
    }

    pub(crate) fn contains_cons_result(&self, ty: Type) -> bool {
        self.recursive_cons_unions
            .values()
            .any(|&slot| self.layout_contains(ty, slot))
    }
    pub(crate) fn recursive_cons_candidate(&mut self, prior: Type, current: Type) -> Option<Type> {
        let growth = Growth::observe(self, prior, current)?;
        if !growth.repeats(self, current) {
            return None;
        }
        let root = self.bind_recursive_union(None, prior);
        let mut slots = BTreeMap::from([(growth.previous, root)]);
        for &key in growth.elements.keys() {
            slots
                .entry(key)
                .or_insert_with(|| self.bind_recursive_union(None, key.ty()));
        }
        let body = growth.substitute(self, current, &slots);
        // Every changed branch is a nonempty list or cons. The unchanged
        // empty list has distinct storage even after argument widening.
        debug_assert!(matches!(self.get(body), Some(Shape::Union(_))));
        self.bind_cons_result(root, root, body);
        for (key, extra) in growth.elements {
            if key != growth.previous {
                let item = Growth::element(self, key, &extra, root);
                self.bind_cons_result(root, slots[&key], item);
            }
        }
        Some(root)
    }

    // Only exact unions that reference these fresh slots fold back to
    // their names. The normal return-layout check still verifies the body.
    pub(crate) fn fold_cons(&self, root: Type, body: Type) -> Type {
        self.recursive_cons_unions
            .get(&(root.canonical_key(), body.canonical_key()))
            .copied()
            .unwrap_or(body)
    }

    fn bind_cons_result(&mut self, root: Type, slot: Type, body: Type) {
        self.bind_recursive_union(Some(slot), body);
        self.recursive_cons_unions
            .insert((root.canonical_key(), body.canonical_key()), slot);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tagged_tuple_leaf_keeps_its_alternatives_after_folding() {
        let mut shapes = Shapes::default();
        let seed = shapes.list(None);
        let tuple = shapes.tuple(vec![Type::ATOM]);
        let leaf = shapes.union_with_tags([
            (tuple, Some("bad")),
            (tuple, Some("other")),
            (Type::Integer, None),
        ]);
        let prior = wrap(&mut shapes, seed, Type::Binary, leaf);
        let next = wrap(&mut shapes, prior, Type::Binary, leaf);
        let result = shapes.recursive_cons_candidate(prior, next).unwrap();
        let body = wrap(&mut shapes, result, Type::Binary, leaf);
        assert_eq!(
            shapes.fold_cons(result, body).canonical_key(),
            result.canonical_key()
        );
        let items = shapes.union([result, leaf]);
        let element = shapes.fold_cons(result, items);
        assert!(shapes.is_mailbox_slot(element));
        let fields = element;
        assert!(shapes.tuple_tags_covered(fields, tuple, &["bad", "other"]));
        assert!(!shapes.tuple_tags_covered(fields, tuple, &["bad"]));
        assert!(!shapes.may_have_tuple_tag(fields, tuple, "unknown"));
    }

    #[test]
    fn an_improper_cell_alone_can_wrap_the_previous_result() {
        let mut shapes = Shapes::default();
        let empty = shapes.list(None);
        let mut wrap = |inner| {
            let cons = shapes.improper_cons(inner, Type::Binary);
            shapes.union([empty, cons])
        };
        let prior = wrap(empty);
        let next = wrap(prior);
        let result = shapes.recursive_cons_candidate(prior, next).unwrap();
        let cons = shapes.improper_cons(result, Type::Binary);
        let body = shapes.union([empty, cons]);
        assert_eq!(
            shapes.fold_cons(result, body).canonical_key(),
            result.canonical_key()
        );
        assert!(shapes.contains_cons_result(body));
        assert!(!shapes.contains_cons_result(prior));
    }

    fn wrap(shapes: &mut Shapes, prior: Type, tail: Type, leaf: Type) -> Type {
        let empty = shapes.list(None);
        let improper = shapes.improper_cons(prior, tail);
        let element = shapes.union([prior, leaf]);
        let element = shapes.fold_cons(prior, element);
        let proper = shapes.list(Some(element));
        shapes.union([empty, improper, proper])
    }

    #[test]
    fn recursive_cons_keeps_a_distinct_name_for_elements_and_for_the_result() {
        let mut shapes = Shapes::default();
        let seed = shapes.list(None);
        let prior = wrap(&mut shapes, seed, Type::Binary, Type::Integer);
        let next = wrap(&mut shapes, prior, Type::Binary, Type::Integer);
        let result = shapes.recursive_cons_candidate(prior, next).unwrap();
        let body = wrap(&mut shapes, result, Type::Binary, Type::Integer);
        assert_eq!(
            result.canonical_key(),
            shapes.fold_cons(result, body).canonical_key()
        );
        let elements = shapes.union([result, Type::Integer]);
        assert_ne!(
            shapes.fold_cons(result, elements).canonical_key(),
            elements.canonical_key()
        );
        assert_eq!(
            shapes.fold_cons(seed, elements).canonical_key(),
            elements.canonical_key()
        );
        assert_ne!(result.canonical_key(), elements.canonical_key());
        assert_eq!(shapes.alternatives(&elements).len(), 4);
        assert_eq!(shapes.alternatives(&result).len(), 3);
        assert_eq!(
            wrap(&mut shapes, seed, Type::Binary, Type::Integer).canonical_key(),
            prior.canonical_key()
        );
        let second = shapes.recursive_cons_candidate(prior, next).unwrap();
        assert_ne!(result.canonical_key(), second.canonical_key());
    }

    #[test]
    fn a_changed_terminal_or_new_scalar_is_not_just_a_deeper_cons() {
        let mut shapes = Shapes::default();
        let seed = shapes.list(None);
        let prior = wrap(&mut shapes, seed, Type::Binary, Type::Integer);
        let terminal = wrap(&mut shapes, prior, Type::Integer, Type::Integer);
        let leaf = wrap(&mut shapes, prior, Type::Binary, Type::Float);
        for changed in [terminal, leaf] {
            assert!(shapes.recursive_cons_candidate(prior, changed).is_none());
        }
    }
}
