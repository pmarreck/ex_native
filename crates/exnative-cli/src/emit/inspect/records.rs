//! Rendering structures, versions, dates, times and regex options.
use super::*;
/// The fields that the struct's Inspect shows, in declared order.
pub(super) fn inspected_struct(
    inspection: &StructInspection,
    fields: &[(String, Type)],
    order: &[usize],
    representation: Representation<'_>,
) -> String {
    let shown: Vec<_> = order
        .iter()
        .map(|&index| (index, fields[index].0.as_str(), fields[index].1))
        .filter(|(_, field, _)| inspection.shows(field))
        .collect();
    let mut hidden = String::new();
    for (position, (index, field, ty)) in shown.iter().enumerate() {
        if let Some(default) = inspection.optional(field) {
            let place = format!("&value.{index}");
            let condition = default_value::equals(&place, *ty, default, representation);
            if condition != "false" {
                write!(hidden, "{position} => !({condition}), ").unwrap();
            }
        }
    }
    let filter = if hidden.is_empty() {
        String::new()
    } else {
        format!(".filter(|index| match *index {{ {hidden}_ => true }})")
    };
    let shown = shown
        .into_iter()
        .map(|(index, field, ty)| (index, inspection.labels[field].as_str(), ty));
    let (open, close) = inspection.delimiters();
    enclosed_fields(
        [&open, close],
        shown,
        &filter,
        inspection.is_partial(),
        representation.shapes,
    )
}

fn enclosed_fields<'a>(
    [open, close]: [&str; 2],
    fields: impl Iterator<Item = (usize, &'a str, Type)>,
    filter: &str,
    partial: bool,
    shapes: &Shapes,
) -> String {
    let mut arms = String::new();
    let mut field_count = 0;
    for (index, label, ty) in fields {
        let nested = function(shapes.repr(ty));
        write!(arms, "{field_count} => {{ out.colored_text({label:?}, InspectColor::Atom); out.text.push(b' '); {nested}(out, &value.{index}); }}, ").unwrap();
        field_count += 1;
    }
    if partial {
        write!(arms, "{field_count} => out.text.push_str(\"...\"), ").unwrap();
        field_count += 1;
    }
    let indices = if filter.is_empty() {
        format!("0..{field_count}")
    } else {
        format!("(0..{field_count}){filter}")
    };
    let out = if arms.is_empty() { "_" } else { "out" };
    format!(
        r#"out.sequence({open:?}, {close:?}, SectionStyle::Strict, {indices}, |{out}, index| match index {{ {arms} _ => unreachable!("struct field index"), }});"#
    )
}

pub(super) fn version(
    fields: &[(String, Type)],
    order: [usize; 5],
    representation: Representation<'_>,
) -> String {
    let [pre_present, build_present] = version_conditions(fields, order, "value", representation);
    let filter = format!(
        ".filter(|index| match *index {{ 3 => {pre_present}, 4 => {build_present}, _ => true }})"
    );
    let fields = order
        .into_iter()
        .zip(VERSION_LABELS)
        .map(|(index, label)| (index, label, fields[index].1));
    enclosed_fields(
        ["%Version{", "}"],
        fields,
        &filter,
        false,
        representation.shapes,
    )
}

pub(in crate::emit) const VERSION_LABELS: [&str; 5] =
    ["major:", "minor:", "patch:", "pre:", "build:"];

/// Whether a version shows its `pre` and its `build`.
pub(in crate::emit) fn version_conditions(
    fields: &[(String, Type)],
    order: [usize; 5],
    value: &str,
    representation: Representation<'_>,
) -> [String; 2] {
    let [_, _, _, pre, build] = order;
    let pre_present = if representation.shapes.is_empty_list(fields[pre].1) {
        "false".to_owned()
    } else {
        let length = length_method(fields[pre].1, representation.shapes);
        format!("{value}.{pre}.{length}() != 0")
    };
    let build_type = fields[build].1;
    let build_present = if representation
        .shapes
        .alternatives(&build_type)
        .iter()
        .any(|member| member.is_atom())
    {
        let atom =
            representation.project_operand(&format!("&{value}.{build}"), build_type, Type::ATOM);
        format!("!({atom}).is_some_and(|atom| *atom == \"nil\")")
    } else {
        "true".to_owned()
    };
    [pre_present, build_present]
}

/// The call that writes a date, a time or both to `text`.
pub(in crate::emit) fn iso_call(
    ty: Type,
    value: &str,
    text: &str,
    representation: Representation<'_>,
) -> Option<String> {
    let shapes = representation.shapes;
    let bigint = representation.bigint;
    let year_fits_sigil = |year: usize| {
        if bigint {
            format!("matches!(&{value}.{year}, Integer::Small(-9999..=9999))")
        } else {
            format!("(-9999..=9999).contains(&{value}.{year})")
        }
    };
    let date = |[year, month, day]: [usize; 3]| {
        format!("[&{value}.{year}, &{value}.{month}, &{value}.{day}]")
    };
    let time = |[hour, minute, second, microsecond]: [usize; 4]| {
        iso_integer_values(
            &format!(
                "&{value}.{hour}, &{value}.{minute}, &{value}.{second}, &{value}.{microsecond}.0, &{value}.{microsecond}.1"
            ),
            bigint,
        )
    };
    if let Some(fields) = shapes.iso_date_inspection_fields(ty) {
        let sigil = year_fits_sigil(fields[0]);
        return Some(format!("iso_date({text}, {}, {sigil})", date(fields)));
    }
    if let Some(fields) = shapes.iso_time_inspection_fields(ty) {
        return Some(format!("iso_time({text}, {})", time(fields)));
    }
    if let Some((day, clock)) = shapes.iso_naive_datetime_inspection_fields(ty) {
        let sigil = year_fits_sigil(day[0]);
        return Some(format!(
            "iso_naive_datetime({text}, {}, {}, {sigil})",
            date(day),
            time(clock)
        ));
    }
    let (day, clock, [zone, abbreviation, utc, standard]) =
        shapes.iso_datetime_inspection_fields(ty)?;
    let sigil = year_fits_sigil(day[0]);
    let offsets = iso_integer_values(&format!("&{value}.{utc}, &{value}.{standard}"), bigint);
    Some(format!(
        "iso_datetime({text}, {}, {}, {sigil}, {value}.{zone}.as_bytes(), {value}.{abbreviation}.as_bytes(), {offsets})",
        date(day),
        time(clock)
    ))
}

