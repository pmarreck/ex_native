use super::{
    Representation, Shape, Type, binary_bytes_operand, builtin_function_clause, charlist_values,
    references,
};
use crate::analysis::StrictFloatOperation;

const NOT_FLOAT: &str =
    r#"RuntimeError::BifArgument("  * 1st argument: not a textual representation of a float\n")"#;

pub(super) fn parse(operation: StrictFloatOperation, ty: Type, rep: Representation<'_>) -> String {
    match operation {
        StrictFloatOperation::Binary | StrictFloatOperation::String => {
            let bytes = binary_bytes_operand("&_float_input", ty, rep);
            let invalid = if operation == StrictFloatOperation::String {
                builtin_function_clause(operation.name())
            } else {
                r#"RuntimeError::BifArgument("  * 1st argument: not a binary\n")"#.into()
            };
            format!("parse_strict_float(({bytes}).ok_or_else(|| {invalid})?).ok_or({NOT_FLOAT})?")
        }
        StrictFloatOperation::Charlist | StrictFloatOperation::List => {
            references::variants("&_float_input", ty, "items", rep.shapes, |list, ty| {
                if rep.shapes.list_element(ty).is_some()
                    || matches!(rep.shapes.get(ty), Some(Shape::RecursiveList(_)))
                {
                    let bytes = charlist_values(list, ty, false, rep);
                    format!(
                        "{{ let bytes: Option<Vec<u8>> = {bytes}; bytes.as_deref().and_then(parse_strict_float).ok_or({NOT_FLOAT})? }}"
                    )
                } else {
                    r#"return Err(RuntimeError::BifArgument("  * 1st argument: not a list\n"))"#
                        .into()
                }
            })
        }
    }
}
