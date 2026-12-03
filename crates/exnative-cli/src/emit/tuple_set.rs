use super::{Representation, Shape, Type, coerce, references};
use crate::analysis::DynamicTupleSet;
use std::fmt::Write;

pub(super) fn dynamic(call: &DynamicTupleSet, result: Type, rep: Representation<'_>) -> String {
    let first = i64::from(!call.zero_based);
    let index = references::variants(
        "_index",
        call.index.ty,
        "_position_variant",
        rep.shapes,
        |value, ty| {
            if ty == Type::Float {
                "TupleWriteIndex::NotInteger".into()
            } else if ty != Type::Integer {
                if call.zero_based {
                    "return Err(RuntimeError::Arithmetic)".into()
                } else {
                    "TupleWriteIndex::NotInteger".into()
                }
            } else if rep.bigint {
                format!("match {value} {{
                Integer::Small(position) => tuple_write_index(position, {first}),
                Integer::Big(number) if number.as_ref() < &IBig::from(0) => TupleWriteIndex::OutOfRange,
                Integer::Big(_) => TupleWriteIndex::Positive(None),
            }}")
            } else {
                format!("tuple_write_index({value}, {first})")
            }
        },
    );
    let update = references::variants(
        "_tuple",
        call.tuple.ty,
        "_product",
        rep.shapes,
        |value, ty| {
            let Some(Shape::Tuple(input)) = rep.shapes.get(ty) else {
                return "return Err(tuple_write_error(_position, false))".into();
            };
            let Some(&(_, output_type)) = call.layouts.iter().find(|(input, _)| *input == ty)
            else {
                return "return Err(tuple_write_error(_position, true))".into();
            };
            let Some(Shape::Tuple(output)) = rep.shapes.get(output_type) else {
                unreachable!("tuple updates return tuples");
            };
            let mut tuple = String::from("crate::ExnShared::new((");
            for (position, (&previous, &field)) in input.iter().zip(output).enumerate() {
                if call.fixed_position == Some(position) {
                    tuple.push_str("_value, ");
                    continue;
                }
                let old = coerce(
                    &format!("{value}.{position}.clone()"),
                    previous,
                    field,
                    rep.shapes,
                );
                if call.fixed_position.is_some() {
                    write!(tuple, "{old}, ").unwrap();
                } else {
                    let updated = coerce("_value.clone()", call.value.ty, field, rep.shapes);
                    write!(
                        tuple,
                        "if _selected == {position} {{ {updated} }} else {{ {old} }}, "
                    )
                    .unwrap();
                }
            }
            tuple.push_str("))");
            let tuple = coerce(&tuple, output_type, result, rep.shapes);
            let arity = input.len();
            format!(
                "{{ let TupleWriteIndex::Positive(Some(_selected)) = _position else {{
                        return Err(tuple_write_error(_position, true));
                    }};
                    if _selected >= {arity} {{ return Err(tuple_write_error(_position, true)); }}
                    {tuple} }}"
            )
        },
    );
    format!("let _position: TupleWriteIndex = {index}; {update}")
}
