use super::{
    Mapping, Representation, actor_frames, emit_map_insertion, expression, list_element,
    located_bif_error_in, map_fields, map_keys, maps, match_term_error, missing_key_error, owned,
    reported_error,
};
use crate::analysis::map_replacement::{
    MapReplacement, Replacement, ReplacementOrigin, StructFields,
};
use crate::analysis::{FunctionId, MatchException, Type, TypedExpr};
use crate::shapes::Repr;
use crate::shapes::Shape;
use std::collections::BTreeMap;
use std::fmt::Write as _;

pub(super) fn replace<'a>(
    expr: &'a TypedExpr,
    replacement: &'a MapReplacement,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let [key, value, map] = &replacement.operands;
    let shapes = representation.shapes;
    rust.push_str("{ ");
    let syntax = replacement.origin == ReplacementOrigin::Syntax;
    let operands = if syntax && !super::moves::has_late_base(expr) {
        [("_map", map), ("_key", key), ("_value", value)]
    } else {
        [("_key", key), ("_value", value), ("_map", map)]
    };
    for (name, operand) in operands {
        write!(
            rust,
            "let {name}: {} = ",
            representation.rust_type(operand.ty)
        )
        .unwrap();
        expression(operand, indices, rust, line, mappings, representation);
        rust.push_str("; ");
    }
    let emit = |rust: &mut String, member: Type, layout: &Replacement| {
        let original = shapes.convert("_map.clone()", member, map.ty);
        let raise = |error| {
            located_bif_error_in(
                expr,
                ("maps", "update", "erl_stdlib_errors"),
                error,
                replacement.actor_arguments,
                |arguments| {
                    let element =
                        list_element(arguments, shapes).expect("BIF arguments have an element");
                    let key =
                        shapes.convert(&owned("_key", key.ty, representation), key.ty, element);
                    let value = shapes.convert(
                        &owned("_value", value.ty, representation),
                        value.ty,
                        element,
                    );
                    let map = shapes.convert(&original, map.ty, element);
                    format!("{key}, {value}, {map}")
                },
                representation,
            )
        };
        if matches!(layout, Replacement::BadMap) {
            let invalid = replacement.bad_map.expect("invalid map layout recorded");
            let error = match_term_error(
                MatchException::BadMap,
                "&_map",
                member,
                invalid,
                representation,
            );
            let error = if syntax {
                let origin = representation
                    .actor_frames
                    .get(&actor_frames::site(expr))
                    .copied();
                reported_error(error, origin, &expr.span, representation)
            } else {
                raise(error)
            };
            write!(rust, "return Err({error})").unwrap();
            return;
        }

        let missing = if syntax {
            missing_key_error(expr, key, representation)
        } else if replacement.origin == ReplacementOrigin::Present {
            "(|| -> RuntimeError { unreachable!(\"the replaced key was matched\") })()".to_owned()
        } else {
            let pair = replacement.missing.expect("missing key layout recorded");
            raise(maps::missing_key(
                key.ty,
                map.ty,
                ("&_map", member),
                &original,
                pair,
                false,
                representation,
            ))
        };
        let keep_tag =
            replacement.preserve_struct_tag && matches!(shapes.get(member), Some(Shape::Map(..)));
        if keep_tag {
            let atom = representation.project_operand("&_key", key.ty, Type::ATOM);
            let output = shapes.convert("_map", member, expr.ty);
            write!(
                rust,
                "if matches!({atom}, Some(&\"__struct__\")) {{ {output} }} else {{ "
            )
            .unwrap();
        }
        match layout {
            Replacement::BadMap => unreachable!(),
            Replacement::Missing => write!(rust, "return Err({missing})").unwrap(),
            Replacement::Map(output) => {
                rust.push_str("let _updated = { ");
                emit_map_insertion(
                    rust,
                    member,
                    key.ty,
                    value.ty,
                    *output,
                    Some(&missing),
                    representation,
                );
                rust.push_str(" }; ");
                rust.push_str(&shapes.convert("_updated", *output, expr.ty));
            }
            Replacement::Struct { fields, tag } => {
                let Some(Shape::Struct {
                    fields: original_fields,
                    ..
                }) = shapes.get(member)
                else {
                    unreachable!("struct layout for replacement")
                };
                let atom = representation.project_operand("&_key", key.ty, Type::ATOM);
                write!(rust, "match {atom} {{ ").unwrap();
                if let Some(tag) = tag {
                    let output = if shapes.same_repr(*tag, member) {
                        "_map".to_owned()
                    } else {
                        retag(original_fields, value.ty, *tag, representation)
                    };
                    let output = shapes.convert(&output, *tag, expr.ty);
                    write!(rust, "Some(&\"__struct__\") => {output}, ").unwrap();
                }
                if let Some(fields) = fields {
                    let names = original_fields
                        .iter()
                        .enumerate()
                        .filter(|(index, _)| {
                            fields.literal_index.is_none_or(|known| known == *index)
                        })
                        .map(|(_, (name, _))| format!("{name:?}"))
                        .collect::<Vec<_>>();
                    let names = match names.as_slice() {
                        [name] => name.clone(),
                        names => format!("({})", names.join(" | ")),
                    };
                    let output =
                        replace_struct_fields(original_fields, fields, value.ty, representation);
                    let output = shapes.convert(&output, fields.output, expr.ty);
                    write!(rust, "Some(_name @ &{names}) => {output}, ").unwrap();
                }
                write!(rust, "_ => return Err({missing}), }}").unwrap();
            }
        }
        if keep_tag {
            rust.push_str(" }");
        }
    };
    if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(map.ty) {
        rust.push_str("match _map { ");
        for (index, (&member, layout)) in members.iter().zip(&replacement.layouts).enumerate() {
            write!(rust, "Shape{id}::V{index}(_map) => {{ ").unwrap();
            emit(rust, member, layout);
            rust.push_str(" }, ");
        }
        rust.push('}');
    } else {
        emit(rust, map.ty, &replacement.layouts[0]);
    }
    rust.push_str(" }");
}

