use super::{AtomSet, AtomSets, LIMIT, Names};
use crate::analysis::Type;
use crate::shapes::Shapes;

#[test]
fn exact_joins_obey_set_laws() {
    let mut sets = AtomSets::default();
    let values = (1..16)
        .map(|bits| {
            let names = ["true", "nil", "Elixir.Worker", "worker"]
                .into_iter()
                .enumerate()
                .filter(|(i, _)| bits & (1 << i) != 0)
                .map(|(_, name)| name.to_owned())
                .collect();
            sets.intern(names)
        })
        .collect::<Vec<_>>();
    assert_eq!(sets.ids.len(), 15);
    for &a in &values {
        assert_eq!(sets.join(a, a), a);
        assert_eq!(sets.join(a, AtomSet::ANY), AtomSet::ANY);
        for &b in &values {
            let ab = sets.join(a, b);
            assert_eq!(sets.join(b, a), ab);
            assert_eq!(*sets.names(ab), sets.names(a) | sets.names(b));
            for &c in &values {
                let bc = sets.join(b, c);
                let abc = sets.join(ab, c);
                assert_eq!(abc, sets.join(a, bc));
                if sets.names(a).is_subset(sets.names(b)) {
                    let ac = sets.join(a, c);
                    assert!(sets.names(ac).is_subset(sets.names(bc)));
                }
            }
        }
    }
    assert_eq!(sets.ids.len(), 15);
}

#[test]
fn widening_only_admits_known_modules_and_remains_conservative() {
    let modules: Vec<_> = (0..LIMIT + 2).map(|i| format!("Elixir.M{i}")).collect();
    let mut sets = AtomSets::compiled(modules.iter().map(String::as_str));
    let mut previous = None;
    for i in 0..=LIMIT {
        let next = sets.intern(Names::from([format!("Elixir.M{i}")]));
        let union = previous.map_or(next, |a| sets.join(a, next));
        if i < LIMIT {
            assert_ne!(union, AtomSet::MODULES);
            assert_eq!(sets.names(union).len(), i + 1);
        } else {
            assert_eq!(union, AtomSet::MODULES);
        }
        assert!(sets.names(next).is_subset(sets.names(union)));
        if let Some(old) = previous {
            assert!(sets.names(old).is_subset(sets.names(union)));
        }
        previous = Some(union);
    }
    let other = sets.intern(Names::from(["Elixir.Absent".to_owned()]));
    let compiled = sets.intern(Names::from(["Elixir.M0".to_owned()]));
    let modules = previous.unwrap();
    assert_eq!(sets.join(modules, compiled), modules);
    assert_eq!(sets.join(modules, other), AtomSet::ANY);
    assert_eq!(sets.join(other, modules), AtomSet::ANY);
    let wide = (0..=LIMIT).map(|i| format!("tag{i}")).collect();
    assert_eq!(sets.intern(wide), AtomSet::ANY);
}

#[test]
fn nested_unions_have_one_atom_variant_and_no_extra_runtime_tag() {
    let mut shapes = Shapes::default();
    let a = shapes.atom("a");
    let b = shapes.atom("b");
    let both = shapes.union([a, b]);
    assert!(both.is_atom());
    assert_ne!(both.canonical_key(), a.canonical_key());
    assert_ne!(both.canonical_key(), b.canonical_key());
    assert_ne!(both.canonical_key(), Type::ATOM.canonical_key());
    let first = shapes.union([a, Type::Integer]);
    let second = shapes.union([b, first]);
    let expected = shapes.union([both, Type::Integer]);
    assert_eq!(second.canonical_key(), expected.canonical_key());
    assert_eq!(shapes.alternatives(&second).len(), 2);
    assert!(shapes.same_repr(first, second));
    let any = shapes.union([Type::ATOM, b, a]);
    assert_eq!(any.canonical_key(), Type::ATOM.canonical_key());
}

