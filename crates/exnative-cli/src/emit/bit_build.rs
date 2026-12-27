use super::{Mapping, Representation, case, expression, finish_bit_writer, little_endian};
use crate::analysis::{BitPartKind, BitWidth, ExprKind, FunctionId, Type, TypedExpr};
use crate::shapes::Repr;
use crate::wire::BitEncoding;
use std::collections::BTreeMap;
use std::fmt::Write as _;

pub(super) fn build<'a>(
    expr: &'a TypedExpr,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    build_prefix(expr, indices, rust, line, mappings, representation, None);
}

pub(super) fn build_prefix<'a>(
    expr: &'a TypedExpr,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
    owned_prefix: Option<u32>,
) {
    let ExprKind::BitBuild(parts) = &expr.kind else {
        unreachable!("bit builder requires bit construction");
    };
    if let [part] = parts.as_slice()
        && part.value.ty.is_integer()
        && matches!(part.kind, BitPartKind::Integer(BitWidth::Constant(8), _))
    {
        rust.push_str("one_byte_binary(");
        rust.push_str(if representation.bigint {
            "integer_low_byte("
        } else {
            "("
        });
        expression(&part.value, indices, rust, line, mappings, representation);
        rust.push_str(if representation.bigint {
            "))"
        } else {
            ") as u8)"
        });
        return;
    }
    rust.push_str("{ ");
    // BEAM evaluates the segment operands before it validates or writes the
    // bitstring. Keep errors from a later operand ahead of construction errors.
    for (index, part) in parts.iter().enumerate() {
        write!(rust, "let _segment_value{index} = ").unwrap();
        if index == 0
            && let Some(parameter) = owned_prefix
        {
            write!(
                rust,
                "std::mem::replace(&mut v{parameter}, Binary::Literal(&[]))"
            )
            .unwrap();
        } else {
            expression(&part.value, indices, rust, line, mappings, representation);
        }
        rust.push_str("; ");
        if let Some(BitWidth::Sized { value, .. }) = part.kind.width() {
            write!(rust, "let _segment_size{index} = ").unwrap();
            expression(value, indices, rust, line, mappings, representation);
            rust.push_str("; ");
        }
    }
    let start = rust.len();
    if owned_prefix.is_some()
        && expr.ty.is_binary()
        && let [prefix, part] = parts.as_slice()
        && prefix.value.ty.is_binary()
        && matches!(
            prefix.kind,
            BitPartKind::Slice(BitWidth::Remaining(1 | 2 | 4 | 8))
        )
        && part.value.ty.is_integer()
        && let BitPartKind::Integer(BitWidth::Constant(width), order) = part.kind
        && (8..=64).contains(&width)
        && width.is_multiple_of(8)
    {
        let function = if representation.bigint {
            "append_aligned_integer"
        } else {
            "append_aligned_small_integer"
        };
        let little = little_endian(order);
        write!(
            rust,
            "{function}(_segment_value0, _segment_value1, {width}, {little})? }}"
        )
        .unwrap();
        return;
    }
    rust.push_str("let mut _writer = ");
    let remaining = if let [prefix, remaining @ ..] = parts.as_slice()
        && prefix.value.ty.is_binary()
        && matches!(
            prefix.kind,
            BitPartKind::Slice(BitWidth::Remaining(1 | 2 | 4 | 8))
        ) {
        rust.push_str("BitWriter::from_binary(_segment_value0)?; ");
        remaining
    } else {
        rust.push_str("BitWriter::default(); ");
        parts.as_slice()
    };
    let prefix_parts = parts.len() - remaining.len();
    for (index, part) in remaining.iter().enumerate() {
        let index = prefix_parts + index;
        let segment = index + 1;
        let name = part.kind.name();
        write!(rust, "let _bit_value = _segment_value{index}; ").unwrap();
        match part.kind.width() {
            Some(BitWidth::Constant(width)) => write!(rust, "let _width = {width}usize; ").unwrap(),
            Some(BitWidth::Sized { value, unit, .. }) => {
                write!(rust, "let _size = _segment_size{index}").unwrap();
                let invalid = if representation.bigint {
                    "match &_size { Integer::Small(value) => *value < 0, Integer::Big(value) => value.as_ref() < &IBig::from(0) }"
                } else {
                    "_size < 0"
                };
                let convert = case::integer_size(value.ty, representation);
                write!(rust, "; if {invalid} {{ return Err(RuntimeError::BitConstruction({segment}, {name:?}, format!(\"expected a non-negative integer as size but got: {{_size}}\"))); }} let _width = Some(_size).and_then({convert}).and_then(|length| length.checked_mul({unit})).ok_or(RuntimeError::SystemLimit)?; ").unwrap();
            }
            Some(BitWidth::Remaining(_)) | None => {}
        }
        match &part.kind {
            BitPartKind::Integer(_, order) => {
                if let Repr::Shape(id) = representation.shapes.repr(part.value.ty) {
                    rust.push_str("let _bit_value = match _bit_value { ");
                    for (index, &ty) in representation
                        .shapes
                        .alternatives(&part.value.ty)
                        .iter()
                        .enumerate()
                    {
                        write!(rust, "Shape{id}::V{index}(value) => ").unwrap();
                        if ty.is_integer() {
                            rust.push_str("value, ");
                        } else {
                            let text = case::value_text("&value", ty, representation);
                            write!(rust, "return Err(RuntimeError::BitConstruction({segment}, {name:?}, format!(\"expected an integer but got: {{}}\", {text}))), ").unwrap();
                        }
                    }
                    rust.push_str("}; ");
                }
                let method = if representation.bigint {
                    "any_integer"
                } else {
                    "small_integer"
                };
                let little = little_endian(*order);
                write!(rust, "_writer.{method}(_bit_value, _width, {little})?; ").unwrap();
            }
            BitPartKind::Float(_, order) => {
                let little = little_endian(*order);
                let value = float_input("&_bit_value", part.value.ty, segment, representation);
                write!(rust, "if !matches!(_width, 16 | 32 | 64) {{ return Err(RuntimeError::BitConstruction({segment}, {name:?}, format!(\"expected one of the supported sizes 16, 32, or 64 but got: {{_width}}\"))); }} _writer.float({value}, _width, {little})?; ").unwrap();
            }
            BitPartKind::Unicode(encoding, order) => {
                let convert = case::integer_size(part.value.ty, representation);
                write!(rust, "let _character = Some(_bit_value.clone()).and_then({convert}).and_then(|point| u32::try_from(point).ok()).and_then(char::from_u32).ok_or_else(|| RuntimeError::BitConstruction({segment}, {name:?}, format!(\"expected a non-negative integer encodable as {name} but got: {{_bit_value}}\")))?; ").unwrap();
                let args = match encoding {
                    BitEncoding::Utf8 => "_character".into(),
                    BitEncoding::Utf16 | BitEncoding::Utf32 => {
                        format!("_character, {}", little_endian(*order))
                    }
                };
                write!(rust, "_writer.{name}({args})?; ").unwrap();
            }
            BitPartKind::Slice(width) => {
                emit_slice_view(rust, part.value.ty, segment, name, representation);
                let value = case::value_text("&_bit_value", part.value.ty, representation);
                match width {
                    BitWidth::Remaining(1) => rust.push_str("let _width = _view.bits; "),
                    BitWidth::Remaining(unit) => {
                        write!(rust, "let _width = _view.remainder_end(0, {unit}).ok_or_else(|| RuntimeError::BitConstruction({segment}, {name:?}, format!(\"the size of the value {{}} is not a multiple of the unit for the segment\", {value})))?; ").unwrap();
                    }
                    _ => {
                        write!(rust, "if _width > _view.bits {{ return Err(RuntimeError::BitConstruction({segment}, {name:?}, format!(\"the value {{}} is shorter than the size of the segment\", {value}))); }} ").unwrap();
                    }
                }
                rust.push_str("_writer.append(_view.frame(0, _width))?; ");
            }
        }
    }
    write!(
        rust,
        "{} }}",
        finish_bit_writer("_writer", expr.ty, representation)
    )
    .unwrap();
    super::place_rest(rust, start, expr, representation);
}

