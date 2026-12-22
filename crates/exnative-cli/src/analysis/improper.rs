//! Recursive list prefixes can grow without bound. Keep the
//! alternatives for proper lists and for each distinct terminal.
use super::{CanonicalTypes, ExprKind, FunctionId, Shape, Shapes, Type, TypeKey, TypedExpr};
use std::collections::{BTreeMap, BTreeSet};

// A recursive call can prepend to a union of possible tails. Compare
// each suffix with the members of active parameters at this position,
// using semantic type keys so distinct atom values stay distinct.
// @big_o {"function":"analysis::improper::extends_argument","id":"recursive_suffix","n":"active alternatives plus candidate prefix cells and variants","work":"key comparisons","model":"O(n log n)"}
pub(super) fn extends_argument(
    shapes: &Shapes,
    argument: Type,
    active: &[Vec<TypeKey>],
    position: usize,
) -> bool {
    if active.is_empty() {
        return false;
    }
    let members = shapes.alternatives(&argument);
    if !members
        .iter()
        .any(|&ty| matches!(shapes.get(ty), Some(Shape::ImproperCons { .. })))
    {
        return false;
    }
    let mut tails = BTreeSet::new();
    for args in active {
        if let Some(param) = args.get(position) {
            tails.insert(*param);
            tails.extend(
                shapes
                    .alternatives(&param.ty())
                    .iter()
                    .map(|ty| ty.canonical_key()),
            );
        }
    }
    members.iter().any(|&member| {
        let mut rest = member;
        while let Some(Shape::ImproperCons { tail, .. }) = shapes.get(rest) {
            if tails.contains(&tail.canonical_key()) {
                return true;
            }
            rest = *tail;
        }
        false
    })
}

// @big_o {"function":"analysis::improper::extends_recursive_tail","id":"recursive_tail","n":"return expression nodes","work":"node visits","model":"O(n)"}
pub(super) fn extends_recursive_tail(expr: &TypedExpr, target: &FunctionId) -> bool {
    match &expr.kind {
        ExprKind::Case { clauses, .. } => clauses
            .iter()
            .any(|clause| extends_recursive_tail(&clause.body, target)),
        ExprKind::Cond(clauses) => clauses
            .iter()
            .any(|(_, body)| extends_recursive_tail(body, target)),
        ExprKind::Block(items) => items
            .last()
            .is_some_and(|item| extends_recursive_tail(item, target)),
        ExprKind::ConsVariants { tail, .. } => {
            matches!(&tail.kind, ExprKind::Call(callee, _) if callee == target)
        }
        _ => false,
    }
}

// Different terminals need separate runtime variants. In each
// group collect every possible prefix item and retain semantic facts
// about the terminals, including different atoms sharing one layout.
// @big_o {"function":"analysis::improper::widen_improper_return","id":"prefix_groups","n":"variants plus prefix cells","work":"grouping key comparisons","model":"O(n log n)"}
pub(super) fn widen_improper_return(shapes: &mut Shapes, layout: Type) -> Type {
    let mut groups = BTreeMap::<_, (CanonicalTypes, CanonicalTypes)>::new();
    let mut base = Vec::new();
    for &member in shapes.alternatives(&layout) {
        let (heads, terminal) = match shapes.get(member) {
            Some(Shape::ImproperCons { .. }) => shapes.cons_prefix(member),
            Some(Shape::ImproperList { item, terminal }) => (vec![*item], *terminal),
            _ => {
                base.push(member);
                continue;
            }
        };
        if terminal.comparison_rank().is_none()
            && !matches!(shapes.get(terminal), Some(Shape::Tuple(_)))
        {
            return layout;
        }
        let (items, terminals) = groups.entry(shapes.repr(terminal)).or_default();
        items.extend(heads);
        terminals.insert(terminal);
    }
    if groups.is_empty() {
        return layout;
    }
    for (items, terminals) in groups.into_values() {
        let item = shapes.union(items);
        let terminal = shapes.union(terminals);
        base.push(shapes.improper_list(item, terminal));
    }
    shapes.union(base)
}

#[cfg(test)]
mod tests {
    use super::{Shapes, Type, extends_argument, widen_improper_return};

    #[test]
    fn atom_tails_keep_both_values_after_repeated_widening() {
        let mut shapes = Shapes::default();
        let left = shapes.atom("left");
        let right = shapes.atom("right");
        let bar = shapes.atom("bar");
        let a = shapes.improper_cons(bar, left);
        let b = shapes.improper_cons(Type::Integer, right);
        let proper = shapes.list(Some(Type::Binary));
        let other = shapes.improper_cons(Type::Integer, Type::Binary);
        let input = shapes.union([a, b, other, proper]);
        let expanded = widen_improper_return(&mut shapes, input);
        let items = shapes.union([bar, Type::Integer]);
        let terminals = shapes.union([left, right]);
        assert_eq!(shapes.exact_atoms(terminals).unwrap().len(), 2);
        let atom_tail = shapes.improper_list(items, terminals);
        let binary_tail = shapes.improper_list(Type::Integer, Type::Binary);
        let expected = shapes.union([atom_tail, binary_tail, proper]);
        assert_eq!(expanded.canonical_key(), expected.canonical_key());
        let repeated = shapes.union([expanded, a]);
        for layout in [expanded, repeated] {
            let result = widen_improper_return(&mut shapes, layout);
            assert_eq!(result.canonical_key(), expected.canonical_key());
        }
    }

    #[test]
    fn growing_argument_matches_a_suffix_in_the_same_parameter_only() {
        let mut shapes = Shapes::default();
        let left = shapes.atom("left");
        let right = shapes.atom("right");
        let prior = shapes.improper_cons(Type::Integer, left);
        let similar = shapes.improper_cons(Type::Integer, right);
        let empty = shapes.list(None);
        let alternatives = shapes.union([prior, empty]);
        let longer = shapes.improper_cons(Type::Integer, prior);
        let candidate = shapes.union([longer, empty]);
        let active = [vec![similar.canonical_key(), alternatives.canonical_key()]];
        assert!(extends_argument(&shapes, candidate, &active, 1));
        assert!(!extends_argument(&shapes, candidate, &active, 0));
        assert!(!extends_argument(&shapes, alternatives, &active, 1));
        assert!(!extends_argument(&shapes, candidate, &[], 1));
    }
}