#[test]
fn disjoint_names_share_storage_but_cannot_compare_equal() {
    let mut shapes = Shapes::default();
    let a = shapes.atom("Elixir.Example");
    let b = shapes.atom("Example");
    let either = shapes.union([a, b]);
    let mixed = shapes.union([Type::Integer, a]);
    assert!(shapes.same_repr(a, b));
    for compare in [
        Shapes::overlaps,
        Shapes::may_match_exactly,
        Shapes::map_keys_overlap,
    ] {
        assert!(!compare(&shapes, a, b));
        assert!(!compare(&shapes, b, a));
        assert!(compare(&shapes, a, either));
        assert!(compare(&shapes, Type::ATOM, b));
        assert!(!compare(&shapes, mixed, b));
        assert!(compare(&shapes, mixed, either));
    }
    let pair = shapes.tuple(vec![a, Type::Integer]);
    let other = shapes.tuple(vec![b, Type::Integer]);
    assert!(shapes.same_repr(pair, other));
    assert!(!shapes.map_keys_overlap(pair, other));
    assert!(shapes.map_key_layouts_overlap(pair, other));
    assert!(shapes.map_key_layouts_overlap(mixed, b));
    assert!(!shapes.map_key_layouts_overlap(pair, b));
}

#[test]
fn joins_keep_one_variant_per_layout_and_merge_nested_atom_values() {
    let mut shapes = Shapes::default();
    let a = shapes.atom("a");
    let b = shapes.atom("b");
    let both = shapes.union([a, b]);
    let mut build = |first, second| {
        let pair = shapes.tuple(vec![first, second]);
        let list = shapes.list(Some(pair));
        let map = shapes.map(Some((second, list)));
        let tagged = shapes.union_with_tags([(pair, Some("a")), (map, None)]);
        let outer = shapes.tuple(vec![map, tagged]);
        [pair, list, map, tagged, outer]
    };
    let left = build(a, b);
    let right = build(b, a);
    let expected = build(both, both);
    for ((x, y), joined) in left.into_iter().zip(right).zip(expected) {
        let result = shapes.union([x, y]);
        assert_eq!(result.canonical_key(), joined.canonical_key());
        assert_eq!(shapes.union([y, x]).canonical_key(), result.canonical_key());
        assert!(shapes.same_repr(result, x));
        assert!(shapes.same_repr(result, y));
    }
    assert!(shapes.tuple_tags_covered(expected[3], expected[0], &["a"]));
    let mixed = shapes.union_with_tags([
        (left[0], Some("a")),
        (right[0], Some("b")),
        (Type::Integer, None),
    ]);
    assert_eq!(shapes.alternatives(&mixed).len(), 2);
    assert!(!shapes.tuple_tags_covered(mixed, expected[0], &["a"]));
    assert!(shapes.tuple_tags_covered(mixed, expected[0], &["a", "b"]));
}

#[test]
fn alternative_order_depends_on_storage_even_if_new_facts_arrive_later() {
    let mut shapes = Shapes::default();
    let a = shapes.atom("a");
    let b = shapes.atom("b");
    let left = shapes.tuple(vec![a]);
    let middle = shapes.tuple(vec![Type::Integer]);
    let right = shapes.tuple(vec![b]);
    let first = shapes.union([left, middle]);
    let second = shapes.union([middle, right]);
    assert!(shapes.same_repr(first, second));
    let all = shapes.union([first, second]);
    let alternatives = shapes.alternatives(&all);
    assert_eq!(alternatives.len(), 2);
    assert!(shapes.same_repr(left, alternatives[0]));
    assert!(shapes.same_repr(middle, alternatives[1]));
}

