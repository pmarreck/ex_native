//! The emitter names, constructs and projects Rust values using layout
//! identity. Semantic types enter through Shapes::repr, including the
//! members of a union. Only named layouts index the shape table.
use super::{Representation, Shape, Shapes, Type};
use std::borrow::Cow;
use std::fmt::Write;

use crate::shapes::Repr;

impl Repr {
    fn union(self, shapes: &Shapes) -> Option<(usize, &[Type])> {
        match (self, self.shape(shapes)) {
            (Repr::Shape(id), Some(Shape::Union(members))) => Some((id, members)),
            _ => None,
        }
    }

    fn variant(self, member: Repr, shapes: &Shapes) -> Option<(usize, usize)> {
        let (id, members) = self.union(shapes)?;
        let index = members.iter().position(|&ty| shapes.repr(ty) == member)?;
        Some((id, index))
    }
}

fn type_name(ty: Repr, representation: Representation<'_>) -> Cow<'static, str> {
    match ty {
        Repr::Binary if representation.owned_binary => "Binary",
        Repr::Binary => "&'static [u8]",
        Repr::Bitstring => "Bitstring",
        Repr::BinaryList => "BinaryList",
        Repr::Atom => "&'static str",
        Repr::Integer if representation.integer_runtime => "Integer",
        Repr::Integer => "i64",
        Repr::Float => "Float",
        Repr::Shape(id) => return format!("Shape{id}").into(),
    }
    .into()
}

fn coerce(value: &str, source: Repr, destination: Repr, shapes: &Shapes) -> String {
    if source == destination {
        return value.into();
    }
    // Specializing an apply argument list can attach a different type to
    // each position. Both aliases still store List<Element>, including
    // when Element is a union. The list itself is not a union member.
    if let (
        Some(Shape::List(Some(from)) | Shape::ListPrefix { element: from, .. }),
        Some(Shape::List(Some(to)) | Shape::ListPrefix { element: to, .. }),
    ) = (source.shape(shapes), destination.shape(shapes))
        && shapes.same_repr(*from, *to)
    {
        return value.into();
    }
    if let Some((id, members)) = source.union(shapes) {
        let mut arms = String::new();
        for (index, &ty) in members.iter().enumerate() {
            let selected = coerce("member", shapes.repr(ty), destination, shapes);
            arms.push_str(&variant_arm(id, index, &selected));
        }
        return format!("match {value} {{ {arms} }}");
    }
    let (id, index) = destination
        .variant(source, shapes)
        .expect("union contains the source layout");
    format!("Shape{id}::V{index}({value})")
}

/// The value of a `let ... else`, which Rust wants in parentheses if it ends
/// with a brace.
pub(super) fn before_else(value: String) -> String {
    if value.ends_with('}') {
        format!("({value})")
    } else {
        value
    }
}

/// The arm of a match on a union whose body calls the value `member`, or
/// ignores it.
pub(super) fn variant_arm(id: usize, index: usize, body: &str) -> String {
    let used = super::rust_identifiers(body).any(|name| name == "member");
    let member = if used { "member" } else { "_" };
    format!("Shape{id}::V{index}({member}) => {body}, ")
}

fn member_pattern(name: &str, ty: Repr, member: Repr, shapes: &Shapes) -> Option<String> {
    if ty == member {
        return Some(name.into());
    }
    let (id, index) = ty.variant(member, shapes)?;
    Some(format!("Shape{id}::V{index}({name})"))
}

fn typed_operand(
    value: &str,
    source: Repr,
    expected: Repr,
    representation: Representation<'_>,
) -> String {
    if source == expected {
        return format!("Some({value})");
    }
    if let Some((id, index)) = source.variant(expected, representation.shapes) {
        return format!("match {value} {{ Shape{id}::V{index}(value) => Some(value), _ => None }}");
    }
    format!("None::<{}>", type_name(expected, representation))
}

fn widened_argument(value: &str, source: Repr, target: Repr, shapes: &Shapes) -> String {
    if source == target {
        return value.into();
    }
    if let Some((id, members)) = source.union(shapes) {
        let mut arms = String::new();
        for (index, member) in members.iter().enumerate() {
            let converted = widened_argument("_member", shapes.repr(*member), target, shapes);
            write!(arms, "Shape{id}::V{index}(_member) => {converted}, ").unwrap();
        }
        return format!("match {value} {{ {arms} }}");
    }
    if let (
        Some(Shape::ImproperList {
            item: old,
            terminal: before,
        }),
        Some(Shape::ImproperList { item, terminal }),
    ) = (source.shape(shapes), target.shape(shapes))
    {
        assert!(shapes.same_repr(*before, *terminal));
        let element = coerce(
            "_item.clone()",
            shapes.repr(*old),
            shapes.repr(*item),
            shapes,
        );
        return format!(
            "{{ let (_items, _end) = crate::ExnShared::unwrap_or_clone({value}); crate::ExnShared::new((List::from_values(_items.iter().map(|_item| {element}).collect::<Vec<_>>().into_iter()), _end)) }}"
        );
    }
    if let (Some(Shape::ImproperCons { .. }), Some(Shape::ImproperList { item, terminal })) =
        (source.shape(shapes), target.shape(shapes))
    {
        let Repr::Shape(id) = source else {
            unreachable!()
        };
        let (heads, tail) = shapes.cons_prefix(shapes.witness(id));
        assert_eq!(
            shapes.repr(tail),
            shapes.repr(*terminal),
            "a widened improper list keeps its terminal"
        );
        let mut code = format!(
            "{{ let _cons0 = {value}; let mut _items = Vec::with_capacity({}); ",
            heads.len()
        );
        // Rust copies an atom.
        let clone = |ty: Type| if ty.is_atom() { "" } else { ".clone()" };
        let last = heads.len() - 1;
        for (index, head) in heads.iter().enumerate() {
            let pushed = coerce(
                &format!("_cons{index}.0{}", clone(*head)),
                shapes.repr(*head),
                shapes.repr(*item),
                shapes,
            );
            write!(
                code,
                "_items.push({pushed}); let _cons{} = _cons{index}.1{}; ",
                index + 1,
                if index == last {
                    clone(tail)
                } else {
                    ".clone()"
                }
            )
            .unwrap();
        }
        write!(
            code,
            "crate::ExnShared::new((List::from_values(_items.into_iter()), _cons{})) }}",
            heads.len()
        )
        .unwrap();
        return code;
    }
    if let Some((id, members)) = target.union(shapes)
        && target.variant(source, shapes).is_none()
        && let Some(terminal) = match source.shape(shapes) {
            Some(Shape::ImproperList { terminal, .. }) => Some(*terminal),
            Some(Shape::ImproperCons { .. }) => {
                let Repr::Shape(id) = source else { unreachable!() };
                Some(shapes.cons_prefix(shapes.witness(id)).1)
            }
            _ => None,
        }
        && let Some(index) = members.iter().position(|member| {
            matches!(shapes.get(*member), Some(Shape::ImproperList { terminal: end, .. }) if shapes.same_repr(terminal, *end))
        })
    {
        let converted = widened_argument(value, source, shapes.repr(members[index]), shapes);
        return format!("Shape{id}::V{index}({converted})");
    }
    coerce(value, source, target, shapes)
}

// These are the only entry points from the typed IR. Map both operands
// with the same interner before comparing or projecting layouts.
impl Shapes {
    pub(super) fn convert(&self, value: &str, source: Type, destination: Type) -> String {
        coerce(value, self.repr(source), self.repr(destination), self)
    }

    pub(super) fn widen_argument(&self, value: &str, source: Type, destination: Type) -> String {
        widened_argument(value, self.repr(source), self.repr(destination), self)
    }

    pub(super) fn pattern_for(&self, name: &str, ty: Type, member: Type) -> Option<String> {
        member_pattern(name, self.repr(ty), self.repr(member), self)
    }
}

impl Representation<'_> {
    pub(super) fn exception_member(self, ty: &Type) -> Result<usize, usize> {
        self.match_exception_terms
            .binary_search_by_key(&self.shapes.repr(*ty), |&term| self.shapes.repr(term))
    }

    pub(super) fn rust_type(self, ty: Type) -> Cow<'static, str> {
        type_name(self.shapes.repr(ty), self)
    }

    pub(super) fn project_operand(self, value: &str, source: Type, expected: Type) -> String {
        typed_operand(
            value,
            self.shapes.repr(source),
            self.shapes.repr(expected),
            self,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_only_a_block_before_else() {
        assert_eq!(before_else("a.get(b)".into()), "a.get(b)");
        assert_eq!(
            before_else("match a { _ => b }".into()),
            "(match a { _ => b })"
        );
    }

    #[test]
    fn an_arm_names_a_member_that_its_body_uses() {
        assert_eq!(
            variant_arm(3, 0, "(*member).1"),
            "Shape3::V0(member) => (*member).1, "
        );
        assert_eq!(variant_arm(3, 1, "members"), "Shape3::V1(_) => members, ");
    }

    #[test]
    fn injection_and_pattern_choose_the_same_layout() {
        let mut shapes = Shapes::default();
        let pair = shapes.union([Type::Integer, Type::ATOM]);
        let larger = shapes.union([pair, Type::Binary]);
        assert_eq!(shapes.convert("x", pair, pair), "x");
        assert_eq!(shapes.pattern_for("x", pair, Type::Float), None);
        let converted = shapes.convert("x", pair, larger);
        for member in [Type::Integer, Type::ATOM] {
            let input = shapes.pattern_for("member", pair, member).unwrap();
            let output = shapes.pattern_for("member", larger, member).unwrap();
            assert_ne!(input, output);
            assert_eq!(shapes.convert("member", member, larger), output);
            assert!(converted.contains(&format!("{input} => {output},")));
        }
    }

    #[test]
    #[should_panic(expected = "union contains the source layout")]
    fn missing_union_member_cannot_be_injected() {
        let mut shapes = Shapes::default();
        let pair = shapes.union([Type::Integer, Type::ATOM]);
        shapes.convert("x", Type::Float, pair);
    }
}
