use super::{
    BTreeSet, Clause, Comparison, Expr, Node, Pattern, PatternNode, Shape, Shapes, Type,
    TypePredicate, pattern_atom,
};

pub(super) fn alias_layout(pattern: &Pattern, ty: Type, shapes: &Shapes) -> bool {
    match &pattern.node {
        PatternNode::Alias { left, right } => {
            alias_layout(left, ty, shapes) && alias_layout(right, ty, shapes)
        }
        PatternNode::Tuple { items } => {
            matches!(shapes.get(ty), Some(Shape::Tuple(fields)) if fields.len() == items.len())
        }
        PatternNode::Fields { entries } => match shapes.get(ty) {
            Some(Shape::Map(..)) => true,
            Some(Shape::Struct { module, fields, .. }) => {
                entries.iter().all(|(key, value)| match pattern_atom(key) {
                    Some("__struct__") => pattern_atom(value).is_none_or(|tag| tag == module),
                    Some(name) => fields
                        .binary_search_by(|(field, _)| field.as_str().cmp(name))
                        .is_ok(),
                    None => true,
                })
            }
            _ => false,
        },
        PatternNode::List { tail, .. } => {
            shapes.is_flattenable_list(ty) || (tail.is_some() && shapes.is_elixir_list(ty))
        }
        PatternNode::Literal { .. } if pattern_atom(pattern).is_some() => ty.is_atom(),
        PatternNode::Segments { .. } => ty.is_bit_sequence(),
        _ => true,
    }
}

pub(super) fn alias_tuple_tag(
    pattern: &Pattern,
    source: Type,
    member: Type,
    shapes: &Shapes,
) -> bool {
    match &pattern.node {
        PatternNode::Alias { left, right } => {
            alias_tuple_tag(left, source, member, shapes)
                && alias_tuple_tag(right, source, member, shapes)
        }
        PatternNode::Tuple { items } => items
            .first()
            .and_then(pattern_atom)
            .is_none_or(|tag| shapes.may_have_tuple_tag(source, member, tag)),
        _ => true,
    }
}

pub(super) fn subject_layout(pattern: &Pattern, ty: Type, shapes: &Shapes) -> bool {
    match &pattern.node {
        PatternNode::Fields { .. } => TypePredicate::Map.result_for(ty, shapes) == Some(true),
        PatternNode::Alias { left, right } => {
            subject_layout(left, ty, shapes) && subject_layout(right, ty, shapes)
        }
        _ => alias_layout(pattern, ty, shapes),
    }
}

pub(super) fn case_root_versions(pattern: &Pattern, versions: &mut Vec<u32>) {
    match &pattern.node {
        PatternNode::Variable {
            version: Some(version),
        } => versions.push(*version),
        PatternNode::Alias { left, right } => {
            case_root_versions(left, versions);
            case_root_versions(right, versions);
        }
        _ => {}
    }
}

pub(super) fn case_pattern_covers(pattern: &Pattern, ty: Type, shapes: &Shapes) -> bool {
    match &pattern.node {
        PatternNode::Variable { .. } | PatternNode::Wildcard => true,
        PatternNode::Fields { entries } => match entries.as_slice() {
            [] => TypePredicate::Map.result_for(ty, shapes) == Some(true),
            [(key, tag)] if pattern_atom(key) == Some("__struct__") => {
                matches!(
                    shapes.get(ty),
                    Some(Shape::Struct { module, .. }) if pattern_atom(tag) == Some(module.as_str())
                )
            }
            _ => false,
        },
        PatternNode::Alias { left, right } => {
            case_pattern_covers(left, ty, shapes) && case_pattern_covers(right, ty, shapes)
        }
        // A tuple of patterns that each take every value of their field takes
        // every tuple of that size, unless a repeated variable demands equal
        // fields.
        PatternNode::Tuple { items } => match shapes.get(ty) {
            Some(Shape::Tuple(fields)) if fields.len() == items.len() => {
                distinct_variables(pattern, &mut BTreeSet::new())
                    && items.iter().zip(fields).all(|(item, &field)| {
                        shapes
                            .alternatives(&field)
                            .iter()
                            .all(|&alternative| case_pattern_covers(item, alternative, shapes))
                    })
            }
            _ => false,
        },
        _ => false,
    }
}

