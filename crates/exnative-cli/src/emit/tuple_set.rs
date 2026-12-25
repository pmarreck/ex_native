use super::{Representation, Shape, Type, references};
use crate::analysis::DynamicTupleSet;
use crate::emit::owned;
use std::fmt::Write;

pub(super) fn dynamic(call: &DynamicTupleSet, result: Type, rep: Representation<'_>) -> String {
    let first = i64::from(!call.zero_based);
    let index = references::variants(
        "_index",
        call.index.ty,
        "_position_variant",
        rep.shapes,
        |value, ty| {
            if ty.is_float() {
                "TupleWriteIndex::NotInteger".into()
            } else if !ty.is_integer() {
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
            let Some(&(_, output_type)) = call
                .layouts
                .iter()
                .find(|(input, _)| rep.shapes.same_repr(*input, ty))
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
                let old = rep.shapes.convert(
                    &owned(&format!("{value}.{position}"), previous, rep),
                    previous,
                    field,
                );
                if call.fixed_position.is_some() {
                    write!(tuple, "{old}, ").unwrap();
                } else {
                    let updated = rep.shapes.convert(
                        &owned("_value", call.value.ty, rep),
                        call.value.ty,
                        field,
                    );
                    write!(
                        tuple,
                        "if _selected == {position} {{ {updated} }} else {{ {old} }}, "
                    )
                    .unwrap();
                }
            }
            tuple.push_str("))");
            let tuple = rep.shapes.convert(&tuple, output_type, result);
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