#[test]
fn shared_parameters_cannot_inherit_the_first_calls_atom_facts() {
    for names in [["a", "b"], ["b", "a"]] {
        let mut shapes = Shapes::default();
        let [a, b] = names.map(|name| shapes.atom(name));
        let mut build = |value| {
            let tuple = shapes.tuple(vec![Type::ATOM, value]);
            let union = shapes.union_with_tags([(tuple, Some("ok")), (Type::Integer, None)]);
            let list = shapes.list(Some(union));
            (tuple, union, list)
        };
        let (_, _, left) = build(a);
        let (_, _, right) = build(b);
        let (tuple, union, list) = build(Type::ATOM);
        for arg in [left, right, list] {
            assert_eq!(shapes.parameter(arg).canonical_key(), list.canonical_key());
        }
        assert!(shapes.tuple_tags_covered(union, tuple, &["ok"]));
        assert_eq!(
            shapes.parameter(a).canonical_key(),
            Type::ATOM.canonical_key()
        );
        assert!(!shapes.overlaps(a, b));
        let exit = shapes.reserve_recursive_actor_exit(a);
        let stack = shapes.reserve_recursive_source_stack(left);
        for slot in [exit, stack] {
            assert_eq!(shapes.parameter(slot).canonical_key(), slot.canonical_key());
        }
    }
}

#[test]
fn union_superset_additions_preserves_extra_members_from_top_level_exit_join() {
    let mut shapes = Shapes::default();
    let error = shapes.tuple(vec![Type::ATOM, Type::Binary]);
    let extra = shapes.tuple(vec![Type::ATOM, Type::ATOM, Type::ATOM]);
    let earlier = shapes.union([Type::ATOM, error]);
    let joined = shapes.union([earlier, extra]);
    let additions: Vec<_> = shapes
        .union_superset_additions(joined, earlier)
        .map(Type::canonical_key)
        .collect();
    assert_eq!(additions, [extra.canonical_key()]);
    assert!(
        shapes
            .union_superset_additions(earlier, earlier)
            .next()
            .is_none()
    );
    let disjoint = shapes.union([Type::ATOM, extra]);
    assert!(
        shapes
            .union_superset_additions(disjoint, earlier)
            .next()
            .is_none()
    );
    assert!(
        shapes
            .union_superset_additions(disjoint, Type::ATOM)
            .next()
            .is_none()
    );
}

#[test]
fn prefix_facts_survive_storage_sharing_and_join_conservatively() {
    let mut shapes = Shapes::default();
    let a = shapes.atom("first");
    let b = shapes.atom("last");
    let both = shapes.union([a, b]);
    let list = shapes.list(Some(both));
    let prefix = shapes.list_layout(
        both,
        crate::shapes::ListFacts {
            head: vec![a, b],
            rest: None,
        },
    );
    let shorter = shapes.list_layout(
        both,
        crate::shapes::ListFacts {
            head: vec![b],
            rest: Some(both),
        },
    );
    assert_ne!(prefix.canonical_key(), list.canonical_key());
    assert!(shapes.same_repr(prefix, list));
    for other in [list, shorter] {
        for input in [[prefix, other], [other, prefix]] {
            assert_eq!(shapes.union(input).canonical_key(), list.canonical_key());
        }
    }
    let any = shapes.list(Some(Type::ATOM));
    assert_eq!(
        shapes.parameter(prefix).canonical_key(),
        any.canonical_key()
    );
}

#[test]
fn startup_pairs_preserve_correlations_without_changing_storage() {
    let mut shapes = Shapes::default();
    let empty = shapes.list(None);
    let worker = shapes.atom("Elixir.Worker");
    let other = shapes.atom("Elixir.Other");
    let first = shapes.atom("first");
    let second = shapes.atom("second");
    let a = shapes.tuple(vec![worker, first, empty]);
    let b = shapes.tuple(vec![other, second, empty]);
    let x = shapes.retain_start_targets(a);
    let y = shapes.retain_start_targets(b);
    let joined = shapes.union([x, y, x]);
    let reversed = shapes.union([y, x]);
    assert_eq!(joined.canonical_key(), reversed.canonical_key());
    assert!(shapes.same_repr(a, joined));
    assert_eq!(
        shapes.start_targets(joined),
        Some(
            [
                ("Elixir.Worker".into(), "first".into(), 0),
                ("Elixir.Other".into(), "second".into(), 0),
            ]
            .into()
        )
    );
    let widened = shapes.parameter(joined);
    assert!(shapes.start_targets(widened).is_none());
    let unknown = shapes.union([x, widened]);
    assert!(shapes.start_targets(unknown).is_none());
    let plain = shapes.union([a, b]);
    assert!(shapes.start_targets(plain).is_none());
}

