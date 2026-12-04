use super::{Mapping, Representation, case, coerce, expression, type_name, typed_operand};
use crate::analysis::struct_construction::{
    ConstructorField, ConstructorLayout, ConstructorResult,
};
use crate::analysis::{FunctionId, Type, TypedExpr};
use crate::shapes::Shape;
use std::collections::BTreeMap;
use std::fmt::Write as _;

pub(super) fn validate<'a>(
    expr: &'a TypedExpr,
    result: &'a ConstructorResult,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let [entry, _] = &result.operands;
    let shapes = representation.shapes;
    rust.push_str("{ ");
    for (name, operand) in ["_entry", "_expected"].into_iter().zip(&result.operands) {
        write!(
            rust,
            "let {name}: {} = ",
            type_name(operand.ty, representation)
        )
        .unwrap();
        expression(operand, indices, rust, line, mappings, representation);
        rust.push_str("; ");
    }
    let emit = |rust: &mut String, member: Type, layout: &ConstructorLayout| match layout {
        ConstructorLayout::Invalid => rust.push_str(&invalid(member, representation)),
        ConstructorLayout::Struct(actual) if *actual == result.expected => {
            rust.push_str(&coerce("_entry", member, expr.ty, shapes));
        }
        ConstructorLayout::Struct(actual) => {
            rust.push_str(&wrong_tag(&format!("{actual:?}")));
        }
        ConstructorLayout::Map {
            tag,
            output,
            fields,
        } => {
            let lookup = project(tag, representation);
            let atom = typed_operand("_tag", tag.ty, Type::Atom, representation);
            write!(
                rust,
                "let _tag = {lookup}; match _tag.as_ref().and_then(|_tag| {atom}) {{ "
            )
            .unwrap();
            let value = if let Some(fields) = fields {
                let payload = fields
                    .iter()
                    .map(|field| {
                        format!(
                            "{}.expect(\"known struct field\")",
                            project(field, representation)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                if fields.is_empty() {
                    "crate::ExnShared::new(())".to_owned()
                } else {
                    format!("crate::ExnShared::new(({payload}, ))")
                }
            } else {
                "_entry".to_owned()
            };
            let value = coerce(&value, *output, expr.ty, shapes);
            write!(rust, "Some(actual) if *actual == _expected => {value}, Some(actual) => {}, None => {}, }}",
                    wrong_tag("*actual"), invalid(member, representation)).unwrap();
        }
    };
    if let (Type::Shape(id), Some(Shape::Union(members))) = (entry.ty, shapes.get(entry.ty)) {
        rust.push_str("match _entry { ");
        for (index, (&member, layout)) in members.iter().zip(&result.layouts).enumerate() {
            write!(rust, "Shape{id}::V{index}(_entry) => {{ ").unwrap();
            emit(rust, member, layout);
            rust.push_str(" }, ");
        }
        rust.push('}');
    } else {
        emit(rust, entry.ty, &result.layouts[0]);
    }
    rust.push_str(" }");
}

fn project(field: &ConstructorField, representation: Representation<'_>) -> String {
    let field_value = case::field_lookup(
        &field.access,
        "(&_entry)",
        Type::Atom,
        field.ty,
        representation,
    );
    format!("{{ let _key = {:?}; {field_value} }}", field.name)
}

fn wrong_tag(actual: &str) -> String {
    format!(
        r#"return Err(RuntimeError::RaisedArgument(format!("expected struct name returned by {{}}.__struct__/1 to be {{}}, got: {{}}", inspect_atom(_expected), inspect_atom(_expected), inspect_atom({actual})).into_bytes()))"#
    )
}

fn invalid(member: Type, representation: Representation<'_>) -> String {
    let text = case::value_text("&_entry", member, representation);
    format!(
        r#"return Err(RuntimeError::RaisedArgument(format!("expected {{}}.__struct__/1 to return a map with a :__struct__ key that holds the name of the struct (atom), got: {{}}", inspect_atom(_expected), {text}).into_bytes()))"#
    )
}
