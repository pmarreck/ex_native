//! Render caught source frames independently of process supervision.
use super::{ActorFailures, Representation, Type, owned};
use std::fmt::Write as _;
pub(super) fn emit(
    rust: &mut String,
    failures: &ActorFailures,
    representation: Representation<'_>,
) {
    let shapes = representation.shapes;
    let integer = |text: &str| {
        if representation.bigint {
            format!("Integer::Small({text})")
        } else {
            text.to_owned()
        }
    };
    let point = integer("i64::from(point as u32)");
    let line = shapes.convert(
        &integer("origin.line"),
        Type::Integer,
        failures.location_value,
    );
    let arity = shapes.convert(
        &integer("origin.arity"),
        Type::Integer,
        failures.frame_argument,
    );
    let file = shapes.convert("file", failures.file, failures.location_value);
    let error_info = shapes.convert("error_info", failures.error_info, failures.location_value);
    let builtin_frame = failures
        .arithmetic
        .as_ref()
        .map_or_else(String::new, |layout| {
            let operands = shapes.convert(
                "List::from_array(operands.0.clone())",
                layout.operands,
                failures.frame_argument,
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
        for ty in failures.builtin_arguments.values() {
            let member = representation
                .exception_member(ty)
                .expect("actor BIF arguments retained");
            let arguments = shapes.convert(
                &owned("*arguments", *ty, representation),
                *ty,
                failures.frame_argument,
            );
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
        let error_info = crate::ExnShared::new(builtin.error_info_cause.map(|cause| ("cause", cause)).into_iter().chain([("module", builtin.error_info_module)]).collect::<NativeMap<_, _>>());
        let location = List::from_array([crate::ExnShared::new(("error_info", {error_info}))]);
        frames.push(crate::ExnShared::new((builtin.module, builtin.function, arguments, location)));
    }}
"#
        )
    };
    let argument = failures.function_clause.as_ref().map_or_else(
        || arity.clone(),
        |layout| {
            let mut cases = String::new();
            for ty in layout.arguments.values() {
                let member = representation.exception_member(ty)
                    .expect("actor function arguments retained");
                let argument = shapes.convert(&owned("*arguments", *ty, representation), *ty, failures.frame_argument);
                write!(cases, "MatchExceptionTerm::V{member}(arguments) => {argument}, ").unwrap();
            }
            // The exception enum and the argument map both have one entry
            // per representation. Only non-argument variants need a fallback.
            if layout.arguments.len() < representation.match_exception_terms.len() {
                write!(cases, "_ => {arity}, ").unwrap();
            }
            format!(
                "if depth == 0 {{ match &failure.cause {{ RuntimeError::TypedFunctionClause {{ arguments, .. }} => match arguments.as_ref() {{ {cases}}}, _ => {arity}, }} }} else {{ {arity} }}"
            )
        },
    );
    // An unmatched call leaves its arguments in the frame when its error is
    // raised again with another reason.
    let mut origin_arguments = failures.source_arguments.clone();
    if representation.handlers.raises_again()
        && let Some(layout) = &failures.function_clause
    {
        origin_arguments.extend(layout.arguments.iter().map(|(&repr, &ty)| (repr, ty)));
    }
    let argument = if origin_arguments.is_empty() {
        argument
    } else {
        let mut cases = String::new();
        for ty in origin_arguments.values() {
            let member = representation
                .exception_member(ty)
                .expect("source error arguments retained");
            let arguments = shapes.convert(
                &owned("*arguments", *ty, representation),
                *ty,
                failures.frame_argument,
            );
            write!(
                cases,
                "Some(MatchExceptionTerm::V{member}(arguments)) => {arguments}, "
            )
            .unwrap();
        }
        format!(
            "if depth == 0 {{ match failure.origin_arguments.as_deref() {{ {cases} _ => {argument}, }} }} else {{ {arity} }}"
        )
    };
    // Task-local scopes follow a suspended callback across worker threads.
    // The escaping error is rendered after its callback scope has ended.
    let callers = if representation.server_stack {
        rust.push_str("tokio::task_local! { static SERVER_CALLERS: &'static [SourceFrame; 3]; }\n");
        ".chain(SERVER_CALLERS.try_with(|frames| *frames).ok().into_iter().flatten())"
    } else {
        ""
    };
    let frames = |name: &str,
                  ty: Type,
                  builtin_frame: &str,
                  builtin_arguments: &str,
                  source_argument: &str| {
        let stack = representation.rust_type(ty);
        let signature = "failure: &SourceFailure, exception_info: bool, stop_before: Option<&str>";
        let (header, live) = if name == "source_stack" && representation.paths.is_some() {
            let header = format!(
                "fn source_stack({signature}) -> {stack} {{ handler_stack(&CallerPath::ROOT, failure, exception_info, stop_before) }}\nfn handler_stack(path: &CallerPath<'_>, {signature}) -> {stack}"
            );
            (header, ".chain(path.frames())")
        } else {
            (format!("fn {name}({signature}) -> {stack}"), "")
        };
        // The last unwound call and the first live caller can be the same
        // recursive site. Collapse neighbors before consuming the depth budget.
        let distinct = if live.is_empty() {
            ""
        } else {
            ".filter({ let mut last = None; move |&site| last.replace(site) != Some(site) })"
        };
        let bound = if !live.is_empty() || !callers.is_empty() {
            ".take(DEFAULT_BACKTRACE_DEPTH.saturating_sub(frames.len()))"
        } else {
            ""
        };
        // A rescued call often has several live frames in the same file.
        // Share their immutable character list only within this one trace.
        let filename = format!(
            "List::from_values(origin.file.chars().map(|point| {point}).collect::<Vec<_>>().into_iter())"
        );
        let (cache, filename) = if live.is_empty() {
            (String::new(), filename)
        } else {
            let ty = representation.rust_type(failures.file);
            (
                format!("\n    let mut previous_file: Option<(&str, {ty})> = None;"),
                format!(
                    r#"match &previous_file {{
            Some((path, value)) if *path == origin.file => value.clone(),
            _ => {{
                let value = {filename};
                previous_file = Some((origin.file, value.clone()));
                value
            }}
        }}"#
                ),
            )
        };
        format!(
            "{header} {{\n    let mut frames = Vec::with_capacity(1 + failure.callers.len());{builtin_frame}{builtin_arguments}{cache}\n    for (depth, origin) in failure.frames(){live}{callers}{distinct}{bound}.enumerate() {{\n        if stop_before == Some(origin.module) {{ break; }}\n        let file = {filename};\n        let mut properties = vec![crate::ExnShared::new((\"file\", {file})), crate::ExnShared::new((\"line\", {line}))];\n        if depth == 0 && (exception_info || failure.error_info) {{ let error_info = crate::ExnShared::new(NativeMap::from([(\"module\", \"Elixir.Exception\")])); properties.push(crate::ExnShared::new((\"error_info\", {error_info}))); }}\n        frames.push(crate::ExnShared::new((origin.module, origin.function, {source_argument}, List::from_values(properties.into_iter()))));\n    }}\n    List::from_values(frames.into_iter())\n}}\n"
        )
    };
    rust.push_str(&frames(
        "source_stack",
        failures.stack,
        &builtin_frame,
        &builtin_arguments,
        &argument,
    ));
    if !failures.raised.is_empty()
        || !failures.library.is_empty()
        || !failures.exceptions.is_empty()
    {
        rust.push_str(&frames(
            "raised_stack",
            failures.raised_stack,
            "",
            "",
            &integer("origin.arity"),
        ));
    }
}

