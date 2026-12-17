//! Term order for ordered comparisons (`<`, `<=`, `>`, `>=`) whose operands
//! are not both scalars. Erlang orders terms by class first, number < atom <
//! reference < fun < port < pid < tuple < map < list < bitstring, and within
//! a class orders numbers by value (so 1 and 1.0 are equal in order), atoms
//! by name, tuples by size and then element by element, lists element by
//! element with a proper prefix first, maps by size, then their keys in
//! ascending order, then their values in key order, pids by creation, and
//! bitstrings bit by bit. Map keys are compared exactly: every integer comes
//! before every float, and -0.0 before 0.0, so keys that differ only in
//! number type stay distinct. Each pair of operand types gets one generated
//! function that returns an `Ordering`; a union dispatches on its variant,
//! so recursive types need no special case. Analysis admits only operands
//! whose values have such an order (`Shapes::is_orderable`).

use super::equality::{needs_structural, type_id};
use super::{Representation, scalar_order};
use crate::analysis::{ExprKind, Program, Type};
use crate::compare::Comparison;
use crate::shapes::Repr;
use crate::shapes::{Shape, Shapes};
use std::collections::BTreeSet;
use std::fmt::Write as _;

#[derive(Default)]
pub(super) struct Order {
    pub source: String,
    pub mixed_numeric: bool,
    emitted: BTreeSet<(bool, Repr, Repr)>,
}

/// The entries of one side of a map comparison: a struct's keys are known
/// when the program is built, while a map's are sorted when it runs.
enum Entries<'a> {
    Empty,
    Dynamic {
        key: Type,
        value: Type,
    },
    Struct {
        module: &'a str,
        fields: &'a [(String, Type)],
    },
}

