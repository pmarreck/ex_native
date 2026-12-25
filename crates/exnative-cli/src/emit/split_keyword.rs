use super::{Representation, Shape, Type, builtin_function_clause, references};
use crate::emit::owned;

pub(super) fn split(
    ty: Type,
    empty_pattern: bool,
    literal: Option<(Option<usize>, bool)>,
    rep: Representation<'_>,
) -> String {
    let parts_error = builtin_function_clause("String.parts_to_index/1");
    let selected_parts = format!("_options.parts().map_err(|()| {parts_error})?");
    references::variants("_pattern", ty, "_split_pattern", rep.shapes, |value, ty| {
        if let Some((parts, trim)) = literal {
            if ty.is_binary() {
                let (function, propagate) = if empty_pattern {
                    ("split_grapheme_pattern", "?")
                } else {
                    ("split_pattern", "")
                };
                format!("{function}(&_text, &{value}, {parts:?}, {trim}){propagate}")
            } else {
                let needles = super::binary_pattern::split_needles(value, ty, rep);
                format!("split_pattern_list(&_text, &({needles}), {parts:?}, {trim})?")
            }
        } else if !ty.is_binary() {
            let needles = super::binary_pattern::split_needles(value, ty, rep);
            format!("{{ let _needles = {needles};
                if _needles.len() == 0 {{
                    split_positions(&_text, std::iter::empty(), None, _options.trim_is_truthy())
                }} else {{
                    validate_split_needles(&_needles, _options.uses_direct_pattern())?;
                    split_valid_pattern_list(&_text, &_needles, {selected_parts}, _options.trims_empty_parts())
                }} }}")
        } else if empty_pattern {
            format!(
                "{{ let parts = {selected_parts}; let trim = _options.trims_empty_parts();
                if {value}.byte_length() == 0 {{
                    split_grapheme_parts(&_text, parts, trim, _options.starts_with_empty_part())?
                }} else {{
                    split_pattern(&_text, &{value}, parts, trim)
                }} }}"
            )
        } else {
            format!(
                "split_pattern(&_text, &{value}, {selected_parts}, _options.trims_empty_parts())"
            )
        }
    })
}

pub(super) fn options(ty: Type, rep: Representation<'_>) -> String {
    references::variants("_keyword", ty, "_list", rep.shapes, |value, ty| {
        match rep.shapes.list_element(ty) {
            Some(None) => "SplitKeywordOptions::default()".into(),
            Some(Some(element)) => {
                let step =
                    references::variants("_entry", element, "_variant", rep.shapes, |value, ty| {
                        let Some(Shape::Tuple(fields)) = rep.shapes.get(ty) else {
                            return "()".into();
                        };
                        let [key, argument] = fields.as_slice() else {
                            return "()".into();
                        };
                        let key = rep.project_operand(
                            &owned(&format!("{value}.0"), *key, rep),
                            *key,
                            Type::ATOM,
                        );
                        let argument_value = owned(&format!("{value}.1"), *argument, rep);
                        let parts = parts(&argument_value, *argument, rep);
                        let trim = trim(&argument_value, *argument, rep);
                        format!(
                            "match {key} {{
                        Some(\"parts\") => {{ options.parts.get_or_insert_with(|| {parts}); }},
                        Some(\"trim\") => {{ options.trim.get_or_insert_with(|| {trim}); }},
                        _ => (),
                    }}"
                        )
                    });
                format!(
                    "{{ let mut options = SplitKeywordOptions::default();
                    for _entry in {value}.iter() {{ {step}; }} options }}"
                )
            }
            None => format!("return Err({})", builtin_function_clause("String.split/3")),
        }
    })
}

fn parts(value: &str, ty: Type, rep: Representation<'_>) -> String {
    references::variants(value, ty, "_parts", rep.shapes, |value, ty| match ty {
        Type::Atom(_) => format!("if {value} == \"infinity\" {{ Ok(None) }} else {{ Err(()) }}"),
        Type::Integer if rep.bigint => format!(
            "match {value} {{
                Integer::Small(n) if n > 0 => Ok(Some(usize::try_from(n).unwrap_or(usize::MAX))),
                Integer::Big(n) if n.as_ref() > &IBig::from(0) =>
                    Ok(Some(usize::try_from(n.as_ref()).unwrap_or(usize::MAX))),
                _ => Err(()),
            }}"
        ),
        Type::Integer => format!(
            "{{ let n = {value}; if n > 0 {{ Ok(Some(usize::try_from(n).unwrap_or(usize::MAX))) }} else {{ Err(()) }} }}"
        ),
        _ => "Err(())".into(),
    })
}

fn trim(value: &str, ty: Type, rep: Representation<'_>) -> String {
    references::variants(value, ty, "_trim", rep.shapes, |value, ty| {
        if ty.is_atom() {
            format!(
                "match {value} {{ \"false\" => SplitTrim::False, \"true\" => SplitTrim::True,
                \"nil\" => SplitTrim::Other(false), _ => SplitTrim::Other(true), }}"
            )
        } else {
            "SplitTrim::Other(true)".into()
        }
    })
}
