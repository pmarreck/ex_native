//! Render caught source frames independently of process supervision.
use super::{ActorFailures, Representation, Type, coerce, type_name};
use std::fmt::Write as _;
pub(super) fn emit(
    rust: &mut String,
    failures: &ActorFailures,
    representation: Representation<'_>,
) {
    let shapes = representation.shapes;
    let stack = type_name(failures.stack, representation);
    let integer = |text: &str| {
        if representation.bigint {
            format!("Integer::Small({text})")
        } else {
            text.to_owned()
        }
    };
    let point = integer("i64::from(point as u32)");
    let line = coerce(
        &integer("origin.line"),
        Type::Integer,
        failures.location_value,
        shapes,
    );
    let arity = coerce(
        &integer("origin.arity"),
        Type::Integer,
        failures.frame_argument,
        shapes,
    );
    let file = coerce("file", failures.file, failures.location_value, shapes);
    let error_info = coerce(
        "error_info",
        failures.error_info,
        failures.location_value,
        shapes,
    );
    let builtin_frame = failures
        .arithmetic
        .as_ref()
        .map_or_else(String::new, |layout| {
            let operands = coerce(
                "List::from_array(operands.0.clone())",
                layout.operands,
                failures.frame_argument,
                shapes,
            );
            format!(
                r#"
    if let RuntimeError::ArithmeticCall(name, operands) = &failure.cause {{
        let error_info = crate::ExnShared::new(NativeMap::from([("module", "erl_erts_errors")]));
        let location = List::from_array([crate::ExnShared::new(("error_info", {error_info}))]);
        frames.push(crate::ExnShared::new(("erlang", *name, {operands}, location)));
    }}
"#
            )
        });
    let builtin_arguments = if failures.builtin_arguments.is_empty() {
        String::new()
    } else {
        let mut cases = String::new();
        for ty in &failures.builtin_arguments {
            let member = representation
                .match_exception_terms
                .binary_search(ty)
                .expect("actor BIF arguments retained");
            let arguments = coerce("(*arguments).clone()", *ty, failures.frame_argument, shapes);
            write!(
                cases,
                "MatchExceptionTerm::V{member}(arguments) => {arguments}, "
            )
            .unwrap();
        }
        format!(
            r#"
    if let Some(builtin) = &failure.builtin {{
        let arguments = match builtin.arguments.as_ref() {{ {cases} _ => unreachable!("retained BIF arguments") }};
        let error_info = crate::ExnShared::new(NativeMap::from([("module", builtin.error_info_module)]));
        let location = List::from_array([crate::ExnShared::new(("error_info", {error_info}))]);
        frames.push(crate::ExnShared::new((builtin.module, builtin.function, arguments, location)));
    }}
"#
        )
    };
    let source_argument = failures.function_clause.as_ref().map_or_else(
        || arity.clone(),
        |layout| {
            let mut cases = String::new();
            for ty in &layout.arguments {
                let member = representation.match_exception_terms.binary_search(ty)
                    .expect("actor function arguments retained");
                let argument = coerce("(*arguments).clone()", *ty, failures.frame_argument, shapes);
                write!(cases, "MatchExceptionTerm::V{member}(arguments) => {argument}, ").unwrap();
            }
            format!(
                "if depth == 0 {{ match &failure.cause {{ RuntimeError::TypedFunctionClause {{ arguments, .. }} => match arguments.as_ref() {{ {cases} _ => {arity}, }}, _ => {arity}, }} }} else {{ {arity} }}"
            )
        },
    );
    let source_argument = if failures.source_arguments.is_empty() {
        source_argument
    } else {
        let mut cases = String::new();
        for ty in &failures.source_arguments {
            let member = representation
                .match_exception_terms
                .binary_search(ty)
                .expect("source error arguments retained");
            let arguments = coerce("(*arguments).clone()", *ty, failures.frame_argument, shapes);
            write!(
                cases,
                "Some(MatchExceptionTerm::V{member}(arguments)) => {arguments}, "
            )
            .unwrap();
        }
        format!(
            "if depth == 0 {{ match failure.origin_arguments.as_deref() {{ {cases} _ => {source_argument}, }} }} else {{ {arity} }}"
        )
    };
    writeln!(rust, "fn source_stack(failure: &SourceFailure, exception_info: bool, stop_before: Option<&str>) -> {stack} {{\n    let mut frames = Vec::with_capacity(1 + failure.callers.len());{builtin_frame}{builtin_arguments}\n    for (depth, origin) in std::iter::once(&failure.origin).chain(&failure.callers).enumerate() {{\n        if stop_before == Some(origin.module) {{ break; }}\n        let file = List::from_values(origin.file.chars().map(|point| {point}).collect::<Vec<_>>().into_iter());\n        let mut properties = vec![crate::ExnShared::new((\"file\", {file})), crate::ExnShared::new((\"line\", {line}))];\n        if depth == 0 && exception_info {{ let error_info = crate::ExnShared::new(NativeMap::from([(\"module\", \"Elixir.Exception\")])); properties.push(crate::ExnShared::new((\"error_info\", {error_info}))); }}\n        frames.push(crate::ExnShared::new((origin.module, origin.function, {source_argument}, List::from_values(properties.into_iter()))));\n    }}\n    List::from_values(frames.into_iter())\n}}").unwrap();
}
