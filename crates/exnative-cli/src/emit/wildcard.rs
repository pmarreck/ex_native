use super::{Representation, Type, coerce, references};
use crate::analysis::WildcardCall;

pub(super) fn result(call: &WildcardCall, result: Type, rep: Representation<'_>) -> String {
    let pattern = text("&_pattern", call.arguments[0].ty, rep);
    let selector = references::variants(
        "&_selector",
        call.arguments[1].ty,
        "_directory",
        rep.shapes,
        |value, ty| {
            if ty == Type::Atom {
                format!("(wildcard_atom_directory({value}), true)")
            } else {
                let name = text(value, ty, rep);
                format!("(({name}).map(WildcardDirectory::Explicit), false)")
            }
        },
    );
    let int = if rep.bigint {
        "Integer::Small(i64::from(point))"
    } else {
        "i64::from(point)"
    };
    let name = format!(
        "List::from_values(name.chars().map(|value| {{ let point = u32::from(value); {int} }}).collect::<Vec<_>>().into_iter())"
    );
    let names = coerce(
        &format!(
            r#"crate::ExnShared::new(("ok", List::from_values(names.into_iter().map(|name| {name}))))"#
        ),
        call.names,
        result,
        rep.shapes,
    );
    let codepoint = coerce(int, Type::Integer, call.token, rep.shapes);
    let atom_token = coerce("name", Type::Atom, call.token, rep.shapes);
    let tokens = format!(
        "List::from_values(tokens.into_iter().map(|token| match token {{
            WildcardDiagnosticToken::Point(point) => {codepoint},
            WildcardDiagnosticToken::Atom(name) => {atom_token},
        }}))"
    );
    let nested = coerce(
        r#"crate::ExnShared::new(("nested", _tokens(prefix), List::from_values(arms.into_iter().map(_tokens))))"#,
        call.pattern_error,
        result,
        rep.shapes,
    );
    let status = |atom| coerce(atom, Type::Atom, result, rep.shapes);
    let empty = status(r#""empty_pattern""#);
    let delimiter = status(r#""missing_delimiter""#);
    let bad_pattern = status(r#""invalid_pattern""#);
    let bad_selector = status(r#""invalid_selector""#);
    let undef = status(r#""undefined_module""#);
    format!(
        "match ({pattern}, {selector}) {{
            (Some(pattern), (Some(directory), _)) => match filelib_wildcard(&pattern, directory) {{
                Ok(names) => {names},
                Err(WildcardSyntax::Empty) => {empty},
                Err(WildcardSyntax::MissingDelimiter) => {delimiter},
                Err(WildcardSyntax::NestedAlternatives {{ prefix, arms }}) => {{
                    let prefix = wildcard_diagnostic_tokens(&prefix);
                    let arms = arms.iter().rev().map(|arm| wildcard_diagnostic_tokens(arm)).collect::<Option<Vec<_>>>();
                    match (prefix, arms) {{
                        (Some(prefix), Some(arms)) => {{
                            let _tokens = |tokens: Vec<WildcardDiagnosticToken>| {tokens};
                            {nested}
                        }}
                        _ => {bad_pattern},
                    }}
                }}
            }},
            (None, _) => {bad_pattern},
            (_, (None, true)) => {undef},
            (_, (None, false)) => {bad_selector},
        }}"
    )
}

fn text(value: &str, ty: Type, rep: Representation<'_>) -> String {
    references::variants(value, ty, "_characters", rep.shapes, |value, ty| match rep
        .shapes
        .list_element(ty)
    {
        Some(None) => "Some(String::new())".into(),
        Some(Some(element)) => {
            let point = references::variants(
                "_point",
                element,
                "_char",
                rep.shapes,
                |value, ty| {
                    if ty != Type::Integer {
                        return "None".into();
                    }
                    if rep.bigint {
                        format!(
                            "match {value} {{ Integer::Small(point) => u32::try_from(*point).ok().and_then(char::from_u32), _ => None }}"
                        )
                    } else {
                        format!("u32::try_from(*({value})).ok().and_then(char::from_u32)")
                    }
                },
            );
            format!("wildcard_text({value}, |_point| {point})")
        }
        None => "None::<String>".into(),
    })
}
