//! Term order for ordered comparisons (`<`, `<=`, `>`, `>=`) whose operands
//! are not both scalars. Erlang orders terms by class first, number < atom <
//! reference < fun < port < pid < tuple < map < list < bitstring, and within
//! a class orders numbers by value (so 1 and 1.0 are equal in order), atoms
//! by name, tuples by size and then element by element, lists element by
//! element with a proper prefix first, and bitstrings bit by bit. Each pair
//! of operand types gets one generated function that returns an `Ordering`;
//! a union dispatches on its variant, so recursive types need no special
//! case. Analysis admits only operands whose values have such an order
//! (`Shapes::is_orderable`).

use super::equality::{needs_structural, type_id};
use super::{Representation, scalar_order, type_name};
use crate::analysis::{ExprKind, Program, Type};
use crate::compare::Comparison;
use crate::shapes::{Shape, Shapes};
use std::collections::BTreeSet;
use std::fmt::Write as _;

#[derive(Default)]
pub(super) struct Order {
    pub source: String,
    pub mixed_numeric: bool,
    emitted: BTreeSet<(Type, Type)>,
}

impl Order {
    pub fn collect(program: &Program, representation: Representation<'_>) -> Self {
        let mut order = Self::default();
        for function in program.functions.values() {
            function.body.walk(&mut |expr| {
                if let ExprKind::Compare(operation, left, right) = &expr.kind
                    && !operation.equality()
                    && needs_structural(left.ty, right.ty, representation)
                {
                    order.require(left.ty, right.ty, representation);
                }
                // Long list subtraction sorts the right list and searches it.
                if let ExprKind::ListSubtract {
                    left_element: Some(item),
                    right_element: Some(removed),
                    ..
                } = &expr.kind
                    && sorted_subtraction(*item, *removed, representation.shapes)
                {
                    order.require(*item, *removed, representation);
                    order.require(*removed, *removed, representation);
                }
            });
        }
        order
    }

    fn require(&mut self, left: Type, right: Type, representation: Representation<'_>) -> String {
        let name = function_name(left, right);
        if self.emitted.insert((left, right)) {
            let body = self.body(left, right, representation);
            writeln!(
                self.source,
                "fn {name}(_left: &{}, _right: &{}) -> std::cmp::Ordering {{ {body} }}\n",
                type_name(left, representation),
                type_name(right, representation)
            )
            .unwrap();
        }
        name
    }

    fn body(&mut self, left: Type, right: Type, representation: Representation<'_>) -> String {
        let shapes = representation.shapes;
        if let (Type::Shape(id), Some(Shape::Union(members))) = (left, shapes.get(left)) {
            let mut body = String::from("match _left { ");
            for (index, member) in members.iter().enumerate() {
                let name = self.require(*member, right, representation);
                write!(
                    body,
                    "Shape{id}::V{index}(member) => {name}(member, _right), "
                )
                .unwrap();
            }
            body.push('}');
            return body;
        }
        if let (Type::Shape(id), Some(Shape::Union(members))) = (right, shapes.get(right)) {
            let mut body = String::from("match _right { ");
            for (index, member) in members.iter().enumerate() {
                let name = self.require(left, *member, representation);
                write!(
                    body,
                    "Shape{id}::V{index}(member) => {name}(_left, member), "
                )
                .unwrap();
            }
            body.push('}');
            return body;
        }
        if let (Some(left_element), Some(right_element)) =
            (shapes.list_element(left), shapes.list_element(right))
        {
            // A list known to be empty has no elements to compare, so the
            // shorter list comes first.
            let (Some(left_element), Some(right_element)) = (left_element, right_element) else {
                return "_left.len().cmp(&_right.len())".into();
            };
            let compare = self.require(left_element, right_element, representation);
            return format!(
                "let mut _others = _right.iter(); for _item in _left.iter() {{ let Some(_other) = _others.next() else {{ return std::cmp::Ordering::Greater; }}; let _order = {compare}(_item, _other); if _order.is_ne() {{ return _order; }} }} if _others.next().is_some() {{ std::cmp::Ordering::Less }} else {{ std::cmp::Ordering::Equal }}"
            );
        }
        if let (Some(Shape::Tuple(left_fields)), Some(Shape::Tuple(right_fields))) =
            (shapes.get(left), shapes.get(right))
        {
            let size = left_fields.len().cmp(&right_fields.len());
            let mut body = format!("std::cmp::Ordering::{size:?}");
            if size.is_eq() {
                let fields: Vec<_> = left_fields
                    .iter()
                    .copied()
                    .zip(right_fields.iter().copied())
                    .collect();
                for (index, (left_field, right_field)) in fields.into_iter().enumerate() {
                    let compare = self.require(left_field, right_field, representation);
                    write!(
                        body,
                        ".then_with(|| {compare}(&_left.{index}, &_right.{index}))"
                    )
                    .unwrap();
                }
            }
            return body;
        }
        if shapes.is_scalar(left) && shapes.is_scalar(right) {
            self.mixed_numeric |= matches!(
                (left, right),
                (Type::Integer, Type::Float) | (Type::Float, Type::Integer)
            );
            return scalar_order(Comparison::Less, left, right, representation).into();
        }
        let (Some(left_class), Some(right_class)) = (class(left, shapes), class(right, shapes))
        else {
            unreachable!("analysis admits only operands with a term order")
        };
        assert_ne!(
            left_class, right_class,
            "analysis admits only classes whose members it can order"
        );
        if left_class < right_class {
            "std::cmp::Ordering::Less".into()
        } else {
            "std::cmp::Ordering::Greater".into()
        }
    }
}

/// Whether `--` can sort its right list: both element types have a term order.
pub(super) fn sorted_subtraction(item: Type, removed: Type, shapes: &Shapes) -> bool {
    shapes.is_orderable(item) && shapes.is_orderable(removed)
}

pub(super) fn function_name(left: Type, right: Type) -> String {
    format!("order_{}_{}", type_id(left), type_id(right))
}

/// The rank of a value's class in Erlang's term order.
fn class(ty: Type, shapes: &Shapes) -> Option<u8> {
    match ty {
        Type::Integer | Type::Float => Some(0),
        Type::Atom => Some(1),
        Type::BinaryList => Some(8),
        Type::Binary | Type::Bitstring => Some(9),
        Type::Shape(_) => match shapes.get(ty)? {
            Shape::ActorReference | Shape::BinaryPatternReference => Some(2),
            Shape::Function { .. } | Shape::Closure { .. } => Some(3),
            Shape::TcpSocket | Shape::UdpSocket => Some(4),
            Shape::RawFile { .. } => Some(6),
            Shape::ActorPid => Some(5),
            Shape::Tuple(_) => Some(6),
            Shape::Map(..) | Shape::Struct { .. } | Shape::RegexProgram => Some(7),
            Shape::List(_)
            | Shape::RecursiveList(_)
            | Shape::ImproperCons { .. }
            | Shape::ImproperList { .. }
            | Shape::ListPrefix { .. } => Some(8),
            _ => None,
        },
    }
}
