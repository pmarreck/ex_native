//! Deterministic collections for fixed-point analysis. Each distinct
//! canonical input reaches the join, even if two inputs share storage.
use super::Type;
use crate::shapes::TypeKey;
use std::collections::{BTreeSet, btree_set};

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct CanonicalTypes(BTreeSet<TypeKey>);

impl CanonicalTypes {
    pub(super) fn insert(&mut self, ty: Type) {
        self.0.insert(ty.canonical_key());
    }

    pub(super) fn remove(&mut self, ty: Type) {
        self.0.remove(&ty.canonical_key());
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = Type> + '_ {
        self.0.iter().copied().map(TypeKey::ty)
    }
}

impl Extend<Type> for CanonicalTypes {
    fn extend<I: IntoIterator<Item = Type>>(&mut self, types: I) {
        self.0.extend(types.into_iter().map(Type::canonical_key));
    }
}

impl FromIterator<Type> for CanonicalTypes {
    fn from_iter<I: IntoIterator<Item = Type>>(types: I) -> Self {
        Self(types.into_iter().map(Type::canonical_key).collect())
    }
}

impl IntoIterator for CanonicalTypes {
    type Item = Type;
    type IntoIter = std::iter::Map<btree_set::IntoIter<TypeKey>, fn(TypeKey) -> Type>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter().map(TypeKey::ty)
    }
}

// Preserve distinct observations of the same tuple with different tags.
// An untagged observation must still reach union_with_tags and clear facts.
#[derive(Default)]
pub(super) struct Messages {
    seen: BTreeSet<(TypeKey, Option<String>)>,
    /// The layouts of :DOWN messages of monitors that name no other tag.
    downs: BTreeSet<TypeKey>,
}

impl Messages {
    pub(super) fn insert(&mut self, (ty, tag): (Type, Option<String>)) {
        self.seen.insert((ty.canonical_key(), tag));
    }

    pub(super) fn insert_down(&mut self, ty: Type) {
        self.downs.insert(ty.canonical_key());
    }

    pub(super) fn is_empty(&self) -> bool {
        self.seen.is_empty() && self.downs.is_empty()
    }

    /// A :DOWN message has as many elements as the packet of an active UDP
    /// socket, {:udp, socket, address, port, data}. Where there are such
    /// packets, a pattern for them must not match it. Other programs keep the
    /// layouts that they have without this fact.
    pub(super) fn tagged(&self) -> impl Iterator<Item = (Type, Option<&str>)> {
        let seen = self.seen.iter().map(|(ty, tag)| (*ty, tag.as_deref()));
        let has_packets = seen.clone().any(|(_, tag)| tag == Some("udp"));
        let down = has_packets.then_some("DOWN");
        let downs = self.downs.iter().map(|ty| (*ty, down));
        let messages: BTreeSet<_> = seen.chain(downs).collect();
        messages.into_iter().map(|(ty, tag)| (ty.ty(), tag))
    }
}

impl Extend<(Type, Option<String>)> for Messages {
    fn extend<I: IntoIterator<Item = (Type, Option<String>)>>(&mut self, messages: I) {
        for message in messages {
            self.insert(message);
        }
    }
}

/// Fixed points depend on every fact in a cell, even if a changed cell
/// would generate the same Rust storage. Both maps iterate in key order.
pub(super) fn stable<K: Ord>(
    previous: &std::collections::BTreeMap<K, Type>,
    observed: &std::collections::BTreeMap<K, Type>,
) -> bool {
    previous.len() == observed.len()
        && previous
            .iter()
            .zip(observed)
            .all(|((a, lhs), (b, rhs))| a == b && lhs.canonical_key() == rhs.canonical_key())
}

#[cfg(test)]
mod tests {
    use super::{CanonicalTypes, Messages, Type, stable};
    use crate::shapes::Shapes;
    use std::collections::BTreeMap;