/// A known key of a struct, in key order, and how to reach its value.
struct StaticEntry {
    key: String,
    value: String,
    ty: Type,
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
                    order.require(false, left.ty, right.ty, representation);
                }
                // Long list subtraction sorts the right list and searches it.
                if let ExprKind::ListSubtract {
                    left_element: Some(item),
                    right_element: Some(removed),
                    ..
                } = &expr.kind
                    && sorted_subtraction(*item, *removed, representation.shapes)
                {
                    order.require(false, *item, *removed, representation);
                    order.require(false, *removed, *removed, representation);
                }
            });
        }
        order
    }

    /// The function that orders `left` against `right`: in term order, or,
    /// when `exact`, in the exact order of map keys.
    fn require(
        &mut self,
        exact: bool,
        left: Type,
        right: Type,
        representation: Representation<'_>,
    ) -> String {
        let key = (
            exact,
            representation.shapes.repr(left),
            representation.shapes.repr(right),
        );
        let name = if exact {
            exact_function_name(key.1, key.2)
        } else {
            function_name(key.1, key.2)
        };
        if self.emitted.insert(key) {
            let body = self.body(exact, left, right, representation);
            writeln!(
                self.source,
                "fn {name}(_left: &{}, _right: &{}) -> std::cmp::Ordering {{ {body} }}\n",
                representation.rust_type(left),
                representation.rust_type(right)
            )
            .unwrap();
        }
        name
    }

    fn body(
        &mut self,
        exact: bool,
        left: Type,
        right: Type,
        representation: Representation<'_>,
    ) -> String {
        let shapes = representation.shapes;
        if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(left) {
            let mut body = String::from("match _left { ");
            for (index, member) in members.iter().enumerate() {
                let name = self.require(exact, *member, right, representation);
                write!(
                    body,
                    "Shape{id}::V{index}(member) => {name}(member, _right), "
                )
                .unwrap();
            }
            body.push('}');
            return body;
        }
        if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(right) {
            let mut body = String::from("match _right { ");
            for (index, member) in members.iter().enumerate() {
                let name = self.require(exact, left, *member, representation);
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
            let compare = self.require(exact, left_element, right_element, representation);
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
                    let compare = self.require(exact, left_field, right_field, representation);
                    write!(
                        body,
                        ".then_with(|| {compare}(&_left.{index}, &_right.{index}))"
                    )
                    .unwrap();
                }
            }
            return body;
        }
        if let (Some(Shape::Struct { .. }), Some(Shape::Map(Some(_), _))) =
            (shapes.get(left), shapes.get(right))
        {
            let compare = self.require(exact, right, left, representation);
            return format!("{compare}(_right, _left).reverse()");
        }
        if let (Some(left_entries), Some(right_entries)) =
            (entries(left, shapes), entries(right, shapes))
        {
            return self.map_order(exact, left_entries, right_entries, representation);
        }
        if let (Some(Shape::ActorPid), Some(Shape::ActorPid)) =
            (shapes.get(left), shapes.get(right))
        {
            // Pids of one runtime are numbered as they are created, as a
            // node numbers its local pids.
            return "(_left.runtime, _left.process).cmp(&(_right.runtime, _right.process))".into();
        }
        if exact && shapes.is_scalar(left) && shapes.is_scalar(right) {
            match (left, right) {
                (Type::Integer, Type::Float) => return "std::cmp::Ordering::Less".into(),
                (Type::Float, Type::Integer) => return "std::cmp::Ordering::Greater".into(),
                (Type::Float, Type::Float) => {
                    return "{ let (_l, _r) = (f64::from_bits(_left.0), f64::from_bits(_right.0)); _l.partial_cmp(&_r).expect(\"finite floats\").then_with(|| _r.is_sign_negative().cmp(&_l.is_sign_negative())) }".into();
                }
                _ => {}
            }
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

    /// Maps and structs by size, then keys in exact order, then values in key
    /// order, in term order unless the whole comparison is exact.
    fn map_order(
        &mut self,
        exact: bool,
        left: Entries<'_>,
        right: Entries<'_>,
        representation: Representation<'_>,
    ) -> String {
        if matches!(left, Entries::Empty) || matches!(right, Entries::Empty) {
            // Equal sizes mean both are empty.
            return format!("{}.cmp(&{})", size("_left", &left), size("_right", &right));
        }
        let mut body = format!(
            "let _size = {}.cmp(&{}); if _size.is_ne() {{ return _size; }} ",
            size("_left", &left),
            size("_right", &right)
        );
        match (left, right) {
            (
                Entries::Struct {
                    module: left_module,
                    fields: left_fields,
                },
                Entries::Struct {
                    module: right_module,
                    fields: right_fields,
                },
            ) => {
                let left_entries = static_entries("_left", left_module, left_fields);
                let right_entries = static_entries("_right", right_module, right_fields);
                if left_entries.len() != right_entries.len() {
                    return format!(
                        "std::cmp::Ordering::{:?}",
                        left_entries.len().cmp(&right_entries.len())
                    );
                }
                let keys = left_entries
                    .iter()
                    .map(|entry| entry.key.as_bytes())
                    .cmp(right_entries.iter().map(|entry| entry.key.as_bytes()));
                if keys.is_ne() {
                    return format!("std::cmp::Ordering::{keys:?}");
                }
                body = String::from("std::cmp::Ordering::Equal");
                for (left_entry, right_entry) in left_entries.iter().zip(&right_entries) {
                    let compare =
                        self.require(exact, left_entry.ty, right_entry.ty, representation);
                    write!(
                        body,
                        ".then_with(|| {compare}({}, {}))",
                        left_entry.value, right_entry.value
                    )
                    .unwrap();
                }
                return body;
            }
            (
                Entries::Dynamic {
                    key: left_key,
                    value: left_value,
                },
                Entries::Dynamic {
                    key: right_key,
                    value: right_value,
                },
            ) => {
                body.push_str(&self.sorted_entries("_left", left_key, representation));
                body.push_str(&self.sorted_entries("_right", right_key, representation));
                let keys = self.require(true, left_key, right_key, representation);
                let values = self.require(exact, left_value, right_value, representation);
                write!(
                    body,
                    "for (_l, _r) in _left_entries.iter().zip(&_right_entries) {{ let _order = {keys}(_l.0, _r.0); if _order.is_ne() {{ return _order; }} }} for (_l, _r) in _left_entries.iter().zip(&_right_entries) {{ let _order = {values}(_l.1, _r.1); if _order.is_ne() {{ return _order; }} }} std::cmp::Ordering::Equal"
                )
                .unwrap();
            }
            (Entries::Dynamic { key, value }, Entries::Struct { module, fields }) => {
                body.push_str(&self.sorted_entries("_left", key, representation));
                let known = static_entries("_right", module, fields);
                for (index, entry) in known.iter().enumerate() {
                    let compare = self.require(true, key, Type::ATOM, representation);
                    write!(body, "let _order = {compare}(_left_entries[{index}].0, &{:?}); if _order.is_ne() {{ return _order; }} ", entry.key).unwrap();
                }
                for (index, entry) in known.iter().enumerate() {
                    let compare = self.require(exact, value, entry.ty, representation);
                    write!(body, "let _order = {compare}(_left_entries[{index}].1, {}); if _order.is_ne() {{ return _order; }} ", entry.value).unwrap();
                }
                body.push_str("std::cmp::Ordering::Equal");
            }
            _ => unreachable!("empty maps are handled above and a struct before a map is reversed"),
        }
        body
    }

    /// Binds `{side}_entries` to the side's entries sorted by key.
    fn sorted_entries(
        &mut self,
        side: &str,
        key: Type,
        representation: Representation<'_>,
    ) -> String {
        let compare = self.require(true, key, key, representation);
        format!(
            "let mut {side}_entries: Vec<_> = {side}.iter().collect(); {side}_entries.sort_by(|_a, _b| {compare}(_a.0, _b.0)); "
        )
    }
}

