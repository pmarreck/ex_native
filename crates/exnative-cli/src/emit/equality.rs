use super::{Representation, map_keys, needs_clone, scalar_order};
use crate::analysis::{ExprKind, Program, Type};
use crate::compare::Comparison;
use crate::shapes::Repr;
use crate::shapes::Shape;
use std::collections::BTreeMap;
use std::fmt::Write as _;

mod parts;

/// Rust source of a comparison, or `None` when values of the two types
/// are never equal. Two empty lists or maps are equal whatever their
/// types say about elements, so only the caller knows what `None` means
/// for the value around it.
type Test = Option<String>;

type Key = (bool, Repr, Repr);

#[derive(Clone, Copy, PartialEq)]
enum State {
    /// The body is being written. A recursive type calls the function by
    /// name before anything is known about it.
    Open {
        called: bool,
    },
    Function,
    Never,
}

struct Function {
    source: String,
    uses: Vec<Key>,
}

/// The comparison functions of a program. Pairs of types that are never
/// equal get no function: a union compared with a union asks for every
/// pair of members, and nearly all of those pairs are unequal by type.
#[derive(Default)]
pub(super) struct Equality {
    pub source: String,
    pub mixed_numeric: bool,
    states: BTreeMap<Key, State>,
    functions: BTreeMap<Key, Function>,
    /// The functions that the body being written calls, or outside of any
    /// body the ones that the program calls.
    uses: Vec<Key>,
}

