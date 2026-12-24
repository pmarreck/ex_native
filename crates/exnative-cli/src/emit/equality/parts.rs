//! Comparisons of values that contain other values. Each says what it
//! means for the whole when a pair of parts is never equal.

use super::{Equality, Representation, Test, map_lookup};
use crate::analysis::Type;
use crate::shapes::{Repr, Shape};
use std::fmt::Write as _;

/// A match on the variants of a union. Variants without a test are never
/// equal to the other side.
pub(super) fn union(value: &str, id: usize, binding: &str, arms: Vec<Test>) -> Test {
    let count = arms.len();
    let tests: Vec<_> = arms
        .into_iter()
        .enumerate()
        .filter_map(|(index, test)| Some((index, test?)))
        .collect();
    if tests.is_empty() {
        return None;
    }
    let mut result = format!("match {value} {{ ");
    for (index, test) in &tests {
        write!(result, "Shape{id}::V{index}({binding}) => {test}, ").unwrap();
    }
    if tests.len() < count {
        result.push_str("_ => false, ");
    }
    result.push('}');
    Some(result)
}

/// Two lists, given the test of their elements `left` and `right`. Lists
/// whose elements are never equal are equal when both are empty.
pub(super) fn items(left: &str, right: &str, item: Test) -> String {
    match item {
        Some(item) => format!(
            "{left}.len() == {right}.len() && {left}.iter().zip({right}.iter()).all(|(left, right)| {item})"
        ),
        None => format!("{left}.len() == 0 && {right}.len() == 0"),
    }
}

impl Equality {
    /// Fields at the same positions: one unequal pair decides the whole.
    pub(super) fn product(
        &mut self,
        exact: bool,
        fields: impl Iterator<Item = (Type, Type)>,
        representation: Representation<'_>,
    ) -> Test {
        let tests = fields
            .enumerate()
            .map(|(index, (left, right))| {
                self.call(
                    exact,
                    (left, &format!("&_left.{index}")),
                    (right, &format!("&_right.{index}")),
                    representation,
                )
            })
            .collect::<Option<Vec<_>>>()?;
        Some(if tests.is_empty() {
            "true".into()
        } else {
            tests.join(" && ")
        })
    }

    pub(super) fn recursive_list(
        &mut self,
        exact: bool,
        leaf: Type,
        other: Type,
        left: &str,
        right: &str,
        representation: Representation<'_>,
    ) -> Test {
        let shapes = representation.shapes;
        if let Some(Shape::RecursiveList(other_leaf)) = shapes.get(other) {
            // Lists of empty lists have no leaves to compare.
            let compare = self.function(exact, leaf, *other_leaf, representation);
            return Some(format!("equal_recursive_lists({left}, {right}, {compare})"));
        }
        let Some(element) = shapes.list_element(other)? else {
            return Some(format!("({left}).len() == 0"));
        };
        let item = self.recursive_item(
            exact,
            leaf,
            element,
            "_tree_item",
            "_other_item",
            representation,
        );
        Some(match item {
            Some(item) => format!(
                "({left}).len() == ({right}).len() && ({left}).iter().zip(({right}).iter()).all(|(_tree_item, _other_item)| {item})"
            ),
            None => format!("({left}).len() == 0 && ({right}).len() == 0"),
        })
    }

    fn recursive_item(
        &mut self,
        exact: bool,
        leaf: Type,
        other: Type,
        left: &str,
        right: &str,
        representation: Representation<'_>,
    ) -> Test {
        let shapes = representation.shapes;
        if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(other) {
            let arms = members.iter().map(|&member| {
                self.recursive_item(exact, leaf, member, left, "_member", representation)
            });
            return union(right, id, "_member", arms.collect());
        }
        let (pattern, test) = if shapes.is_flattenable_list(other) {
            (
                "Branch",
                self.recursive_list(exact, leaf, other, "_value", right, representation)?,
            )
        } else {
            (
                "Leaf",
                self.call(exact, (leaf, "_value"), (other, right), representation)?,
            )
        };
        Some(format!(
            "match {left} {{ RecursiveItem::{pattern}(_value) => {test}, _ => false }}"
        ))
    }

    pub(super) fn struct_map(
        &mut self,
        exact: bool,
        module: &str,
        fields: &[(String, Type)],
        (key, value): (Type, Type),
        representation: Representation<'_>,
    ) -> Test {
        if !representation.shapes.overlaps(Type::ATOM, key) {
            return None;
        }
        let atom = self.call(
            exact,
            (Type::ATOM, &format!("&{module:?}")),
            (value, "tag"),
            representation,
        )?;
        let tag = map_lookup("_right", "&\"__struct__\"", Type::ATOM, key, representation);
        let size = fields.len() + 1;
        let mut test = format!("_right.len() == {size} && ({tag}).is_some_and(|tag| {atom})");
        for (index, (field, ty)) in fields.iter().enumerate() {
            let compare = self.call(
                exact,
                (*ty, &format!("&_left.{index}")),
                (value, "value"),
                representation,
            )?;
            let lookup = map_lookup(
                "_right",
                &format!("&{field:?}"),
                Type::ATOM,
                key,
                representation,
            );
            write!(test, " && ({lookup}).is_some_and(|value| {compare})").unwrap();
        }
        Some(test)
    }
}