/// Whether no variable occurs twice in a tuple pattern, so that it puts no
/// equality constraint between its fields.
fn distinct_variables(pattern: &Pattern, seen: &mut BTreeSet<u32>) -> bool {
    match &pattern.node {
        PatternNode::Variable {
            version: Some(version),
        } => seen.insert(*version),
        PatternNode::Tuple { items } => items.iter().all(|item| distinct_variables(item, seen)),
        PatternNode::Alias { left, right } => {
            distinct_variables(left, seen) && distinct_variables(right, seen)
        }
        _ => true,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum GuardFact {
    Boolean(bool),
    Invalid,
    Unknown,
}

impl GuardFact {
    pub(super) fn may_succeed(self) -> bool {
        matches!(self, Self::Boolean(true) | Self::Unknown)
    }
}

// An invalid operand fails the enclosing guard, including under negation.
// An unknown operand does not provide enough information to exclude a layout.
pub(super) fn case_guard_result(
    guard: &Expr,
    versions: &[u32],
    ty: Type,
    shapes: &Shapes,
) -> GuardFact {
    if let Node::Atom { value, .. } = &guard.node {
        return match value.as_str() {
            "true" => GuardFact::Boolean(true),
            "false" => GuardFact::Boolean(false),
            _ => GuardFact::Unknown,
        };
    }
    let Node::Call {
        module: Some(module),
        name,
        args,
    } = &guard.node
    else {
        return GuardFact::Unknown;
    };
    if !matches!(module.as_str(), "erlang" | "Kernel") {
        return GuardFact::Unknown;
    }
    match args.as_slice() {
        [operand] if name == "not" => match case_guard_result(operand, versions, ty, shapes) {
            GuardFact::Boolean(result) => GuardFact::Boolean(!result),
            other => other,
        },
        [left, right]
            if matches!(
                (module.as_str(), name.as_str()),
                ("Kernel", "and") | ("erlang", "andalso")
            ) =>
        {
            match case_guard_result(left, versions, ty, shapes) {
                GuardFact::Boolean(true) => case_guard_result(right, versions, ty, shapes),
                other => other,
            }
        }
        [left, right]
            if matches!(
                (module.as_str(), name.as_str()),
                ("Kernel", "or") | ("erlang", "orelse")
            ) =>
        {
            match case_guard_result(left, versions, ty, shapes) {
                GuardFact::Boolean(false) => case_guard_result(right, versions, ty, shapes),
                other => other,
            }
        }
        [first, second] if name == "is_map_key" => {
            let map = if module == "erlang" { second } else { first };
            if matches!(map.node, Node::Variable { version } if versions.contains(&version))
                && TypePredicate::Map.result_for(ty, shapes) == Some(false)
            {
                GuardFact::Invalid
            } else {
                GuardFact::Unknown
            }
        }
        [function, arity] if name == "is_function" => {
            let Node::Integer { decimal } = &arity.node else {
                return GuardFact::Unknown;
            };
            let Ok(arity) = decimal.parse::<i64>() else {
                return GuardFact::Unknown;
            };
            let Ok(arity) = usize::try_from(arity) else {
                return GuardFact::Invalid;
            };
            if matches!(function.node, Node::Variable { version } if versions.contains(&version)) {
                GuardFact::Boolean(shapes.function_arity(ty) == Some(arity))
            } else {
                GuardFact::Unknown
            }
        }
        [left, right] => {
            let Some(comparison) = Comparison::from_call(name) else {
                return GuardFact::Unknown;
            };
            let left = guard_integer(left, versions, ty, shapes);
            let right = guard_integer(right, versions, ty, shapes);
            let (left, right) = match (left, right) {
                (Ok(Some(left)), Ok(Some(right))) => (left, right),
                (Err(()), _) | (_, Err(())) => return GuardFact::Invalid,
                _ => return GuardFact::Unknown,
            };
            GuardFact::Boolean(match comparison {
                Comparison::Equal | Comparison::ExactEqual => left == right,
                Comparison::NotEqual | Comparison::ExactNotEqual => left != right,
                Comparison::Less => left < right,
                Comparison::LessEqual => left <= right,
                Comparison::Greater => left > right,
                Comparison::GreaterEqual => left >= right,
            })
        }
        [
            Expr {
                node: Node::Variable { version },
                ..
            },
        ] if versions.contains(version) => TypePredicate::from_call(name)
            .and_then(|predicate| predicate.result_for(ty, shapes))
            .map_or(GuardFact::Unknown, GuardFact::Boolean),
        _ => GuardFact::Unknown,
    }
}

fn guard_integer(
    expression: &Expr,
    versions: &[u32],
    ty: Type,
    shapes: &Shapes,
) -> Result<Option<i64>, ()> {
    if let Node::Integer { decimal } = &expression.node {
        return Ok(decimal.parse().ok());
    }
    let Node::Call {
        module: Some(module),
        name,
        args,
    } = &expression.node
    else {
        return Ok(None);
    };
    if !matches!(module.as_str(), "erlang" | "Kernel")
        || !matches!(
            name.as_str(),
            "tuple_size" | "map_size" | "bit_size" | "byte_size" | "length"
        )
    {
        return Ok(None);
    }
    let [
        Expr {
            node: Node::Variable { version },
            ..
        },
    ] = args.as_slice()
    else {
        return Ok(None);
    };
    if !versions.contains(version) {
        return Ok(None);
    }
    match (name.as_str(), shapes.get(ty)) {
        ("length", Some(Shape::List(None))) => Ok(Some(0)),
        ("length", _)
            if shapes
                .alternatives(&ty)
                .iter()
                .any(|&member| shapes.is_flattenable_list(member)) =>
        {
            Ok(None)
        }
        ("tuple_size", Some(Shape::Tuple(fields))) => Ok(i64::try_from(fields.len()).ok()),
        ("map_size", Some(Shape::Struct { fields, .. })) => {
            Ok(i64::try_from(fields.len() + 1).ok())
        }
        ("map_size", Some(Shape::Map(None, _))) => Ok(Some(0)),
        ("map_size", Some(Shape::Map(..))) | ("tuple_size", Some(Shape::Union(_))) => Ok(None),
        ("map_size", Some(Shape::Union(members)))
            if members
                .iter()
                .any(|&member| TypePredicate::Map.result_for(member, shapes) == Some(true)) =>
        {
            Ok(None)
        }
        ("bit_size" | "byte_size", _)
            if shapes
                .alternatives(&ty)
                .iter()
                .any(|ty| ty.is_bit_sequence()) =>
        {
            Ok(None)
        }
        _ => Err(()),
    }
}

/// The atoms a clause takes from its subject when it takes only atoms: a
/// literal atom pattern without guards, or a variable pattern whose guard
/// compares it with atoms, such as the `x when x in [false, nil]` clause
/// that `||` expands to.
pub(super) fn clause_atoms(clause: &Clause, subject: Option<u32>) -> Option<BTreeSet<String>> {
    let [pattern] = clause.patterns.as_slice() else {
        return None;
    };
    if let Some(atom) = pattern_atom(pattern) {
        return clause
            .guards
            .is_empty()
            .then(|| BTreeSet::from([atom.to_owned()]));
    }
    let PatternNode::Variable { version } = &pattern.node else {
        return None;
    };
    let versions: Vec<u32> = version.iter().copied().chain(subject).collect();
    let [guard] = clause.guards.as_slice() else {
        return None;
    };
    guard_atoms(guard, &versions)
}

fn guard_atoms(guard: &Expr, versions: &[u32]) -> Option<BTreeSet<String>> {
    let Node::Call {
        module: Some(module),
        name,
        args,
    } = &guard.node
    else {
        return None;
    };
    match (module.as_str(), name.as_str(), args.as_slice()) {
        ("erlang", "orelse", [left, right]) | ("Kernel", "or", [left, right]) => {
            let mut atoms = guard_atoms(left, versions)?;
            atoms.extend(guard_atoms(right, versions)?);
            Some(atoms)
        }
        ("erlang", "=:=" | "==", [left, right]) | ("Kernel", "===" | "==", [left, right]) => {
            match (&left.node, &right.node) {
                (Node::Variable { version }, Node::Atom { value, .. })
                | (Node::Atom { value, .. }, Node::Variable { version })
                    if versions.contains(version) =>
                {
                    Some(BTreeSet::from([value.clone()]))
                }
                _ => None,
            }
        }
        _ => None,
    }
}