impl Equality {
    pub fn collect(program: &Program, representation: Representation<'_>) -> Self {
        let mut equality = Self::default();
        for function in program.functions.values() {
            function.body.walk(&mut |expr| {
                if let ExprKind::Compare(operation, left, right) = &expr.kind
                    && needs_structural(left.ty, right.ty, representation)
                {
                    equality.function(operation.exact(), left.ty, right.ty, representation);
                }
                if let ExprKind::ListMember(needle, list) = &expr.kind {
                    for &member in representation.shapes.alternatives(&list.ty) {
                        if let Some(Some(item)) = representation.shapes.list_element(member) {
                            equality.function(true, needle.ty, item, representation);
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
                    equality.function(true, *item, *item, representation);
                }
                if let ExprKind::ListSubtract {
                    left_element: Some(item),
                    right_element: Some(removed),
                    ..
                } = &expr.kind
                {
                    equality.function(true, *item, *removed, representation);
                }
            });
        }
        equality.write_used();
        equality
    }

    /// A field that is never equal decides its tuple after the functions
    /// of earlier fields exist. Write only what the program can call.
    fn write_used(&mut self) {
        let mut pending = std::mem::take(&mut self.uses);
        while let Some(key) = pending.pop() {
            if let Some(function) = self.functions.remove(&key) {
                self.source.push_str(&function.source);
                pending.extend(function.uses);
            }
        }
    }

    /// The name of a function that exists even if it only returns false,
    /// for code that refers to it by name.
    fn function(
        &mut self,
        exact: bool,
        left: Type,
        right: Type,
        representation: Representation<'_>,
    ) -> String {
        let shapes = representation.shapes;
        let key = (exact, shapes.repr(left), shapes.repr(right));
        if !self.may_equal(exact, left, right, representation) {
            self.define(key, "false", Vec::new(), left, right, representation);
        }
        self.uses.push(key);
        function_name(exact, key.1, key.2)
    }

    /// A call that compares two values, unless they are never equal.
    fn call(
        &mut self,
        exact: bool,
        (left, left_value): (Type, &str),
        (right, right_value): (Type, &str),
        representation: Representation<'_>,
    ) -> Test {
        let shapes = representation.shapes;
        self.may_equal(exact, left, right, representation).then(|| {
            let name = function_name(exact, shapes.repr(left), shapes.repr(right));
            format!("{name}({left_value}, {right_value})")
        })
    }

    /// Whether the pair has a function, writing it at the first request.
    fn may_equal(
        &mut self,
        exact: bool,
        left: Type,
        right: Type,
        representation: Representation<'_>,
    ) -> bool {
        let shapes = representation.shapes;
        let key = (exact, shapes.repr(left), shapes.repr(right));
        match self.states.get_mut(&key) {
            Some(State::Open { called }) => {
                *called = true;
                self.uses.push(key);
                return true;
            }
            Some(State::Function) => {
                self.uses.push(key);
                return true;
            }
            Some(State::Never) => return false,
            None => self.states.insert(key, State::Open { called: false }),
        };
        let outer = std::mem::take(&mut self.uses);
        let test = self.test(exact, left, right, representation);
        let uses = std::mem::replace(&mut self.uses, outer);
        let called = self.states[&key] == State::Open { called: true };
        match test.as_deref().or(called.then_some("false")) {
            Some(test) => {
                self.define(key, test, uses, left, right, representation);
                self.uses.push(key);
                true
            }
            None => {
                self.states.insert(key, State::Never);
                false
            }
        }
    }

    fn define(
        &mut self,
        key: Key,
        test: &str,
        uses: Vec<Key>,
        left: Type,
        right: Type,
        representation: Representation<'_>,
    ) {
        let source = format!(
            "fn {}(_left: &{}, _right: &{}) -> bool {{ {test} }}\n\n",
            function_name(key.0, key.1, key.2),
            representation.rust_type(left),
            representation.rust_type(right)
        );
        self.states.insert(key, State::Function);
        self.functions.insert(key, Function { source, uses });
    }

    fn test(
        &mut self,
        exact: bool,
        left: Type,
        right: Type,
        representation: Representation<'_>,
    ) -> Test {
        let shapes = representation.shapes;
        if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(left) {
            let arms = members.iter().map(|&member| {
                self.call(exact, (member, "member"), (right, "_right"), representation)
            });
            return parts::union("_left", id, "member", arms.collect());
        }
        if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(right) {
            let arms = members.iter().map(|&member| {
                self.call(exact, (left, "_left"), (member, "member"), representation)
            });
            return parts::union("_right", id, "member", arms.collect());
        }
        if let (Some(left), Some(right)) = (shapes.list_element(left), shapes.list_element(right)) {
            let (Some(left), Some(right)) = (left, right) else {
                return Some("_left.len() == _right.len()".into());
            };
            let item = self.call(exact, (left, "left"), (right, "right"), representation);
            return Some(parts::items("_left", "_right", item));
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
                let item = self.call(
                    exact,
                    (*left_item, "left"),
                    (*right_item, "right"),
                    representation,
                );
                let terminal = self.call(
                    exact,
                    (*left_terminal, "&_left.1"),
                    (*right_terminal, "&_right.1"),
                    representation,
                )?;
                let items = parts::items("_left.0", "_right.0", item);
                Some(format!("{items} && {terminal}"))
            }
            (Some(Shape::ImproperList { item, terminal }), Some(Shape::ImproperCons { .. })) => {
                let (heads, tail) = shapes.cons_prefix(right);
                let mut test = format!("_left.0.len() == {} ", heads.len());
                let mut depth = String::new();
                for head in heads {
                    let compare = self.call(
                        exact,
                        (*item, "_items.next().expect(\"cons cell index\")"),
                        (head, &format!("&_right{depth}.0")),
                        representation,
                    )?;
                    write!(test, "&& {compare} ").unwrap();
                    depth.push_str(".1");
                }
                let compare = self.call(
                    exact,
                    (*terminal, "&_left.1"),
                    (tail, &format!("&_right{depth}")),
                    representation,
                )?;
                Some(format!(
                    "{{ let mut _items = _left.0.iter(); {test}&& {compare} }}"
                ))
            }
            (Some(Shape::ImproperCons { .. }), Some(Shape::ImproperList { .. })) => {
                self.call(exact, (right, "_right"), (left, "_left"), representation)
            }
            (Some(Shape::RecursiveList(leaf)), _) => {
                self.recursive_list(exact, *leaf, right, "_left", "_right", representation)
            }
            (_, Some(Shape::RecursiveList(_))) => {
                self.call(exact, (right, "_right"), (left, "_left"), representation)
            }
            _ if left.is_bitstring_type() && right.is_bitstring_type() => {
                Some("_left == _right".into())
            }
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
                self.call(exact, (right, "_right"), (left, "_left"), representation)
            }
            (Some(Shape::Tuple(left)), Some(Shape::Tuple(right))) => {
                if left.len() != right.len() {
                    return None;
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
            ) => (left == right && a == b && left_atom == right_atom).then(|| "true".into()),
            (Some(Shape::RegexProgram), Some(Shape::RegexProgram)) => {
                Some("_left.same_pattern(_right)".into())
            }
            (Some(Shape::ForeignHandle(left)), Some(Shape::ForeignHandle(right)))
                if left == right =>
            {
                Some("_left == _right".into())
            }
            (Some(Shape::ActorPid), Some(Shape::ActorPid))
            | (Some(Shape::TcpSocket), Some(Shape::TcpSocket))
            | (Some(Shape::RawFile { .. }), Some(Shape::RawFile { .. }))
            | (Some(Shape::UdpSocket), Some(Shape::UdpSocket))
            | (Some(Shape::BinaryPatternReference), Some(Shape::BinaryPatternReference))
            | (Some(Shape::ActorReference), Some(Shape::ActorReference)) => {
                Some("_left == _right".into())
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
                    return Some("_left.len() == _right.len()".into());
                };
                let value = shapes
                    .map_key_layouts_overlap(*left_key, *right_key)
                    .then(|| {
                        self.call(
                            exact,
                            (*left_value, "left"),
                            (*right_value, "right"),
                            representation,
                        )
                    })
                    .flatten();
                let Some(value) = value else {
                    return Some("_left.is_empty() && _right.is_empty()".into());
                };
                let lookup = map_lookup("_right", "key", *left_key, *right_key, representation);
                Some(format!(
                    "_left.len() == _right.len() && _left.unordered().all(|(key, left)| ({lookup}).is_some_and(|right| {value}))"
                ))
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
                // Values of different kinds have a constant order.
                (!order.starts_with("std::cmp::Ordering::")).then(|| format!("({order}).is_eq()"))
            }
            _ => None,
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
