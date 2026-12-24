use super::{Representation, Type, map_keys};
use crate::analysis::TypedExpr;

pub(super) fn result(
    term: &TypedExpr,
    range: Option<&TypedExpr>,
    rep: Representation<'_>,
) -> String {
    let range = match range {
        Some(range) => selection(range.ty, rep),
        None => "1u64 << 27".to_owned(),
    };
    let term = map_keys::identity("&_hash_term", term.ty, rep);
    let value = "(u64::from(portable_term_hash(&_encoded)) % _range) as i64";
    let result = if rep.bigint {
        format!("Integer::Small({value})")
    } else {
        value.to_owned()
    };
    format!("let _range = {range}; let _encoded = {term}; {result}")
}

fn selection(ty: Type, rep: Representation<'_>) -> String {
    let integer = rep.project_operand("_hash_range", ty, Type::Integer);
    let small = if rep.bigint {
        "match _integer {
            Integer::Small(value) => value,
            Integer::Big(value) => {
                let detail = if value.as_ref() < &IBig::from(0) { \"  * 2nd argument: out of range\\n\" } else { \"\" };
                return Err(RuntimeError::BifArgument(detail));
            }
        }"
    } else {
        "_integer"
    };
    let integer = super::layout::before_else(integer);
    format!(
        "{{ let Some(_integer) = {integer} else {{
            return Err(RuntimeError::BifArgument(\"  * 2nd argument: not an integer\\n\"));
        }};
        let _value = {small};
        if _value <= 0 {{
            return Err(RuntimeError::BifArgument(\"  * 2nd argument: out of range\\n\"));
        }}
        if _value > 1i64 << 32 {{
            return Err(RuntimeError::BifArgument(\"\"));
        }}
        _value as u64 }}"
    )
}
