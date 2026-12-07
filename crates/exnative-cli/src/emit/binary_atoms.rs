use super::{Representation, Type, binary_bytes_operand, builtin_function_clause, typed_operand};
use crate::analysis::BinaryAtomCall;

pub(super) fn parse(call: &BinaryAtomCall, rep: Representation<'_>) -> String {
    let binary = binary_bytes_operand("&_atom_input", call.value.ty, rep);
    let binary = if call.operation.string_wrapper() {
        let failure = builtin_function_clause(call.operation.name());
        format!("Some(({binary}).ok_or_else(|| {failure})?)")
    } else {
        binary
    };
    let encoding = match &call.encoding {
        Some(encoding)
            if rep
                .shapes
                .alternatives(&encoding.ty)
                .iter()
                .any(|member| member.is_atom()) =>
        {
            let borrowed = typed_operand("&_atom_encoding", encoding.ty, Type::ATOM, rep);
            format!("({borrowed}).copied()")
        }
        Some(_) => "None".to_owned(),
        None => "Some(\"utf8\")".to_owned(),
    };
    format!(
        "parse_binary_atom({binary}, {encoding}, {})?",
        call.operation.existing()
    )
}
