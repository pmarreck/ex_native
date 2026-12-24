use super::{Representation, map_keys, needs_clone, scalar_order};
use crate::analysis::{ExprKind, Program, Type};
use crate::compare::Comparison;
use crate::shapes::Repr;
use crate::shapes::Shape;
use std::collections::BTreeSet;
use std::fmt::Write as _;

#[derive(Default)]
pub(super) struct Equality {
    pub source: String,
    pub mixed_numeric: bool,
    emitted: BTreeSet<(bool, Repr, Repr)>,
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
                if let ExprKind::ListMember(needle, list) = &expr.kind {
                    for &member in representation.shapes.alternatives(&list.ty) {
                        if let Some(Some(item)) = representation.shapes.list_element(member) {
                            equality.require(true, needle.ty, item, representation);
                        }
                    }
                }
                if let ExprKind::ListDedup {
                    element: Some(item),
                    ..
                }
                | ExprKind::ListMyers {
                    element: Some(item),
                    ..
                } = &expr.kind
                {
                    equality.require(true, *item, *item, representation);
                }
                if let ExprKind::ListSubtract {
                    left_element: Some(item),
                    right_element: Some(removed),
                    ..
                } = &expr.kind
                {
                    equality.require(true, *item, *removed, representation);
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
        let key = (
            exact,
            representation.shapes.repr(left),
            representation.shapes.repr(right),
        );
        let name = function_name(exact, key.1, key.2);
        if self.emitted.insert(key) {
            let test = self.test(exact, left, right, representation);
            writeln!(
                self.source,
                "fn {name}(_left: &{}, _right: &{}) -> bool {{ {test} }}\n",
                representation.rust_type(left),
                representation.rust_type(right)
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
        if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(left) {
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
        if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(right) {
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
            (
                Some(Shape::ImproperCons {
                    head: left_head,
                    tail: left_tail,
                }),
                Some(Shape::ImproperCons {
                    head: right_head,
                    tail: right_tail,
                }),
            ) => self.product(
                exact,
                [(*left_head, *right_head), (*left_tail, *right_tail)].into_iter(),
                representation,
            ),
            (
                Some(Shape::ImproperList {
                    item: left_item,
                    terminal: left_terminal,
                }),
                Some(Shape::ImproperList {
                    item: right_item,
                    terminal: right_terminal,
                }),
            ) => {
                let item = self.require(exact, *left_item, *right_item, representation);
                let terminal = self.require(exact, *left_terminal, *right_terminal, representation);
                format!(
                    "_left.0.len() == _right.0.len() && _left.0.iter().zip(_right.0.iter()).all(|(left, right)| {item}(left, right)) && {terminal}(&_left.1, &_right.1)"
                )
            }
            (Some(Shape::ImproperList { item, terminal }), Some(Shape::ImproperCons { .. })) => {
                let (heads, tail) = shapes.cons_prefix(right);
                let mut test = format!("_left.0.len() == {} ", heads.len());
                let mut depth = String::new();
                for head in heads {
                    let compare = self.require(exact, *item, head, representation);
                    write!(
                        test,
                        "&& {compare}(_items.next().expect(\"cons cell index\"), &_right{depth}.0) "
                    )
                    .unwrap();
                    depth.push_str(".1");
                }
                let compare = self.require(exact, *terminal, tail, representation);
                format!(
                    "{{ let mut _items = _left.0.iter(); {test}&& {compare}(&_left.1, &_right{depth}) }}"
                )
            }
            (Some(Shape::ImproperCons { .. }), Some(Shape::ImproperList { .. })) => {
                let compare = self.require(exact, right, left, representation);
                format!("{compare}(_right, _left)")
            }
            (Some(Shape::RecursiveList(leaf)), _) => {
                self.recursive_list(exact, *leaf, right, "_left", "_right", representation)
            }
            (_, Some(Shape::RecursiveList(_))) => {
                let compare = self.require(exact, right, left, representation);
                format!("{compare}(_right, _left)")
            }
            _ if left.is_bitstring_type() && right.is_bitstring_type() => "_left == _right".into(),
            (
                Some(Shape::Struct {
                    module: left_tag,
                    fields: left_fields,
                    ..
                }),
                Some(Shape::Struct {
                    module: right_tag,
                    fields: right_fields,
                    ..
                }),
            ) if left_tag == right_tag
                && left_fields
                    .iter()
                    .map(|(key, _)| key)
                    .eq(right_fields.iter().map(|(key, _)| key)) =>
            {
                self.product(
                    exact,
                    left_fields
                        .iter()
                        .zip(right_fields)
                        .map(|((_, left), (_, right))| (*left, *right)),
                    representation,
                )
            }
            (
                Some(Shape::Struct { module, fields, .. }),
                Some(Shape::Map(Some((key, value)), _)),
            ) => self.struct_map(exact, module, fields, (*key, *value), representation),
            (Some(Shape::Map(Some(_), _)), Some(Shape::Struct { .. })) => {
                let compare = self.require(exact, right, left, representation);
                format!("{compare}(_right, _left)")
            }
            (Some(Shape::Tuple(left)), Some(Shape::Tuple(right))) => {
                if left.len() != right.len() {
                    return "false".into();
                }
                self.product(
                    exact,
                    left.iter().copied().zip(right.iter().copied()),
                    representation,
                )
            }
            (
                Some(Shape::Function {
                    id: left,
                    remote: a,
                    module_atom: left_atom,
                }),
                Some(Shape::Function {
                    id: right,
                    remote: b,
                    module_atom: right_atom,
                }),
            ) => (left == right && a == b && left_atom == right_atom).to_string(),
            (Some(Shape::RegexProgram), Some(Shape::RegexProgram)) => {
                "_left.same_pattern(_right)".into()
            }
            (Some(Shape::ForeignHandle(left)), Some(Shape::ForeignHandle(right)))
                if left == right =>
            {
                "_left == _right".into()
            }
            (Some(Shape::ActorPid), Some(Shape::ActorPid))
            | (Some(Shape::TcpSocket), Some(Shape::TcpSocket))
            | (Some(Shape::RawFile { .. }), Some(Shape::RawFile { .. }))
            | (Some(Shape::UdpSocket), Some(Shape::UdpSocket))
            | (Some(Shape::BinaryPatternReference), Some(Shape::BinaryPatternReference))
            | (Some(Shape::ActorReference), Some(Shape::ActorReference)) => {
                "_left == _right".into()
            }
            (
                Some(Shape::Closure {
                    id: left_id,
                    captures: left,
                    captures_after_arguments: left_order,
                    ..
                }),
                Some(Shape::Closure {
                    id: right_id,
                    captures: right,
                    captures_after_arguments: right_order,
                    ..
                }),
            ) if left_id == right_id && left_order == right_order => self.product(
                exact,
                left.iter().copied().zip(right.iter().copied()),
                representation,
            ),
            (Some(Shape::Map(left, _)), Some(Shape::Map(right, _))) => {
                let (Some((left_key, left_value)), Some((right_key, right_value))) = (left, right)
                else {
                    return "_left.len() == _right.len()".into();
                };
                if !shapes.map_key_layouts_overlap(*left_key, *right_key) {
                    return "_left.is_empty() && _right.is_empty()".into();
                }
                let lookup = map_lookup("_right", "key", *left_key, *right_key, representation);
                let compare = self.require(exact, *left_value, *right_value, representation);
                format!(
                    "_left.len() == _right.len() && _left.unordered().all(|(key, left)| ({lookup}).is_some_and(|right| {compare}(left, right)))"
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

    fn recursive_list(
        &mut self,
        exact: bool,
        leaf: Type,
        other: Type,
        left: &str,
        right: &str,
        representation: Representation<'_>,
    ) -> String {
        let shapes = representation.shapes;
        if let Some(Shape::RecursiveList(other_leaf)) = shapes.get(other) {
            let compare = self.require(exact, leaf, *other_leaf, representation);
            return format!("equal_recursive_lists({left}, {right}, {compare})");
        }
        let Some(Some(element)) = shapes.list_element(other) else {
            return if shapes.list_element(other).is_some() {
                format!("({left}).len() == 0")
            } else {
                "false".into()
            };
        };
        let item = self.recursive_item(
            exact,
            leaf,
            element,
            "_tree_item",
            "_other_item",
            representation,
        );
        format!(
            "({left}).len() == ({right}).len() && ({left}).iter().zip(({right}).iter()).all(|(_tree_item, _other_item)| {item})"
        )
    }

    fn recursive_item(
        &mut self,
        exact: bool,
        leaf: Type,
        other: Type,
        left: &str,
        right: &str,
        representation: Representation<'_>,
    ) -> String {
        let shapes = representation.shapes;
        if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(other) {
            let mut result = format!("match {right} {{ ");
            for (index, &member) in members.iter().enumerate() {
                let compare =
                    self.recursive_item(exact, leaf, member, left, "_member", representation);
                write!(result, "Shape{id}::V{index}(_member) => {compare}, ").unwrap();
            }
            result.push('}');
            return result;
        }
        let (pattern, test) = if shapes.is_flattenable_list(other) {
            (
                "Branch",
                self.recursive_list(exact, leaf, other, "_value", right, representation),
            )
        } else {
            let compare = self.require(exact, leaf, other, representation);
            ("Leaf", format!("{compare}(_value, {right})"))
        };
        format!("match {left} {{ RecursiveItem::{pattern}(_value) => {test}, _ => false }}")
    }

    fn product(
        &mut self,
        exact: bool,
        fields: impl Iterator<Item = (Type, Type)>,
        representation: Representation<'_>,
    ) -> String {
        let tests: Vec<_> = fields
            .enumerate()
            .map(|(index, (left, right))| {
                let compare = self.require(exact, left, right, representation);
                format!("{compare}(&_left.{index}, &_right.{index})")
            })
            .collect();
        if tests.is_empty() {
            "true".into()
        } else {
            tests.join(" && ")
        }
    }

    fn struct_map(
        &mut self,
        exact: bool,
        module: &str,
        fields: &[(String, Type)],
        (key, value): (Type, Type),
        representation: Representation<'_>,
    ) -> String {
        if !representation.shapes.overlaps(Type::ATOM, key) {
            return "false".into();
        }
        let atom = self.require(exact, Type::ATOM, value, representation);
        let tag = map_lookup("_right", "&\"__struct__\"", Type::ATOM, key, representation);
        let size = fields.len() + 1;
        let mut test = format!(
            "_right.len() == {size} && ({tag}).is_some_and(|tag| {atom}(&{module:?}, tag))"
        );
        for (index, (field, ty)) in fields.iter().enumerate() {
            let compare = self.require(exact, *ty, value, representation);
            let lookup = map_lookup(
                "_right",
                &format!("&{field:?}"),
                Type::ATOM,
                key,
                representation,
            );
            write!(
                test,
                " && ({lookup}).is_some_and(|value| {compare}(&_left.{index}, value))"
            )
            .unwrap();
        }
        test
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

pub(super) fn function_name(exact: bool, left: Repr, right: Repr) -> String {
    let mode = if exact { "exact" } else { "loose" };
    format!("equal_{mode}_{}_{}", type_id(left), type_id(right))
}

pub(super) fn type_id(ty: Repr) -> String {
    match ty {
        Repr::Atom => "atom".into(),
        Repr::Binary => "binary".into(),
        Repr::Bitstring => "bitstring".into(),
        Repr::BinaryList => "binary_list".into(),
        Repr::Float => "float".into(),
        Repr::Integer => "int".into(),
        Repr::Shape(id) => format!("shape{id}"),
    }
}

pub(super) fn map_lookup(
    map: &str,
    key: &str,
    source: Type,
    domain: Type,
    representation: Representation<'_>,
) -> String {
    map_key_call(map, "get", key, source, domain, representation)
}

/// `map.method(key)` for a key of type `source` in a map whose keys are
/// `domain`, converting the key, or dispatching on a union of key types;
/// `None` when no key of `source` can be in the map.
pub(super) fn map_key_call(
    map: &str,
    method: &str,
    key: &str,
    source: Type,
    domain: Type,
    representation: Representation<'_>,
) -> String {
    let shapes = representation.shapes;
    if !shapes.map_key_layouts_overlap(source, domain) {
        return "None".into();
    }
    if shapes.uses_encoded_keys(domain) {
        let identity = map_keys::identity(key, source, representation);
        return format!("{map}.{method}(&({identity}))");
    }
    if shapes.same_repr(source, domain) {
        return format!("{map}.{method}({key})");
    }
    if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(source) {
        let mut lookup = format!("match {key} {{ ");
        for (index, member) in members.iter().enumerate() {
            let found = map_key_call(map, method, "_key_member", *member, domain, representation);
            write!(lookup, "Shape{id}::V{index}(_key_member) => {found}, ").unwrap();
        }
        lookup.push('}');
        return lookup;
    }
    // A literal outside the inferred atom set can still use the atom
    // variant of a union key. Only a different storage layout needs a scan.
    if !shapes.contains_repr(shapes.alternatives(&domain), source) {
        // A composite query can equal a key whose map uses a fixed Rust
        // layout, for example {a | b, 1} looking up {:a, 1}. Recover the
        // stored key in that layout before using the ordinary map operation.
        let needle = map_keys::identity(key, source, representation);
        let candidate = map_keys::identity("candidate", domain, representation);
        return format!(
            "{{ let needle = {needle}; let stored = ({map}).unordered().find_map(|(candidate, _)| ({candidate} == needle).then(|| (*candidate).clone())); stored.and_then(|stored| {map}.{method}(&stored)) }}"
        );
    }
    let key = if needs_clone(source, representation) {
        format!("({key}).clone()")
    } else {
        format!("*({key})")
    };
    let key = shapes.convert(&key, source, domain);
    format!("{map}.{method}(&({key}))")
}
