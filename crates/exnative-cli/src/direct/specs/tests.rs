use super::*;

fn form(kind: &str, name: &str, fields: Vec<Term>) -> Term {
    Term::Tuple(vec![
        Term::atom(kind),
        Term::int(1),
        Term::atom(name),
        Term::list(fields),
    ])
}

#[test]
fn alias_cycles_stop_at_the_first_repeat_and_do_not_poison_other_contracts() {
    let reference = form("user_type", "tree", vec![]);
    let body = form("type", "tuple", vec![reference.clone(); 200]);
    let leaf = form("type", "integer", vec![]);
    let mut resolver = Resolver {
        roots: BTreeMap::new(),
        aliases: BTreeMap::from([("tree", &body), ("leaf", &leaf)]),
        active: BTreeSet::new(),
        recursive: BTreeSet::new(),
        remaining: 3,
    };
    for _ in 0..100 {
        assert!(
            matches!(resolver.translate(&reference, 0), Err(reason) if reason == "recursive type tree/0")
        );
    }
    assert_eq!(resolver.remaining, 1);
    let alias = form("user_type", "leaf", vec![]);
    for _ in 0..200 {
        assert!(matches!(
            &*resolver.root(&alias).unwrap(),
            SpecType::Integer
        ));
    }
    assert!(
        matches!(resolver.translate(&alias, 0), Err(reason) if reason == "type expansion too large")
    );
    assert!(matches!(
        resolver.translate(&leaf, 0),
        Ok(SpecType::Integer)
    ));
}