#[test]
fn startup_pair_widening_never_keeps_a_partial_dispatch_table() {
    let mut shapes = Shapes::default();
    let empty = shapes.list(None);
    let start = shapes.atom("start");
    let mut options = Vec::new();
    for index in 0..=LIMIT {
        let module = shapes.atom(&format!("Elixir.Worker{index}"));
        let tuple = shapes.tuple(vec![module, start, empty]);
        options.push(shapes.retain_start_targets(tuple));
    }
    let exact = shapes.union(options[..LIMIT].iter().copied());
    assert_eq!(shapes.start_targets(exact).unwrap().len(), LIMIT);
    let wide = shapes.union(options);
    assert!(shapes.start_targets(wide).is_none());
}

#[test]
fn equal_list_storage_keeps_each_child_start_arity() {
    let mut shapes = Shapes::default();
    let module = shapes.atom("Elixir.Worker");
    let name = shapes.atom("start_link");
    let list = shapes.list(Some(Type::Integer));
    let mut starts = Vec::new();
    for arity in [1, 2] {
        let arguments = shapes.fixed_arguments(list, vec![Type::Integer; arity]);
        let tuple = shapes.tuple(vec![module, name, arguments]);
        starts.push(shapes.retain_start_targets(tuple));
    }
    assert!(shapes.same_repr(starts[0], starts[1]));
    let joined = shapes.union(starts);
    let targets = shapes.start_targets(joined).unwrap();
    assert_eq!(
        targets.into_iter().map(|(_, _, n)| n).collect::<Vec<_>>(),
        [1, 2]
    );
    let open = shapes.tuple(vec![module, name, list]);
    let unknown = shapes.union([joined, open]);
    assert!(shapes.start_targets(unknown).is_none());
}

#[test]
fn inspection_checks_each_atom_domain_despite_shared_storage() {
    let mut shapes = Shapes::default();
    let name = shapes.atom("name");
    let tag = shapes.atom("__struct__");
    let module = shapes.atom("Elixir.Example");
    let keys = shapes.union([name, module, Type::Integer]);
    let tagged = shapes.union([keys, tag]);
    let safe = shapes.map(Some((keys, module)));
    let unsafe_map = shapes.map(Some((tagged, module)));
    let unknown = shapes.map(Some((Type::ATOM, module)));
    let numeric = shapes.map(Some((tagged, Type::Integer)));
    assert!(shapes.same_repr(safe, unsafe_map));
    let first = shapes.tuple(vec![safe]);
    let second = shapes.tuple(vec![unsafe_map]);
    let pairs = [
        shapes.tuple(vec![first, second]),
        shapes.tuple(vec![second, first]),
    ];
    let supported = |ty| shapes.inspect_layouts(ty, &mut Default::default(), false, &mut |_| false);
    assert!(supported(safe));
    assert!(supported(numeric));
    assert!(!supported(unsafe_map));
    assert!(!supported(unknown));
    for pair in pairs {
        assert!(!supported(pair));
    }
}

#[test]
fn a_pair_with_an_unknown_key_widens_only_its_own_snapshot_variant() {
    let mut shapes = Shapes::default();
    let number = shapes.tuple(vec![Type::ATOM, Type::Integer]);
    let atom = shapes.tuple(vec![Type::ATOM, Type::ATOM]);
    let snapshot = shapes.union_with_tags([(number, Some("count")), (atom, Some("handler"))]);
    assert!(!shapes.may_have_tuple_tag(snapshot, number, "extra"));
    for terms in [[number, snapshot], [snapshot, number]] {
        let result = shapes.union(terms);
        assert!(shapes.may_have_tuple_tag(result, number, "extra"));
        assert!(!shapes.may_have_tuple_tag(result, atom, "extra"));
        assert!(shapes.may_have_tuple_tag(result, atom, "handler"));
    }
}