fn emit_slice_view(
    rust: &mut String,
    ty: Type,
    segment: usize,
    name: &str,
    representation: Representation<'_>,
) {
    let members = representation.shapes.alternatives(&ty);
    if members.iter().all(|member| member.is_bit_sequence()) {
        rust.push_str("let _view = _bit_value.bit_view(); ");
        return;
    }
    let Repr::Shape(id) = representation.shapes.repr(ty) else {
        unreachable!("a mixed slice value uses a union layout");
    };
    rust.push_str("let _view = match &_bit_value { ");
    for (index, member) in members.iter().copied().enumerate() {
        write!(rust, "Shape{id}::V{index}(value) => ").unwrap();
        if member.is_bit_sequence() {
            rust.push_str("value.bit_view(), ");
        } else {
            let text = case::value_text("value", member, representation);
            write!(rust, "return Err(RuntimeError::BitConstruction({segment}, {name:?}, format!(\"expected a binary but got: {{}}\", {text}))), ").unwrap();
        }
    }
    rust.push_str("}; ");
}

fn float_input(
    value: &str,
    ty: Type,
    segment: usize,
    representation: Representation<'_>,
) -> String {
    match representation.shapes.repr(ty) {
        Repr::Float => format!("f64::from_bits(({value}).0)"),
        Repr::Integer if representation.bigint => format!(
            "integer_float({value}).map_err(|_| RuntimeError::BitConstruction({segment}, \"float\", format!(\"the value {{}} is outside the range expressible as a float\", {value})))?"
        ),
        Repr::Integer => format!("*({value}) as f64"),
        Repr::Shape(id) => {
            let mut branches = format!("match {value} {{ ");
            for (index, member) in representation
                .shapes
                .alternatives(&ty)
                .iter()
                .copied()
                .enumerate()
            {
                let part = float_input("member", member, segment, representation);
                branches.push_str(&super::layout::variant_arm(id, index, &part));
            }
            branches.push('}');
            branches
        }
        _ => unreachable!("float construction requires a number"),
    }
}
