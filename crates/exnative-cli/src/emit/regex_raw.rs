use super::{Mapping, Representation, coerce, expression, regex_capture_result};
use crate::analysis::{ExprKind, FunctionId, RegexCapture, Type, TypedExpr};
use std::collections::BTreeMap;
use std::fmt::Write;

pub(super) fn run<'a>(
    expr: &'a TypedExpr,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let ExprKind::RegexRawRun { operands, settings } = &expr.kind else {
        unreachable!()
    };
    rust.push_str("{ let _subject = ");
    expression(&operands[0], indices, rust, line, mappings, representation);
    rust.push_str("; let _pattern = ");
    expression(&operands[1], indices, rust, line, mappings, representation);
    rust.push_str("; ");
    for (index, offset) in settings.run.offsets.iter().enumerate() {
        write!(rust, "let _raw_offset_{index} = ").unwrap();
        expression(offset, indices, rust, line, mappings, representation);
        rust.push_str("; ");
    }
    rust.push_str("if !_pattern.is_loaded() { ");
    expression(
        &settings.bad_pattern,
        indices,
        rust,
        line,
        mappings,
        representation,
    );
    rust.push_str("; } ");
    if let Some(errors) = &settings.bad_offsets {
        for index in 0..settings.run.offsets.len() {
            let parsed = if representation.bigint {
                format!(
                    "match _raw_offset_{index} {{ Integer::Small(value) => i32::try_from(value).ok(), Integer::Big(value) => i32::try_from(value.as_ref()).ok() }}"
                )
            } else {
                format!("i32::try_from(_raw_offset_{index}).ok()")
            };
            write!(rust, "let Some(_offset) = ({parsed}).and_then(|value| usize::try_from(value).ok()) else {{ ").unwrap();
            expression(&errors[0], indices, rust, line, mappings, representation);
            rust.push_str("; }; ");
        }
        rust.push_str("if _offset > _subject.as_bytes().len() { ");
        expression(&errors[1], indices, rust, line, mappings, representation);
        rust.push_str("; } ");
    } else {
        rust.push_str("let _offset = 0; ");
    }

    let atom = |value: &str| coerce(value, Type::ATOM, expr.ty, representation.shapes);
    let nomatch = atom("\"nomatch\"");
    let matched = atom("\"match\"");
    let once = "_pattern.match_subject(_subject.as_bytes(), _offset)?";
    let Some(found) = settings.found else {
        write!(
            rust,
            "if {once}.is_some() {{ {matched} }} else {{ {nomatch} }} }}"
        )
        .unwrap();
        return;
    };
    if matches!(settings.run.capture, RegexCapture::AllNames) {
        write!(rust, "if _pattern.names()?.len() == 0 {{ if {once}.is_some() {{ {matched} }} else {{ {nomatch} }} }} else {{ ").unwrap();
    }
    let item = regex_capture_result(&settings.run, "_pattern", "_subject", representation.bigint);
    let result = coerce(
        "crate::ExnShared::new((\"match\", _captures))",
        found,
        expr.ty,
        representation.shapes,
    );
    if settings.global {
        write!(rust, "let mut _rows = Vec::new(); _pattern.scan_subject(_subject.as_bytes(), _offset, |_found| {{ _rows.push({item}); Ok(()) }})?; if _rows.is_empty() {{ {nomatch} }} else {{ let _captures = List::from_values(_rows.into_iter()); {result} }}").unwrap();
    } else {
        write!(rust, "match {once} {{ Some(_match) => {{ let _found = _match.captures(); let _captures = {item}; {result} }}, None => {nomatch} }}").unwrap();
    }
    if matches!(settings.run.capture, RegexCapture::AllNames) {
        rust.push_str(" }");
    }
    rust.push_str(" }");
}