fn replace_struct_fields(
    original: &[(String, Type)],
    fields: &StructFields,
    value: Type,
    representation: Representation<'_>,
) -> String {
    let shapes = representation.shapes;
    let Some(Shape::Struct {
        fields: updated, ..
    }) = shapes.get(fields.output)
    else {
        unreachable!("struct replacement preserves its module")
    };
    let mut output = "crate::ExnShared::new((".to_owned();
    for (index, ((name, original_type), (_, output_type))) in
        original.iter().zip(updated).enumerate()
    {
        let old = || {
            shapes.convert(
                &owned(&format!("_map.{index}"), *original_type, representation),
                *original_type,
                *output_type,
            )
        };
        let value = || shapes.convert(&owned("_value", value, representation), value, *output_type);
        let field = match fields.literal_index {
            Some(selected) if selected == index => value(),
            Some(_) => old(),
            None => format!(
                "if *_name == {name:?} {{ {} }} else {{ {} }}",
                value(),
                old()
            ),
        };
        write!(output, "{field}, ").unwrap();
    }
    output.push_str("))");
    output
}

fn retag(
    original: &[(String, Type)],
    value: Type,
    output: Type,
    representation: Representation<'_>,
) -> String {
    let shapes = representation.shapes;
    let (key, item) = map_fields(output, shapes).expect("a retagged struct is stored as a map");
    let size = (original.len() + 1).to_string();
    let constructor = map_keys::constructor(Some(key), Some(&size), representation);
    let tag = shapes.convert("_value", value, item);
    let mut rust =
        format!("{{ let mut _entries = {constructor}; _entries.insert(\"__struct__\", {tag}); ");
    for (index, (name, ty)) in original.iter().enumerate() {
        let field = shapes.convert(
            &owned(&format!("_map.{index}"), *ty, representation),
            *ty,
            item,
        );
        write!(rust, "_entries.insert({name:?}, {field}); ").unwrap();
    }
    rust.push_str("crate::ExnShared::new(_entries) }");
    rust
}
