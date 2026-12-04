use super::{Representation, Type, builtin_function_clause, typed_operand};
use crate::analysis::BinaryAtomCall;

pub(super) fn parse(call: &BinaryAtomCall, rep: Representation<'_>) -> String {
    let binary = if rep
        .shapes
        .alternatives(&call.value.ty)
        .contains(&Type::Binary)
    {
        let borrowed = typed_operand("&_atom_input", call.value.ty, Type::Binary, rep);
        if rep.owned_binary {
            format!("({borrowed}).map(|binary| binary.as_bytes())")
        } else {
            format!("({borrowed}).copied()")
        }
    } else {
        "None".to_owned()
    };
    let binary = if call.operation.string_wrapper() {
        let failure = builtin_function_clause(call.operation.name());
        format!("Some(({binary}).ok_or_else(|| {failure})?)")
    } else {
        binary
    };
    let encoding = match &call.encoding {
        Some(encoding) if rep.shapes.alternatives(&encoding.ty).contains(&Type::Atom) => {
            let borrowed = typed_operand("&_atom_encoding", encoding.ty, Type::Atom, rep);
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
