use super::{Mapping, Representation, case, expression, finish_bit_writer, little_endian};
use crate::analysis::{BitPartKind, BitWidth, ExprKind, FunctionId, TypedExpr};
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
    let ExprKind::BitBuild(parts) = &expr.kind else {
        unreachable!("bit builder requires bit construction");
    };
    rust.push_str("{ let mut _writer = BitWriter::default(); ");
    for (index, part) in parts.iter().enumerate() {
        let segment = index + 1;
        let name = match part.kind {
            BitPartKind::Integer(_) => "integer",
            BitPartKind::Slice => "binary",
        };
        rust.push_str("let _bit_value = ");
        expression(&part.value, indices, rust, line, mappings, representation);
        rust.push_str("; ");
        match &part.width {
            BitWidth::Constant(width) => write!(rust, "let _width = {width}usize; ").unwrap(),
            BitWidth::Sized { value, unit, .. } => {
                rust.push_str("let _size = ");
                expression(value, indices, rust, line, mappings, representation);
                let invalid = if representation.bigint {
                    "match &_size { Integer::Small(value) => *value < 0, Integer::Big(value) => value.as_ref() < &IBig::from(0) }"
                } else {
                    "_size < 0"
                };
                let convert = case::integer_size(value.ty, representation);
                write!(rust, "; if {invalid} {{ return Err(RuntimeError::BitConstruction({segment}, {name:?}, format!(\"expected a non-negative integer as size but got: {{_size}}\"))); }} let _width = Some(_size).and_then({convert}).and_then(|length| length.checked_mul({unit})).ok_or(RuntimeError::SystemLimit)?; ").unwrap();
            }
            BitWidth::Remaining(_) => {}
        }
        match part.kind {
            BitPartKind::Integer(order) => {
                let method = if representation.bigint {
                    "integer"
                } else {
                    "small_integer"
                };
                let little = little_endian(order);
                write!(rust, "_writer.{method}(_bit_value, _width, {little})?; ").unwrap();
            }
            BitPartKind::Slice => {
                rust.push_str("let _view = _bit_value.bit_view(); ");
                let value = case::value_text("&_bit_value", part.value.ty, representation);
                match part.width {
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
}
