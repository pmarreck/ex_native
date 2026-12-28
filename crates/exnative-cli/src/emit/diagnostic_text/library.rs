//! Elixir's own structs in error messages, as inspect/1 shows them.
//!
//! The parts come from the emitters of inspect/1. A message has no options
//! and no colors, so it needs none of the printer's state.
use super::super::inspect::{
    Printer, VERSION_LABELS, iso_call, iso_test, regex_modifiers, stream_functions,
    stream_hides_source, stream_source, version_conditions,
};
use super::super::{Representation, scalar_order};
use super::{items_text, marked_text, struct_text};
use crate::analysis::Type;
use crate::compare::Comparison;
use crate::shapes::{Repr, Shape, Shapes};

/// Whether a message may show a struct with a syntax that only `text` has.
pub(in crate::emit) fn prints_library_struct(shapes: &Shapes) -> bool {
    shapes.iter().any(|(_, shape)| {
        matches!(shape, Shape::Struct { module, .. } if matches!(
            module.strip_prefix("Elixir.").unwrap_or(module),
            "Date" | "Date.Range" | "DateTime" | "MapSet" | "NaiveDateTime" | "Regex"
                | "ExNative.Regex" | "Stream" | "Time" | "Version.Requirement"
        ))
    })
}

/// The text of a struct of Elixir that has its own inspection.
pub(super) fn text(value: &str, ty: Type, representation: Representation<'_>) -> Option<String> {
    let shapes = representation.shapes;
    let Some(Shape::Struct {
        module,
        fields,
        declaration_order,
    }) = shapes.get(ty)
    else {
        return None;
    };
    let place = format!("({value})");
    if shapes.is_jit_regex(ty) {
        return Some(format!("{place}.0.inspect_jit()"));
    }
    if let Some(call) = iso_call(ty, &place, "&mut _text", representation) {
        let text = format!(
            "{{ let mut _text = Vec::new(); {call}; String::from_utf8_lossy(&_text).into_owned() }}"
        );
        if shapes.has_iso_inspection(ty) {
            return Some(text);
        }
        let test = iso_test(ty, &place, representation)?;
        let plain = struct_text(value, module, fields, declaration_order, representation);
        return Some(format!("if {test} {text} else {{ {plain} }}"));
    }
    if let Some([source, options]) = shapes.regex_inspection_fields(ty) {
        let options_ty = fields[options].1;
        let modifiers = regex_modifiers(&format!("{place}.{options}"), options_ty, representation);
        let quoted = marked_text(&format!("&{place}.{source}"), Type::Binary, representation);
        let options = marked_text(&format!("&{place}.{options}"), options_ty, representation);
        return Some(format!(
            "match {modifiers} {{ \
             Some(_modifiers) => format!(\"~r/{{}}/{{_modifiers}}\", escape_regex_sigil({place}.{source}.as_bytes())), \
             None => format!(\"Regex.compile!({{}}, {{}})\", {quoted}, {options}) }}"
        ));
    }
    if let Some(order) = shapes.version_inspection_fields(ty) {
        let [pre, build] = version_conditions(fields, order, &place, representation);
        let shown = order.into_iter().zip(VERSION_LABELS).enumerate();
        let shown = shown.map(|(position, (index, label))| {
            let field = marked_text(
                &format!("&{place}.{index}"),
                fields[index].1,
                representation,
            );
            let field = format!("format!(\"{label} {{}}\", {field})");
            match position {
                3 => format!("({pre}).then(|| {field})"),
                4 => format!("({build}).then(|| {field})"),
                _ => format!("Some({field})"),
            }
        });
        let shown = shown.collect::<Vec<_>>().join(", ");
        return Some(format!(
            "inspect_sequence(\"%Version{{\", \"}}\", [{shown}].into_iter().flatten())"
        ));
    }
    if let Some(source) = shapes.version_requirement_source(ty) {
        return Some(format!(
            "format!(\"Version.parse_requirement!(\\\"{{}}\\\")\", String::from_utf8_lossy({place}.{source}.as_bytes()))"
        ));
    }
    match module.as_str() {
        "Elixir.Stream" => stream(&place, ty, representation),
        "Elixir.MapSet" => map_set(&place, fields, representation),
        "Elixir.Date.Range" => date_range(&place, fields, representation),
        _ => None,
    }
}

fn stream(value: &str, ty: Type, representation: Representation<'_>) -> Option<String> {
    representation.shapes.stream_fields(ty)?;
    let functions = stream_functions(ty, value, representation);
    let printer = Printer {
        value: &|ty, value| marked_text(&format!("&{value}"), ty, representation),
        empty: "\"[]\".to_owned()",
    };
    let source = stream_source(ty, value, &printer, representation);
    let hidden = stream_hides_source(ty, value, representation);
    let shown = format!(
        "{{ let _functions: usize = {functions}; let _source: String = {source}; \
         format!(\"#Stream<[enum: {{_source}}, funs: {{}}]>\", \
         inspect_sequence(\"[\", \"]\", (0.._functions).map(|_| \"#Function<1>\".to_owned()))) }}"
    );
    Some(if hidden == "false" {
        shown
    } else {
        format!("if {hidden} {{ \"#Stream<...>\".to_owned() }} else {{ {shown} }}")
    })
}

/// A set never shows its integers as a charlist.
fn map_set(
    value: &str,
    fields: &[(String, Type)],
    representation: Representation<'_>,
) -> Option<String> {
    let index = fields.iter().position(|(name, _)| name == "map")?;
    let list = match representation.shapes.get(fields[index].1)? {
        Shape::Map(None, _) => return Some("\"MapSet.new([])\".to_owned()".into()),
        Shape::Map(Some((key, _)), _) => {
            let keys = format!("({value}.{index}).iter().map(|(_key, _)| _key)");
            items_text(&keys, *key, representation)
        }
        _ => return None,
    };
    Some(format!("format!(\"MapSet.new({{}})\", {list})"))
}

fn date_range(
    value: &str,
    fields: &[(String, Type)],
    representation: Representation<'_>,
) -> Option<String> {
    let field = |name: &str| {
        let index = fields.iter().position(|(field, _)| field == name)?;
        Some((format!("&{value}.{index}"), fields[index].1))
    };
    let (step, step_ty) = field("step")?;
    if !matches!(representation.shapes.repr(step_ty), Repr::Integer) {
        return None;
    }
    let [first, last] = ["first", "last"]
        .map(|name| field(name).map(|(place, ty)| marked_text(&place, ty, representation)));
    let one = if representation.bigint {
        "&Integer::Small(1)"
    } else {
        "&1_i64"
    };
    let order = scalar_order(
        Comparison::Equal,
        Type::Integer,
        Type::Integer,
        representation,
    );
    let (first, last) = (first?, last?);
    let step_text = marked_text("_left", step_ty, representation);
    Some(format!(
        "{{ let (_left, _right) = ({step}, {one}); \
         let _step = if ({order}).is_eq() {{ String::new() }} else {{ format!(\", {{}}\", {step_text}) }}; \
         format!(\"Date.range({{}}, {{}}{{_step}})\", {first}, {last}) }}"
    ))
}
