use super::{
    FunctionId, Mapping, Representation, Shape, Type, TypedExpr, case, expression, inspect,
    rust_identifiers,
};
use crate::analysis::{Filename, FilenameComponent, PathChardata};
use crate::shapes::Repr;
use crate::shapes::Shapes;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

pub(super) fn emit_call<'a>(
    operation: PathChardata,
    arguments: &'a [TypedExpr],
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let name = match operation {
        PathChardata::Type => "path_type_chardata",
        PathChardata::Relative => "path_relative_chardata",
        PathChardata::Join => "path_join_chardata",
        PathChardata::JoinMany => "path_join_chardata_many",
    };
    rust.push_str("{ ");
    emit_operands(arguments, indices, rust, line, mappings, representation);
    write!(rust, "{name}(").unwrap();
    for (index, argument) in arguments.iter().enumerate() {
        let projected = projection(&format!("&_path{index}"), argument.ty, representation);
        if operation == PathChardata::Type {
            write!(rust, "{projected}, ").unwrap();
        } else {
            write!(rust, "|| {{ {projected} }}, ").unwrap();
        }
    }
    rust.push_str(")? }");
}

pub(super) fn emit_component<'a>(
    part: FilenameComponent,
    arguments: &'a [TypedExpr],
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let project = Filename::Component(part).projects_path_terms(arguments);
    if project {
        rust.push_str("{ ");
        // Complete all argument expressions before IO.chardata_to_string can fail.
        emit_operands(arguments, indices, rust, line, mappings, representation);
        for (index, argument) in arguments.iter().enumerate() {
            if !argument.ty.is_binary() {
                let projected = projection(&format!("&_path{index}"), argument.ty, representation);
                write!(
                    rust,
                    "let _path{index} = path_chardata_binary(|| {{ {projected} }})?; "
                )
                .unwrap();
            }
        }
    }

    let name = match part {
        FilenameComponent::Basename(_) => "filename_basename",
        FilenameComponent::Dirname => "filename_dirname",
        FilenameComponent::Extension => "filename_extension",
        FilenameComponent::Rootname(_) => "filename_rootname",
        FilenameComponent::Split => "List::from_values(filename_split",
    };
    let mut operand = |index: usize, rust: &mut String| {
        if project {
            write!(rust, "_path{index}").unwrap();
        } else {
            expression(
                &arguments[index],
                indices,
                rust,
                line,
                mappings,
                representation,
            );
        }
    };
    write!(rust, "{name}(").unwrap();
    operand(0, rust);
    match part {
        FilenameComponent::Basename(true) | FilenameComponent::Rootname(true) => {
            rust.push_str(", Some(");
            operand(1, rust);
            rust.push(')');
        }
        FilenameComponent::Basename(false) | FilenameComponent::Rootname(false) => {
            rust.push_str(", None");
        }
        _ => {}
    }
    rust.push(')');
    if part == FilenameComponent::Split {
        rust.push_str(".into_iter())");
    }
    if project {
        rust.push_str(" }");
    }
}

fn emit_operands<'a>(
    arguments: &'a [TypedExpr],
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    for (index, argument) in arguments.iter().enumerate() {
        write!(rust, "let _path{index} = ").unwrap();
        expression(argument, indices, rust, line, mappings, representation);
        rust.push_str("; ");
    }
}

pub(super) fn projection(value: &str, ty: Type, representation: Representation<'_>) -> String {
    match representation.shapes.repr(ty) {
        Repr::Binary => format!("PathValue::Binary({value})"),
        Repr::BinaryList => format!(
            "PathValue::List(PathList::new(({value}).as_slice().iter().map(PathValue::Binary), None))"
        ),
        Repr::Integer if representation.bigint => format!(
            "match {value} {{ Integer::Small(point) => PathValue::Codepoint(*point), Integer::Big(point) => PathValue::WideInteger(point.as_ref()) }}"
        ),
        Repr::Integer => format!("PathValue::Codepoint(*({value}))"),
        Repr::Shape(id) if can_project_shape(representation.shapes.get(ty)) => {
            format!("path_value_{id}({value})")
        }
        _ => opaque(value, ty, representation),
    }
}

fn opaque(value: &str, ty: Type, representation: Representation<'_>) -> String {
    let shapes = representation.shapes;
    let (keyword, render) = if opaque_inspection(ty, shapes).is_some() {
        let ordinary = format!("{}(out, item);", inspect::function(shapes.repr(ty)));
        if let Some(test) = inspect::keyword_item(ty, shapes, false) {
            let keyword = inspect::keyword_item(ty, shapes, true).expect("same keyword layout");
            (
                test,
                format!("if _keyword {{ {keyword} }} else {{ {ordinary} }}"),
            )
        } else {
            ("false".into(), ordinary)
        }
    } else {
        let text = case::value_text("item", ty, representation);
        (
            "false".into(),
            format!("out.text.extend_from_slice(({text}).as_bytes());"),
        )
    };
    format!(
        "{{ let item = {value}; PathValue::Other(PathOpaque {{ keyword: {keyword}, render: Box::new(move |out, _keyword| {{ {render} }}) }}) }}"
    )
}

