use super::{Representation, function};
use crate::analysis::Type;
use crate::shapes::{
    EMPTY_AT_ZERO, Repr, SOURCE_FIELD, STAGES_FIELD, Shape, StreamFields, WHOLE_AT_ZERO,
};
use std::fmt::Write as _;

/// Prints a `%Stream{}` as Elixir does, with its first source and one function
/// for each stage. Here, a stage of a stream holds that stream as its source.
/// A function prints without the numbers that depend on Elixir's compiler.
pub(super) fn stream(ty: Type, representation: Representation<'_>) -> String {
    let functions = stream_functions(ty, "value", representation);
    let printer = Printer {
        value: &|ty, value| {
            format!(
                "{}(out, &{value});",
                function(representation.shapes.repr(ty))
            )
        },
        empty: "out.colored_text(\"[]\", InspectColor::List);",
    };
    let source = stream_source(ty, "value", &printer, representation);
    format!(
        "let functions: usize = {functions};
        out.text.push_str(\"#Stream<\");
        out.sequence(\"[\", \"]\", SectionStyle::Keywords, 0..2, |out, field| if field == 0 {{
            out.keyword(\"enum\"); {source}
        }} else {{
            out.keyword(\"funs\");
            out.sequence(\"[\", \"]\", SectionStyle::List, 0..functions, |out, _| out.text.push_str(\"#Function<1>\"));
        }});
        out.text.push_str(\">\");"
    )
}

/// How many functions the stream shows.
pub(in crate::emit) fn stream_functions(
    ty: Type,
    value: &str,
    representation: Representation<'_>,
) -> String {
    let Some(StreamFields { source, stage }) = representation.shapes.stream_fields(ty) else {
        return "0".into();
    };
    let earlier = members(
        source,
        &format!("{value}.{SOURCE_FIELD}"),
        representation,
        &|ty, value| stream_functions(ty, value, representation),
    );
    let more = match earlier.as_str() {
        "0" => "1".into(),
        number if number.starts_with("1") => format!("1 + {number}"),
        choice => format!("1 + ({choice})"),
    };
    let tags = [EMPTY_AT_ZERO, WHOLE_AT_ZERO];
    match amount_is_zero(stage, value, &tags, representation) {
        Some(zero) => format!("if {zero} {{ 0 }} else {{ {more} }}"),
        None => more,
    }
}

/// Whether the source that the stream shows is one that a stage of the library
/// did not keep. Layouts do not tell the tags apart. With an amount of zero, a
/// stage shows no source, or prints it as a value of its own.
pub(in crate::emit) fn stream_hides_source(
    ty: Type,
    value: &str,
    representation: Representation<'_>,
) -> String {
    let shapes = representation.shapes;
    let Some(StreamFields { source, stage }) = shapes.stream_fields(ty) else {
        return "false".into();
    };
    let earlier = members(
        source,
        &format!("{value}.{SOURCE_FIELD}"),
        representation,
        &|ty, value| stream_hides_source(ty, value, representation),
    );
    let hides = members(stage, "(*stage)", representation, &|ty, value| {
        let tagged = matches!(shapes.get(ty), Some(Shape::Tuple(fields))
            if fields.first().is_some_and(|field| field.is_atom()));
        if tagged {
            format!("{value}.0 == \"delegated\"")
        } else {
            "false".into()
        }
    });
    let here = format!("{value}.{STAGES_FIELD}.iter().any(|stage| {hides})");
    let hidden = match (hides.as_str(), earlier.as_str()) {
        ("false", _) => earlier,
        (_, "false") => here,
        _ => format!("{here} || {earlier}"),
    };
    let tags = [EMPTY_AT_ZERO, WHOLE_AT_ZERO];
    match amount_is_zero(stage, value, &tags, representation) {
        Some(zero) if hidden != "false" => format!("!{zero} && ({hidden})"),
        _ => hidden,
    }
}

/// The code that shows a value, and the one for an empty list.
pub(in crate::emit) struct Printer<'a> {
    pub(in crate::emit) value: &'a dyn Fn(Type, &str) -> String,
    pub(in crate::emit) empty: &'a str,
}

/// Prints the first source of the stream.
pub(in crate::emit) fn stream_source(
    ty: Type,
    value: &str,
    printer: &Printer<'_>,
    representation: Representation<'_>,
) -> String {
    let print = printer.value;
    let Some(fields) = representation.shapes.stream_fields(ty) else {
        return print(ty, value);
    };
    let held = format!("{value}.{SOURCE_FIELD}");
    let mut body = members(fields.source, &held, representation, &|ty, value| {
        stream_source(ty, value, printer, representation)
    });
    if let Some(zero) = amount_is_zero(fields.stage, value, &[WHOLE_AT_ZERO], representation) {
        body = format!(
            "if {zero} {{ {} }} else {{ {body} }}",
            print(fields.source, &held)
        );
    }
    if let Some(zero) = amount_is_zero(fields.stage, value, &[EMPTY_AT_ZERO], representation) {
        body = format!("if {zero} {{ {} }} else {{ {body} }}", printer.empty);
    }
    body
}

/// The code `each` gives for the value, whichever of its layouts it has.
fn members(
    ty: Type,
    value: &str,
    representation: Representation<'_>,
    each: &dyn Fn(Type, &str) -> String,
) -> String {
    let shapes = representation.shapes;
    let (Repr::Shape(id), Some(Shape::Union(members))) = (shapes.repr(ty), shapes.get(ty)) else {
        return each(ty, value);
    };
    let bodies = members
        .iter()
        .map(|&ty| each(ty, "(*item)"))
        .collect::<Vec<_>>();
    // The same for each layout, such as a number of functions.
    if ["0", "false"]
        .iter()
        .any(|constant| bodies.iter().all(|body| body == constant))
    {
        return bodies[0].clone();
    }
    let mut code = format!("match &{value} {{ ");
    for (index, body) in bodies.iter().enumerate() {
        let item = if body.contains("item") { "item" } else { "_" };
        write!(code, "Shape{id}::V{index}({item}) => {{ {body} }}, ").unwrap();
    }
    code.push('}');
    code
}

/// Whether the stage has one of the tags and an amount of zero. `None` if its
/// layout has no amount.
fn amount_is_zero(
    stage: Type,
    value: &str,
    tags: &[[&'static str; 2]],
    representation: Representation<'_>,
) -> Option<String> {
    let shapes = representation.shapes;
    let zero = if representation.bigint {
        "Integer::Small(0)"
    } else {
        "0"
    };
    let names = tags.iter().flatten().map(|name| format!("{name:?}"));
    let test = format!(
        "matches!(stage.0, {}) && matches!(stage.1, {zero})",
        names.collect::<Vec<_>>().join(" | ")
    );
    let has_zero = match (shapes.repr(stage), shapes.get(stage)) {
        (Repr::Shape(id), Some(Shape::Union(members))) => {
            let amounts = members.iter().enumerate();
            let amounts = amounts.filter(|&(_, &member)| shapes.stage_has_amount(member));
            let arms = amounts.map(|(index, _)| format!("Shape{id}::V{index}(stage) => {test}, "));
            let arms = arms.collect::<String>();
            if arms.is_empty() {
                return None;
            }
            let covered = members
                .iter()
                .all(|&member| shapes.stage_has_amount(member));
            let rest = if covered { "" } else { "_ => false" };
            format!("match stage {{ {arms}{rest} }}")
        }
        _ if shapes.stage_has_amount(stage) => test,
        _ => return None,
    };
    Some(format!(
        "{value}.{STAGES_FIELD}.iter().next().is_some_and(|stage| {has_zero})"
    ))
}