/// The map-like entries of a type, if it is a map or a struct.
fn entries(ty: Type, shapes: &Shapes) -> Option<Entries<'_>> {
    match shapes.get(ty)? {
        Shape::Map(None, _) => Some(Entries::Empty),
        Shape::Map(Some((key, value)), _) => Some(Entries::Dynamic {
            key: *key,
            value: *value,
        }),
        Shape::Struct { module, fields, .. } => Some(Entries::Struct { module, fields }),
        _ => None,
    }
}

fn size(side: &str, entries: &Entries<'_>) -> String {
    match entries {
        Entries::Empty => "0usize".into(),
        Entries::Dynamic { .. } => format!("{side}.len()"),
        Entries::Struct { fields, .. } => format!("{}usize", fields.len() + 1),
    }
}

/// A struct's keys, `__struct__` among them, in key order: atoms order by
/// name, and UTF-8 bytes order as their code points do.
fn static_entries(side: &str, module: &str, fields: &[(String, Type)]) -> Vec<StaticEntry> {
    let mut entries = vec![StaticEntry {
        key: "__struct__".into(),
        value: format!("&{module:?}"),
        ty: Type::ATOM,
    }];
    for (index, (field, ty)) in fields.iter().enumerate() {
        entries.push(StaticEntry {
            key: field.clone(),
            value: format!("&{side}.{index}"),
            ty: *ty,
        });
    }
    entries.sort_by(|left, right| left.key.as_bytes().cmp(right.key.as_bytes()));
    entries
}

/// Whether `--` can sort its right list: both element types have a term order.
pub(super) fn sorted_subtraction(item: Type, removed: Type, shapes: &Shapes) -> bool {
    shapes.is_orderable(item) && shapes.is_orderable(removed)
}

pub(super) fn function_name(left: Repr, right: Repr) -> String {
    format!("order_{}_{}", type_id(left), type_id(right))
}

fn exact_function_name(left: Repr, right: Repr) -> String {
    format!("order_exact_{}_{}", type_id(left), type_id(right))
}

/// The rank of a value's class in Erlang's term order.
fn class(ty: Type, shapes: &Shapes) -> Option<u8> {
    match ty {
        Type::Integer | Type::Float => Some(0),
        Type::Atom(_) => Some(1),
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