/// Whether `iso_call` can print the value, for a layout that does not tell.
pub(in crate::emit) fn iso_test(
    ty: Type,
    value: &str,
    representation: Representation<'_>,
) -> Option<String> {
    let shapes = representation.shapes;
    let small = |fields: &str| {
        if representation.bigint {
            format!(
                "[{fields}].map(|part| match part {{ Integer::Small(part) => Some(*part), Integer::Big(_) => None }})"
            )
        } else {
            format!("[{fields}].map(|part| Some(*part))")
        }
    };
    let time = |[hour, minute, second, microsecond]: [usize; 4]| {
        let parts = small(&format!(
            "&{value}.{hour}, &{value}.{minute}, &{value}.{second}, &{value}.{microsecond}.0, &{value}.{microsecond}.1"
        ));
        format!(" && iso_time_fits({parts})")
    };
    let fields = if shapes.iso_date_inspection_fields(ty).is_some() {
        String::new()
    } else if let Some(clock) = shapes.iso_time_inspection_fields(ty) {
        time(clock)
    } else if let Some((_, clock)) = shapes.iso_naive_datetime_inspection_fields(ty) {
        time(clock)
    } else {
        let (_, clock, [zone, _, utc, standard]) = shapes.iso_datetime_inspection_fields(ty)?;
        let offsets = small(&format!("&{value}.{utc}, &{value}.{standard}"));
        format!(
            "{} && iso_offset_fits({value}.{zone}.as_bytes(), {offsets})",
            time(clock)
        )
    };
    Some(format!("{value}.0 == \"Elixir.Calendar.ISO\"{fields}"))
}

fn iso_integer_values(fields: &str, bigint: bool) -> String {
    let integers = if bigint {
        r#".map(|component| match component {
            Integer::Small(value) => *value,
            Integer::Big(_) => unreachable!("validated ISO component"),
        })"#
    } else {
        ".map(|component| *component)"
    };
    format!("[{fields}]{integers}")
}

pub(super) fn regex(
    source: usize,
    options: usize,
    options_ty: Type,
    representation: Representation<'_>,
) -> String {
    let modifiers = regex_modifiers(&format!("value.{options}"), options_ty, representation);
    let inspect_options = function(representation.shapes.repr(options_ty));
    format!(
        r#"let source = value.{source}.as_bytes();
        if let Some(modifiers) = {modifiers} {{
            out.paint(InspectColor::Regex, |out| {{
                out.text.push_str("~r/");
                out.text.push_str(&escape_regex_sigil(source));
                out.text.push(b'/');
                out.text.push_str(&modifiers);
            }});
        }} else {{
            let remaining = out.remaining;
            out.text.push_str("Regex.compile!(");
            out.byte_string(source);
            out.remaining = remaining;
            out.text.push_str(", ");
            {inspect_options}(out, &value.{options});
            out.remaining = remaining;
            out.text.push(b')');
        }}"#
    )
}

/// `Option<String>`: the letters after a regex sigil, if they can express
/// the options.
pub(in crate::emit) fn regex_modifiers(
    options: &str,
    ty: Type,
    representation: Representation<'_>,
) -> String {
    let element = representation.shapes.list_element(ty);
    match element.expect("regex options list") {
        Some(ty) => {
            let option = regex_option(ty, "_option", representation);
            format!("regex_modifiers({options}.iter().map(|_option| {option}))")
        }
        None => "Some(String::new())".into(),
    }
}

fn regex_option(ty: Type, value: &str, representation: Representation<'_>) -> String {
    match representation.shapes.get(ty) {
        None if ty.is_atom() => format!("RegexInspectOption::Atom(*{value})"),
        Some(Shape::Union(options)) => {
            let Repr::Shape(id) = representation.shapes.repr(ty) else {
                unreachable!()
            };
            let mut output = format!("match {value} {{ ");
            for (index, &option) in options.iter().enumerate() {
                let tag = regex_option(option, "_option", representation);
                write!(output, "Shape{id}::V{index}(_option) => {tag}, ").unwrap();
            }
            output.push('}');
            output
        }
        Some(Shape::Tuple(fields))
            if fields.len() == 2
                && fields.iter().all(|field| {
                    representation
                        .shapes
                        .alternatives(field)
                        .iter()
                        .any(|member| member.is_atom())
                }) =>
        {
            let first =
                representation.project_operand(&format!("&{value}.0"), fields[0], Type::ATOM);
            let second =
                representation.project_operand(&format!("&{value}.1"), fields[1], Type::ATOM);
            format!(
                r#"if matches!(({first}, {second}), (Some(&"newline"), Some(&"anycrlf"))) {{
                RegexInspectOption::NewlineAnyCrlf
            }} else {{ RegexInspectOption::Other }}"#
            )
        }
        _ => "RegexInspectOption::Other".into(),
    }
}
