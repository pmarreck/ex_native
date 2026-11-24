use super::{Representation, coerce, scalar_order, type_name};
use crate::analysis::{ExprKind, Program, Type};
use crate::compare::Comparison;
use crate::shapes::Shape;
use std::collections::BTreeSet;
use std::fmt::Write as _;

#[derive(Default)]
pub(super) struct Equality {
    pub source: String,
    pub mixed_numeric: bool,
    emitted: BTreeSet<(bool, Type, Type)>,
}

impl Equality {
    pub fn collect(program: &Program, representation: Representation<'_>) -> Self {
        let mut equality = Self::default();
        for function in program.functions.values() {
            function.body.walk(&mut |expr| {
                if let ExprKind::Compare(operation, left, right) = &expr.kind
                    && needs_structural(left.ty, right.ty, representation)
                {
                    equality.require(operation.exact(), left.ty, right.ty, representation);
                }
            });
        }
        equality
    }

    fn require(
        &mut self,
        exact: bool,
        left: Type,
        right: Type,
        representation: Representation<'_>,
    ) -> String {
        let name = function_name(exact, left, right);
        if self.emitted.insert((exact, left, right)) {
            let test = self.test(exact, left, right, representation);
            writeln!(
                self.source,
                "fn {name}(_left: &{}, _right: &{}) -> bool {{ {test} }}\n",
                type_name(left, representation),
                type_name(right, representation)
            )
            .unwrap();
        }
        name
    }

    fn test(
        &mut self,
        exact: bool,
        left: Type,
        right: Type,
        representation: Representation<'_>,
    ) -> String {
        let shapes = representation.shapes;
        if let (Type::Shape(id), Some(Shape::Union(members))) = (left, shapes.get(left)) {
            let mut test = String::from("match _left { ");
            for (index, member) in members.iter().enumerate() {
                let name = self.require(exact, *member, right, representation);
                write!(
                    test,
                    "Shape{id}::V{index}(member) => {name}(member, _right), "
                )
                .unwrap();
            }
            test.push('}');
            return test;
        }
        if let (Type::Shape(id), Some(Shape::Union(members))) = (right, shapes.get(right)) {
            let mut test = String::from("match _right { ");
            for (index, member) in members.iter().enumerate() {
                let name = self.require(exact, left, *member, representation);
                write!(
                    test,
                    "Shape{id}::V{index}(member) => {name}(_left, member), "
                )
                .unwrap();
            }
            test.push('}');
            return test;
        }
        if let (Some(left), Some(right)) = (shapes.list_element(left), shapes.list_element(right)) {
            let (Some(left), Some(right)) = (left, right) else {
                return "_left.len() == _right.len()".into();
            };
            let compare = self.require(exact, left, right, representation);
            return format!(
                "_left.len() == _right.len() && _left.iter().zip(_right.iter()).all(|(left, right)| {compare}(left, right))"
            );
        }
        match (shapes.get(left), shapes.get(right)) {
            (Some(Shape::Tuple(left)), Some(Shape::Tuple(right))) => {
                if left.len() != right.len() {
                    return "false".into();
                }
                if left.is_empty() {
                    return "true".into();
                }
                left.iter()
                    .zip(right)
                    .enumerate()
                    .map(|(index, (left, right))| {
                        let compare = self.require(exact, *left, *right, representation);
                        format!("{compare}(&_left.{index}, &_right.{index})")
                    })
                    .collect::<Vec<_>>()
                    .join(" && ")
            }
            (Some(Shape::Map(left)), Some(Shape::Map(right))) => {
                let (Some((left_key, left_value)), Some((right_key, right_value))) = (left, right)
                else {
                    return "_left.len() == _right.len()".into();
                };
                if !shapes.overlaps(*left_key, *right_key) {
                    return "_left.is_empty() && _right.is_empty()".into();
                }
                let lookup = map_lookup("_right", "key", *left_key, *right_key, representation);
                let compare = self.require(exact, *left_value, *right_value, representation);
                format!(
                    "_left.len() == _right.len() && _left.iter().all(|(key, left)| ({lookup}).is_some_and(|right| {compare}(left, right)))"
                )
            }
            _ if !needs_structural(left, right, representation) => {
                let operation = if exact {
                    Comparison::ExactEqual
                } else {
                    Comparison::Equal
                };
                self.mixed_numeric |= !exact
                    && matches!(
                        (left, right),
                        (Type::Integer, Type::Float) | (Type::Float, Type::Integer)
                    );
                let order = scalar_order(operation, left, right, representation);
                format!("({order}).is_eq()")
            }
            _ => "false".into(),
        }
    }
}

pub(super) fn needs_structural(
    left: Type,
    right: Type,
    representation: Representation<'_>,
) -> bool {
    let shapes = representation.shapes;
    !shapes.is_scalar(left) || !shapes.is_scalar(right)
}

pub(super) fn function_name(exact: bool, left: Type, right: Type) -> String {
    let mode = if exact { "exact" } else { "loose" };
    format!("equal_{mode}_{}_{}", type_id(left), type_id(right))
}

fn type_id(ty: Type) -> String {
    match ty {
        Type::Atom => "atom".into(),
        Type::Binary => "binary".into(),
        Type::BinaryList => "binary_list".into(),
        Type::Float => "float".into(),
        Type::Integer => "int".into(),
        Type::Shape(id) => format!("shape{id}"),
    }
}

pub(super) fn map_lookup(
    map: &str,
    key: &str,
    source: Type,
    domain: Type,
    representation: Representation<'_>,
) -> String {
    let shapes = representation.shapes;
    if source == domain {
        return format!("{map}.get({key})");
    }
    if !shapes.overlaps(source, domain) {
        return "None".into();
    }
    if let (Type::Shape(id), Some(Shape::Union(members))) = (source, shapes.get(source)) {
        let mut lookup = format!("match {key} {{ ");
        for (index, member) in members.iter().enumerate() {
            let found = map_lookup(map, "member", *member, domain, representation);
            write!(lookup, "Shape{id}::V{index}(member) => {found}, ").unwrap();
        }
        lookup.push('}');
        return lookup;
    }
    let key = match source {
        Type::Binary if representation.owned_binary => format!("({key}).clone()"),
        Type::Integer if representation.bigint => format!("({key}).clone()"),
        _ => format!("*({key})"),
    };
    let key = coerce(&key, source, domain, shapes);
    format!("{map}.get(&({key}))")
}
