use super::{Representation, Shape, Type, case, list_element, references};
use crate::type_predicate::TypePredicate;

fn retained(ty: Type, rep: Representation<'_>) -> String {
    rep.match_exception_terms
        .binary_search(&ty)
        .ok()
        .map_or_else(
            || "None".into(),
            |index| format!("Some(Box::new(MatchExceptionTerm::V{index}(_term)))"),
        )
}

pub(super) fn bad_key(ty: Type, rep: Representation<'_>) -> String {
    let Some(Shape::Tuple(fields)) = rep.shapes.get(ty) else {
        unreachable!("explicit key error stores the key and original term")
    };
    let key = case::value_text("&_term.0", fields[0], rep);
    let map = case::value_text("&_term.1", fields[1], rep);
    let is_map = references::variants("&_term.1", fields[1], "_field", rep.shapes, |_, layout| {
        TypePredicate::Map
            .result_for(layout, rep.shapes)
            .unwrap_or(false)
            .to_string()
    });
    let payload = retained(ty, rep);
    format!(
        "RuntimeError::MapLookup {{ key: {key}, map: {map}, map_is_valid: {is_map}, explicit: true, payload: {payload}, hint: None }}"
    )
}

pub(super) fn bad_arity(ty: Type, rep: Representation<'_>) -> String {
    let Some(Shape::Tuple(fields)) = rep.shapes.get(ty) else {
        unreachable!("explicit badarity stores a function and argument list")
    };
    let function = references::variants(
        "&_term.0",
        fields[0],
        "_function",
        rep.shapes,
        |_, layout| {
            let inspect = rep
                .shapes
                .function_inspection(layout)
                .unwrap_or("anonymous function");
            let arity = rep
                .shapes
                .function_arity(layout)
                .expect("function has an arity");
            format!("({inspect:?}, {arity})")
        },
    );
    let arguments = references::variants(
        "&_term.1",
        fields[1],
        "_list",
        rep.shapes,
        |list, layout| {
            if let Some(element) = list_element(layout, rep.shapes) {
                let text = case::value_text("item", element, rep);
                format!(
                    "(({list}).len(), ({list}).iter().map(|item| {text}).collect::<Vec<_>>().join(\", \"))"
                )
            } else {
                "(0, String::new())".into()
            }
        },
    );
    let term = retained(ty, rep);
    format!("{{ let (function, arity) = {function}; let (count, arguments) = {arguments};
        RuntimeError::BadArity(Box::new(BadArityFailure {{ function, arity, count, arguments, term: {term} }})) }}")
}