    #[test]
    fn same_storage_does_not_end_refinement() {
        let mut shapes = Shapes::default();
        let left = shapes.atom("left");
        let right = shapes.atom("right");
        assert!(shapes.same_repr(left, right));
        assert!(!shapes.same_repr(left, Type::Integer));
        let observed = CanonicalTypes::from_iter([right, left, left]);
        let keys: Vec<_> = observed.iter().map(Type::canonical_key).collect();
        assert_eq!(keys, [left.canonical_key(), right.canonical_key()]);
        let prior = BTreeMap::from([("cell", left)]);
        assert!(stable(&prior, &prior));
        assert!(!stable(&prior, &BTreeMap::from([("cell", right)])));
        assert!(!stable(&prior, &BTreeMap::from([("other", left)])));
    }

    #[test]
    fn interned_fields_and_prefixes_preserve_facts() {
        let mut shapes = Shapes::default();
        let left = shapes.atom("left");
        let right = shapes.atom("right");
        let pair = shapes.tuple(vec![left, right]);
        let reversed = shapes.tuple(vec![right, left]);
        assert_ne!(pair.canonical_key(), reversed.canonical_key());
        assert_eq!(
            pair.canonical_key(),
            shapes.tuple(vec![left, right]).canonical_key()
        );
        let list = shapes.list(Some(left));
        let prefix = shapes.list_layout(
            left,
            crate::shapes::ListFacts {
                head: vec![right],
                rest: Some(left),
            },
        );
        assert_ne!(list.canonical_key(), prefix.canonical_key());
    }

    #[test]
    fn nested_atom_sets_share_storage_but_keep_semantic_keys() {
        let mut shapes = Shapes::default();
        let mut build = |set| {
            let atom = shapes.atom(set);
            let pair = shapes.tuple(vec![Type::Integer, atom]);
            let list = shapes.list(Some(pair));
            let map = shapes.map(Some((atom, list)));
            let union = shapes.union([map, Type::Binary]);
            [pair, list, map, union]
        };
        let left = build("left");
        let right = build("right");
        assert_eq!(
            left.map(Type::canonical_key),
            build("left").map(Type::canonical_key)
        );
        for (a, b) in left.into_iter().zip(right) {
            assert_ne!(a.canonical_key(), b.canonical_key());
            assert!(shapes.same_repr(a, b));
            assert!(shapes.repr(b).shape(&shapes).is_some());
        }
        let unrelated = shapes.tuple(vec![Type::Integer, Type::Float]);
        assert!(!shapes.same_repr(left[0], unrelated));
    }

    #[test]
    fn down_messages_differ_from_packets() {
        let mut shapes = Shapes::default();
        let down = shapes.tuple(vec![Type::ATOM, Type::Integer]);
        let packet = shapes.tuple(vec![Type::ATOM, Type::Binary]);
        let mut messages = Messages::default();
        messages.insert_down(down);
        messages.insert((packet, Some("other".to_owned())));
        let mailbox = shapes.union_with_tags(messages.tagged());
        assert!(shapes.may_have_tuple_tag(mailbox, down, "udp"));
        messages.insert((packet, Some("udp".to_owned())));
        let mailbox = shapes.union_with_tags(messages.tagged());
        assert!(shapes.may_have_tuple_tag(mailbox, down, "DOWN"));
        assert!(!shapes.may_have_tuple_tag(mailbox, down, "udp"));
        // A monitor whose tag is not known clears it.
        messages.insert((down, None));
        let mailbox = shapes.union_with_tags(messages.tagged());
        assert!(shapes.may_have_tuple_tag(mailbox, down, "udp"));
    }

    #[test]
    fn unknown_message_clears_tag_for_either_observation_order() {
        let mut shapes = Shapes::default();
        let tuple = shapes.tuple(vec![Type::ATOM, Type::Integer]);
        let known = (tuple, Some("ok".to_owned()));
        let other = (Type::Integer, None);
        let mut messages = Messages::default();
        messages.extend([known.clone(), other.clone()]);
        let tagged = shapes.union_with_tags(messages.tagged());
        assert!(!shapes.may_have_tuple_tag(tagged, tuple, "error"));
        messages.insert((tuple, None));
        let widened = shapes.union_with_tags(messages.tagged());
        assert!(shapes.may_have_tuple_tag(widened, tuple, "error"));
        let mut reverse = Messages::default();
        reverse.extend([(tuple, None), other, known]);
        assert_eq!(
            widened.canonical_key(),
            shapes.union_with_tags(reverse.tagged()).canonical_key()
        );
    }
}