/// An undef or function_clause reason takes its identity from the first
/// frame. A frame with an argument list gives its arity without inspecting
/// any of the arguments.
pub(super) fn trace_identity(rust: &mut String, representation: Representation<'_>) {
    let failures = representation.actor_failures.expect("raised stack");
    let ty = failures.frame_argument;
    let shapes = representation.shapes;
    let mut arities = String::new();
    for &member in shapes.alternatives(&ty) {
        let pattern = shapes.pattern_for("n", ty, member).expect("frame argument");
        let arity = if shapes.list_element(member).is_some() {
            "n.len() as i64"
        } else if representation.bigint {
            "match n { Integer::Small(value) => *value, Integer::Big(_) => return Err(RuntimeError::UnsupportedStacktrace) }"
        } else {
            "*n"
        };
        write!(arities, "{pattern} => {arity}, ").unwrap();
    }
    write!(rust, r#"
        if matches!(_reason, "undef" | "function_clause") {{
            let RuntimeError::Source(failure) = &mut raised else {{ unreachable!("reraised error with stack") }};
            let frames = source_stack(failure, false, None);
            if let Some(frame) = frames.iter().next() {{
                let arity = match &frame.2 {{ {arities} }};
                let RuntimeError::TracedAtom {{ identity, .. }} = &mut failure.cause else {{ unreachable!("trace dependent reason") }};
                *identity = Some(Box::new((frame.0, frame.1, arity)));
            }}
        }}
    "#).unwrap();
}

/// Replace the cause only after the reason has evaluated successfully.
/// Keep the original frame, arguments and callers, including BIF metadata.
pub(super) fn raised(
    error: String,
    origin: Option<&crate::analysis::RaiseOrigin>,
    span: &crate::diagnostic::Span,
    representation: super::Representation<'_>,
) -> String {
    use crate::analysis::RaiseOrigin;
    match origin {
        Some(RaiseOrigin::Forwarded) => "_try_error".to_owned(),
        Some(RaiseOrigin::Caught) => format!(
            "{{ let RuntimeError::Source(failure) = _try_error else {{ return Err(RuntimeError::UnsupportedStacktrace); }}; RuntimeError::Source(Box::new(failure.raised_again({error}))) }}"
        ),
        Some(RaiseOrigin::Call(source)) => {
            super::sourced_error(error, Some(source), span, representation)
        }
        None => error,
    }
}

// An argument vector is a list of individual values, even when the
// list itself would inspect as a charlist or keyword list.
pub(super) fn emit_frame_arguments(rust: &mut String, representation: Representation<'_>) {
    if super::arithmetic_operands(representation) {
        rust.push_str(
            r#"
impl RuntimeError {
    fn server_arithmetic_frame(&self, text: &mut String) {
        if let Self::ArithmeticCall(name, operands) = self.source_error() {
            let [left, right] = &operands.0;
            text.push_str(&format!("\n    :erlang.{name}({left}, {right})"));
        }
    }
}
"#,
        );
    } else {
        rust.push_str(
            "\nimpl RuntimeError { fn server_arithmetic_frame(&self, _: &mut String) {} }\n",
        );
    }
    rust.push_str("\nimpl MatchExceptionTerm {\n    fn frame_arguments(&self) -> Option<String> {\n        match *self {\n");
    for (member, &ty) in representation.match_exception_terms.iter().enumerate() {
        match representation.shapes.list_element(ty) {
            Some(Some(element)) => {
                let item = super::case::value_text("_arg", element, representation);
                writeln!(rust, "            Self::V{member}(ref args) => Some(inspect_sequence(\"(\", \")\", args.iter().map(|_arg| {item}))),").unwrap();
            }
            Some(None) => writeln!(
                rust,
                "            Self::V{member}(_) => Some(\"()\".to_owned()),"
            )
            .unwrap(),
            None => writeln!(rust, "            Self::V{member}(_) => None,").unwrap(),
        }
    }
    rust.push_str("        }\n    }\n}\n");
}

pub(super) fn emit_frame_labels(rust: &mut String, program: &super::Program) {
    rust.push_str("fn server_frame_label(frame: &SourceFrame) -> &'static str {\n    match (frame.module, frame.file) {\n");
    // The same pinned OTP release as the callback dispatch frames.
    rust.push_str("        (\"gen_server\", \"gen_server.erl\") | (\"proc_lib\", \"proc_lib.erl\") => \"(stdlib 7.3.0.3) \",\n");
    for (module, label) in &program.frame_applications {
        writeln!(rust, "        ({module:?}, _) => {label:?},").unwrap();
    }
    rust.push_str("        _ => \"\",\n    }\n}\n");
}