fn opaque_inspection(ty: Type, shapes: &Shapes) -> Option<BTreeMap<Repr, Type>> {
    let mut layouts = BTreeMap::new();
    shapes
        .inspect_layouts(ty, &mut layouts, true, &mut |_| false)
        .then_some(layouts)
}

pub(super) fn inspection_layouts(
    types: impl Iterator<Item = Type>,
    shapes: &Shapes,
    layouts: &mut BTreeMap<Repr, Type>,
) {
    let mut pending: Vec<_> = types.collect();
    let mut seen = BTreeSet::new();
    while let Some(ty) = pending.pop() {
        if !seen.insert(shapes.repr(ty)) {
            continue;
        }
        match shapes.get(ty) {
            Some(Shape::Union(members)) => pending.extend(members.iter().copied()),
            Some(
                Shape::List(Some(item))
                | Shape::ListPrefix { element: item, .. }
                | Shape::RecursiveList(item),
            ) => pending.push(*item),
            Some(
                Shape::ImproperList {
                    item: head,
                    terminal: tail,
                }
                | Shape::ImproperCons { head, tail },
            ) => pending.extend([*head, *tail]),
            Some(Shape::List(None)) => {}
            _ if matches!(ty, Type::Binary | Type::BinaryList | Type::Integer) => {}
            _ => layouts.extend(opaque_inspection(ty, shapes).into_iter().flatten()),
        }
    }
}

fn can_project_shape(shape: Option<&Shape>) -> bool {
    matches!(
        shape,
        Some(
            Shape::Union(_)
                | Shape::List(_)
                | Shape::ListPrefix { .. }
                | Shape::ImproperCons { .. }
                | Shape::ImproperList { .. }
                | Shape::RecursiveList(_)
        )
    )
}

fn projector_id(identifier: &str) -> Option<usize> {
    identifier.strip_prefix("path_value_")?.parse().ok()
}

pub(super) fn declarations(source: &str, representation: Representation<'_>) -> String {
    let mut pending: Vec<_> = rust_identifiers(source).filter_map(projector_id).collect();
    let mut emitted = BTreeSet::new();
    let mut declarations = String::new();
    while let Some(id) = pending.pop() {
        if !emitted.insert(id) || !can_project_shape(Repr::Shape(id).shape(representation.shapes)) {
            continue;
        }
        let body = projector(id, representation);
        pending.extend(rust_identifiers(&body).filter_map(projector_id));
        declarations.push_str(&body);
    }
    declarations
}

fn projector(id: usize, representation: Representation<'_>) -> String {
    let shape = Repr::Shape(id).shape(representation.shapes);
    let mut output = String::new();
    let body = match shape {
        Some(Shape::Union(members)) => {
            let mut arms = String::from("match value { ");
            for (index, &member) in members.iter().enumerate() {
                let term = projection("_member", member, representation);
                write!(arms, "Shape{id}::V{index}(_member) => {term}, ").unwrap();
            }
            arms.push('}');
            arms
        }
        Some(Shape::List(None)) => {
            "PathValue::List(PathList::new(std::iter::empty(), None))".into()
        }
        Some(Shape::List(Some(item)) | Shape::ListPrefix { element: item, .. }) => {
            let item = projection("_item", *item, representation);
            format!("PathValue::List(PathList::new(value.iter().map(|_item| {item}), None))")
        }
        Some(Shape::ImproperList { item, terminal }) => {
            let item = projection("_item", *item, representation);
            let tail = projection("&value.1", *terminal, representation);
            format!(
                "PathValue::List(PathList::with_tail(value.0.iter().map(|_item| {item}), {tail}))"
            )
        }
        Some(Shape::ImproperCons { head, tail }) => {
            let head = projection("&value.0", *head, representation);
            let tail = projection("&value.1", *tail, representation);
            format!(
                "PathValue::List(PathList::with_tail(std::iter::once_with(move || {head}), {tail}))"
            )
        }
        Some(Shape::RecursiveList(leaf)) => {
            let term = projection("_leaf", *leaf, representation);
            let leaf = representation.rust_type(*leaf);
            writeln!(output, "fn path_recursive_{id}(value: &RecursiveItem<{leaf}>) -> PathValue<'_> {{ match value {{ RecursiveItem::Leaf(_leaf) => {term}, RecursiveItem::Branch(list) => PathValue::List(PathList::new(list.iter().map(path_recursive_{id}), None)), }} }}").unwrap();
            format!("PathValue::List(PathList::new(value.iter().map(path_recursive_{id}), None))")
        }
        _ => unreachable!("emission only requests supported path projections"),
    };
    writeln!(
        output,
        "fn path_value_{id}(value: &Shape{id}) -> PathValue<'_> {{ {body} }}"
    )
    .unwrap();
    output
}
