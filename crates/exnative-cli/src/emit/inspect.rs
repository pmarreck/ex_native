use super::{Mapping, Representation, expression, length_method, scalar_order, unread};
use crate::analysis::{ExprKind, FunctionId, InspectionDocumentLayout, Program, Type};
use crate::compare::Comparison;
use crate::shapes::{Repr, Shape, Shapes};
use std::collections::BTreeMap;
use std::fmt::Write as _;

mod records;
use records::*;
pub(super) fn function(ty: Repr) -> String {
    match ty {
        Repr::Integer => "inspect_integer".into(),
        Repr::Float => "inspect_float_value".into(),
        Repr::Atom => "inspect_atom_term".into(),
        Repr::Binary => "inspect_binary_value".into(),
        Repr::Bitstring => "inspect_bitstring_value".into(),
        Repr::BinaryList => "inspect_binary_list".into(),
        Repr::Shape(id) => format!("inspect_shape_{id}"),
    }
}

pub(super) fn emit<'a>(
    rust: &mut String,
    program: &'a Program,
    indices: &BTreeMap<&FunctionId, usize>,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    rust.push_str(include_str!("../inspect_modes.rs"));
    rust.push_str(include_str!("../runtime/inspect_layout.rs"));
    let shapes = representation.shapes;
    let mut layouts = BTreeMap::new();
    let mut custom_layouts = BTreeMap::<_, BTreeMap<_, _>>::new();
    for entry in program.functions.values() {
        entry.body.walk(&mut |expression| {
            if let ExprKind::InspectValue { value, custom, .. } = &expression.kind {
                if let Some(dispatch) = custom {
                    for call in &dispatch.calls {
                        let input = match &call.kind {
                            ExprKind::FlattenInspectionDocument { value, .. } => value.as_ref(),
                            _ => call,
                        };
                        let ExprKind::Call(_, arguments) = &input.kind else {
                            unreachable!("nested inspection requires a source call");
                        };
                        custom_layouts
                            .entry(shapes.repr(arguments[0].ty))
                            .or_default()
                            .insert(dispatch.site, call);
                    }
                }
                assert!(
                    shapes.inspect_layouts(value.ty, &mut layouts, false, &mut |ty| {
                        custom_layouts.contains_key(&shapes.repr(ty))
                    })
                );
            } else if let ExprKind::Filename(operation, arguments) = &expression.kind
                && operation.projects_path_terms(arguments)
            {
                super::path_chardata::inspection_layouts(
                    arguments.iter().map(|arg| arg.ty),
                    shapes,
                    &mut layouts,
                );
            }
        });
    }
    // An inspector of the program is called with the actor that prints.
    let actor = representation.actor_context && !custom_layouts.is_empty();
    super::emit_runtime_template(
        rust,
        include_str!("../runtime/value_inspect.rs"),
        &[
            (
                "actor field",
                if actor {
                    "actor: Option<&'a ActorContext>,"
                } else {
                    ""
                },
            ),
            ("no actor", if actor { "actor: None," } else { "" }),
        ],
    );
    let explicit_radix = program
        .reachability
        .capabilities
        .contains_key("inspect-integer-radix");
    if layouts
        .values()
        .any(|&ty| shapes.regex_inspection_fields(ty).is_some())
    {
        rust.push_str(include_str!("../runtime/inspect_regex.rs"));
    }
    if layouts
        .values()
        .any(|&ty| matches!(shapes.get(ty), Some(Shape::RawFile { .. })))
    {
        rust.push_str(include_str!("../runtime/inspect_file_descriptor.rs"));
    }
    for (repr, ty) in layouts {
        let name = function(repr);
        let rust_type = representation.rust_type(ty);
        if let Some(dispatch) = custom_layouts.get(&repr) {
            let line = rust.lines().count() + 1;
            write!(rust, "fn {name}(out: &mut ValueInspection, value: &{rust_type}) {{ (|| -> Result<(), RuntimeError> {{ {}match out.custom_site {{ ", if actor { "let _actor = out.actor.expect(\"printing actor\"); " } else { "" }).unwrap();
            for (site, call) in dispatch {
                write!(rust, "Some({site}) => {{ ").unwrap();
                if let ExprKind::FlattenInspectionDocument { value, layout, .. } = &call.kind {
                    let text = document_text(layout, "out.text");
                    let document = unread::or_wildcard("document", &text);
                    write!(rust, "let {document} = &(").unwrap();
                    expression(value, indices, rust, line, mappings, representation);
                    write!(rust, "); {text}").unwrap();
                } else {
                    rust.push_str("let document = &(");
                    expression(call, indices, rust, line, mappings, representation);
                    rust.push_str("); out.text.extend_from_slice(document.as_bytes()); ");
                }
                rust.push_str("}, ");
            }
            rust.push_str("_ => unreachable!(\"analyzed inspection dispatch\"), }; Ok(()) })().expect(\"verified inspection document\"); }\n");
        } else {
            let body = render(ty, representation, explicit_radix);
            let value = unread::or_wildcard("value", &body);
            writeln!(
                rust,
                "fn {name}(out: &mut ValueInspection, {value}: &{rust_type}) {{ {body} }}"
            )
            .unwrap();
        }
    }
}

/// The code of `append_document`.
fn document_text(layout: &InspectionDocumentLayout, output: &str) -> String {
    let mut text = String::new();
    append_document(&mut text, layout, output);
    text
}

pub(super) fn append_document(rust: &mut String, layout: &InspectionDocumentLayout, output: &str) {
    use InspectionDocumentLayout as Document;
    match layout {
        Document::Binary => {
            write!(rust, "{output}.extend_from_slice(document.as_bytes()); ").unwrap();
        }
        Document::Empty => {}
        Document::List(item) => {
            rust.push_str("for document in document.iter() { ");
            append_document(rust, item, output);
            rust.push_str("} ");
        }
        Document::Cons(head, tail) => {
            for (index, part) in [head, tail].into_iter().enumerate() {
                write!(rust, "{{ let document = &document.{index}; ").unwrap();
                append_document(rust, part, output);
                rust.push_str("} ");
            }
        }
        Document::Union { id, members } => {
            rust.push_str("match document { ");
            for (index, member) in members.iter().enumerate() {
                let text = document_text(member, output);
                let document = unread::or_wildcard("document", &text);
                write!(rust, "Shape{id}::V{index}({document}) => {{ {text}}}, ").unwrap();
            }
            rust.push_str("} ");
        }
        Document::Break(padding) => {
            write!(
                rust,
                "out.document_break(document.1.as_bytes(), {padding}); "
            )
            .unwrap();
        }
        Document::Nest(body) => {
            rust.push_str("{ let document = &document.1; ");
            append_document(rust, body, output);
            rust.push_str("} ");
        }
        Document::Group(body) => {
            rust.push_str("{ out.begin_group(); let document = &document.1; ");
            append_document(rust, body, output);
            rust.push_str("out.end_group(); } ");
        }
    }
}

fn render(ty: Type, representation: Representation<'_>, explicit_radix: bool) -> String {
    match representation.shapes.repr(ty) {
        Repr::Integer if explicit_radix => {
            let radix = if representation.bigint {
                "Integer::Small(i64::from(out.modes.radix.base()))"
            } else {
                "i64::from(out.modes.radix.base())"
            };
            format!(r#"out.paint(InspectColor::Number, |out| if out.modes.radix == InspectRadix::Decimal {{
                use std::io::Write as _;
                write!(out.text, "{{value}}").unwrap();
            }} else {{
                let digits = format_integer(value.clone(), {radix}).expect("verified inspect base");
                let digits = std::str::from_utf8(digits.as_bytes()).expect("integer digits are ASCII");
                out.number_text(digits);
            }});"#)
        }

        Repr::Integer => r#"out.paint(InspectColor::Number, |out| {
            use std::io::Write as _;
            write!(out.text, "{value}").unwrap();
        });"#.into(),
        Repr::Atom => r#"let color = match *value {
            "true" | "false" => InspectColor::Boolean,
            "nil" => InspectColor::Nil,
            _ => InspectColor::Atom,
        };
        out.colored_text(std::str::from_utf8(inspect_atom_value(value).as_bytes()).expect("atom inspection is UTF-8"), color);"#.into(),
        Repr::Float => r#"out.colored_text(std::str::from_utf8(inspect_float(f64::from_bits(value.0)).as_bytes()).expect("float inspection is ASCII"), InspectColor::Number);"#.into(),
        Repr::Binary => "out.byte_string(value.as_bytes());".into(),
        Repr::Bitstring => "let bits = value.bit_view();
            out.segments((0..bits.bits).step_by(8).map(|start| {
                let width = (bits.bits - start).min(8);
                (bits.chunk(start, width), width)
            }), bits.bits.div_ceil(8));".into(),
        Repr::BinaryList => list(Type::Binary, representation),
        Repr::Shape(id) => match representation.shapes.get(ty).expect("initialized shape") {
            Shape::Tuple(fields) => tuple(fields, representation.shapes),
            Shape::ActorPid | Shape::ActorReference => "out.text.push_str(&value.to_string());".into(),
            Shape::RawFile { binary } => {
                let owner = if representation.actor_context {
                    "&owner.to_string()"
                } else {
                    "\"#PID<0.0.0>\""
                };
                format!(
                    "let (owner, id, read_ahead) = value.inspection_identity(); out.raw_file_descriptor({binary}, {owner}, id, read_ahead);"
                )
            }
            Shape::Closure { .. } | Shape::Function { remote: false, .. } => {
                // Use the same native description as an anonymous enumerable.
                // Captures can contain private data or the closure itself.
                let arity = representation.shapes.function_arity(ty).expect("local function");
                format!("out.text.push_str(\"#Function<{arity}>\");")
            }
            Shape::Function { remote: true, .. } => {
                let text = representation.shapes.function_inspection(ty).expect("external capture inspection");
                format!("out.text.push_str({text:?});")
            }
            Shape::Struct { fields, .. }
                if let Some([source, options]) = representation.shapes.regex_inspection_fields(ty) =>
            {
                regex(source, options, fields[options].1, representation)
            }
            Shape::Struct { .. }
                if let Some([year, month, day]) = representation.shapes.iso_date_inspection_fields(ty) =>
            {
                let sigil = iso_year_fits_sigil(year, representation.bigint);
                format!("out.iso_date(&value.{year}, &value.{month}, &value.{day}, {sigil});")
            }
            Shape::Struct { .. }
                if let Some(fields) = representation.shapes.iso_time_inspection_fields(ty) =>
            {
                let time = iso_time_components(fields, representation.bigint);
                format!("out.iso_time({time});")
            }
            Shape::Struct { .. }
                if let Some(([year, month, day], fields)) = representation.shapes.iso_naive_datetime_inspection_fields(ty) =>
            {
                let sigil = iso_year_fits_sigil(year, representation.bigint);
                let time = iso_time_components(fields, representation.bigint);
                format!(
                    "out.iso_naive_datetime([&value.{year}, &value.{month}, &value.{day}], {time}, {sigil});"
                )
            }
            Shape::Struct { .. }
                if let Some(([year, month, day], fields, [zone, abbreviation, utc, standard])) =
                    representation.shapes.iso_datetime_inspection_fields(ty) =>
            {
                let sigil = iso_year_fits_sigil(year, representation.bigint);
                let time = iso_time_components(fields, representation.bigint);
                let offsets = iso_integer_values(&format!("&value.{utc}, &value.{standard}"), representation.bigint);
                format!(
                    "let [utc, standard] = {offsets}; out.iso_datetime([&value.{year}, &value.{month}, &value.{day}], \
                    {time}, {sigil}, value.{zone}.as_bytes(), value.{abbreviation}.as_bytes(), utc + standard);"
                )
            }
            Shape::Struct { module, .. } if module == "Elixir.Range" => {
                let compare = scalar_order(Comparison::LessEqual, Type::Integer, Type::Integer, representation);
                let one = if representation.bigint { "Integer::Small(1)" } else { "1" };
                format!(r#"inspect_integer(out, &value.0);
                    out.text.push_str("..");
                    inspect_integer(out, &value.1);
                    let _left = &value.0;
                    let _right = &value.1;
                    if value.2 != {one} || ({compare}).is_gt() {{
                        out.text.push_str("//");
                        inspect_integer(out, &value.2);
                    }}"#)
            }
            Shape::Struct { fields, .. } if let Some(order) = representation.shapes.version_inspection_fields(ty) => {
                version(fields, order, representation)
            }
            Shape::Struct { .. } if let Some(source) = representation.shapes.version_requirement_source(ty) => {
                format!("out.version_requirement(value.{source}.as_bytes());")
            }
            Shape::Struct { module, fields, declaration_order } => {
                let inspection = representation.shapes.struct_inspection(module).expect("analyzed default inspection");
                let fields = declaration_order.iter().filter_map(|&index| {
                    let (field, ty) = &fields[index];
                    (field != "__exception__").then(|| (index, inspection.labels[field].as_str(), *ty))
                });
                struct_fields(&inspection.name, fields, "", representation.shapes)
            }
            Shape::Union(members) => {
                let mut body = String::from("match value { ");
                for (index, member) in members.iter().enumerate() {
                    let nested = function(representation.shapes.repr(*member));
                    write!(body, "Shape{id}::V{index}(item) => {nested}(out, item), ").unwrap();
                }
                body.push('}');
                body
            }
            Shape::List(Some(element)) | Shape::ListPrefix { element, .. } => {
                list(*element, representation)
            }
            Shape::List(None) => r#"out.colored_text("[]", InspectColor::List);"#.into(),
            Shape::Map(None, _) => r#"out.colored_text("%{", InspectColor::Map); out.colored_text("}", InspectColor::Map);"#.into(),
            Shape::Map(Some((key, item)), _) => map(*key, *item, representation),
            Shape::ImproperCons { .. } => {
                let (heads, tail) = representation.shapes.cons_prefix(ty);
                let tail_fn = function(representation.shapes.repr(tail));
                let tail_access = ".1".repeat(heads.len());
                let head_count = heads.len();
                let mut ascii_arms = String::new();
                let mut display_arms = String::new();
                for (index, head) in heads.into_iter().enumerate() {
                    let access = format!("&value{}.0", ".1".repeat(index));
                    let ascii = char_code(head, &format!("({access})"), representation)
                        .unwrap_or_else(|| "None".into());
                    let nested = function(representation.shapes.repr(head));
                    write!(ascii_arms, "{index} => {ascii}, ").unwrap();
                    write!(display_arms, "{index} => {nested}(out, {access}), ").unwrap();
                }
                let mut body = format!(r#"if out.printable_limit <= {head_count}
                    && out.list_text(0..{head_count}, {}, |index| match index {{
                        {ascii_arms} _ => unreachable!("cons cell index"),
                    }}) {{ return; }}
                    out.cons({head_count}, |out, index| match index {{ {display_arms}"#,
                    head_count + 1);

                write!(body, r#"_ => unreachable!("cons cell index"), }}, |out| {tail_fn}(out, &value{tail_access}));"#).unwrap();
                body
            }
            Shape::RecursiveList(element) => {
                let nested = function(representation.shapes.repr(*element));
                let current = function(representation.shapes.repr(ty));
                let ascii = if let Some(code) = char_code(*element, "leaf", representation) {
                    format!("match item {{ RecursiveItem::Leaf(leaf) => {code}, RecursiveItem::Branch(_) => None }}")
                } else {
                    "None".into()
                };
                let mut body = list_text(&ascii);
                write!(body, "out.sequence(\"[\", \"]\", SectionStyle::List, value.iter(), |out, item| match item {{
                    RecursiveItem::Leaf(leaf) => {nested}(out, leaf),
                    RecursiveItem::Branch(list) => {current}(out, list),
                }});").unwrap();
                body
            }
            Shape::ImproperList { item, terminal } => {
                let ascii = char_code(*item, "item", representation).unwrap_or_else(|| "None".into());
                let code = unread::or_wildcard("item", &ascii);
                let item = function(representation.shapes.repr(*item));
                let terminal = function(representation.shapes.repr(*terminal));
                format!(r#"let heads = value.0.len();
                    if out.printable_limit <= heads
                        && out.list_text(value.0.iter(), heads.saturating_add(1), |{code}| {ascii}) {{ return; }}
                    let mut _items = value.0.iter();
                    out.cons(heads, |out, _| {item}(out, _items.next().expect("cons cell index")), |out| {terminal}(out, &value.1));"#)
            }
            _ => unreachable!("analysis admitted a supported inspection layout"),
        },
    }
}

fn map(key: Type, item: Type, representation: Representation<'_>) -> String {
    let order = super::case::map_key_order(key, key, representation);
    let key_fn = function(representation.shapes.repr(key));
    let value_fn = function(representation.shapes.repr(item));
    let pair = format!(
        "{key_fn}(out, key); out.colored_text(\" => \", InspectColor::Map); {value_fn}(out, value);"
    );
    let (keyword, render) = if representation
        .shapes
        .alternatives(&key)
        .iter()
        .any(|member| member.is_atom())
    {
        let atom = representation.project_operand("key", key, Type::ATOM);
        (
            format!(
                "let keywords = entries.iter().all(|(key, _)| ({atom}).is_some_and(|atom| !atom.starts_with(\"Elixir.\")));"
            ),
            format!(
                "if keywords {{ out.keyword(({atom}).expect(\"keyword atom\")); {value_fn}(out, value); }} else {{ {pair} }}"
            ),
        )
    } else {
        (String::new(), pair)
    };
    format!(
        "let mut entries: Vec<_> = value.iter().collect(); if out.sort_maps {{ entries.sort_unstable_by(|(_left, _), (_right, _)| {order}); }} {keyword} out.sequence(\"%{{\", \"}}\", SectionStyle::Strict, entries.into_iter(), |out, (key, value)| {{ {render} }});"
    )
}

fn tuple(fields: &[Type], shapes: &Shapes) -> String {
    let out = if fields.is_empty() { "_" } else { "out" };
    let mut body = format!(
        "out.sequence(\"{{\", \"}}\", SectionStyle::Flexible, 0..{}, |{out}, index| match index {{ ",
        fields.len()
    );
    for (index, &ty) in fields.iter().enumerate() {
        let nested = function(shapes.repr(ty));
        write!(body, "{index} => {nested}(out, &value.{index}), ").unwrap();
    }
    body.push_str("_ => unreachable!(\"tuple field index\"), });");
    body
}

/// Writes the list as text if `ascii` gives a character for each item.
fn list_text(ascii: &str) -> String {
    let item = if ascii == "None" { "_" } else { "item" };
    format!("if out.list_text(value.iter(), value.len(), |{item}| {ascii}) {{ return; }} ")
}

fn list(element: Type, representation: Representation<'_>) -> String {
    let ascii = char_code(element, "item", representation).unwrap_or_else(|| "None".into());
    let mut body = list_text(&ascii);
    if let Some(test) = keyword_item(element, representation.shapes, false) {
        let render =
            keyword_item(element, representation.shapes, true).expect("same keyword shape");
        write!(
            body,
            r#"if value.iter().all(|item| {test}) {{
            out.sequence("[", "]", SectionStyle::Keywords, value.iter(), |out, item| {{ {render} }});
            return;
        }} "#
        )
        .unwrap();
    }
    let nested = function(representation.shapes.repr(element));
    write!(
        body,
        "out.sequence(\"[\", \"]\", SectionStyle::List, value.iter(), {nested});"
    )
    .unwrap();
    body
}

fn char_code(ty: Type, name: &str, representation: Representation<'_>) -> Option<String> {
    if ty.is_integer() {
        return Some(if representation.bigint {
            let mut name = name.to_owned();
            super::case::ungroup(&mut name, 0);
            format!(
                "match {name} {{ Integer::Small(value) => u32::try_from(*value).ok().and_then(char::from_u32), Integer::Big(_) => None }}"
            )
        } else {
            format!("u32::try_from(*{name}).ok().and_then(char::from_u32)")
        });
    }
    let (Repr::Shape(id), Some(Shape::Union(members))) = representation.shapes.layout(ty) else {
        return None;
    };
    let integer = members.iter().position(|ty| ty.is_integer())?;
    let conversion =
        char_code(Type::Integer, "number", representation).expect("integer conversion");
    Some(format!(
        "match {name} {{ Shape{id}::V{integer}(number) => {conversion}, _ => None }}"
    ))
}

pub(super) fn keyword_item(ty: Type, shapes: &Shapes, render: bool) -> Option<String> {
    match shapes.get(ty) {
        Some(Shape::Tuple(fields)) if let [Type::Atom(_), value] = fields.as_slice() => {
            Some(if render {
                let nested = function(shapes.repr(*value));
                format!("out.keyword(item.0); {nested}(out, &item.1);")
            } else {
                "!item.0.starts_with(\"Elixir.\")".into()
            })
        }
        // A pair whose key may be an atom or another term, such as a
        // proplist, is a keyword item when its key is an atom.
        Some(Shape::Tuple(fields))
            if let [key, value] = fields.as_slice()
                && let Repr::Shape(id) = shapes.repr(*key)
                && let Some(Shape::Union(keys)) = shapes.get(*key)
                && let Some(index) = keys.iter().position(|&key| key.is_atom()) =>
        {
            Some(if render {
                let nested = function(shapes.repr(*value));
                format!(
                    "match &item.0 {{ Shape{id}::V{index}(key) => {{ out.keyword(key); {nested}(out, &item.1); }} _ => unreachable!(\"keyword item was checked\"), }}"
                )
            } else {
                format!(
                    "matches!(&item.0, Shape{id}::V{index}(key) if !key.starts_with(\"Elixir.\"))"
                )
            })
        }
        Some(Shape::Union(members)) => {
            let Repr::Shape(id) = shapes.repr(ty) else {
                unreachable!()
            };
            let mut arms = String::new();
            let mut covered = 0;
            for (index, &member) in members.iter().enumerate() {
                if let Some(body) = keyword_item(member, shapes, render) {
                    write!(arms, "Shape{id}::V{index}(item) => {{ {body} }}, ").unwrap();
                    covered += 1;
                }
            }
            if arms.is_empty() {
                return None;
            }
            let other = match render {
                _ if covered == members.len() => "",
                true => "_ => unreachable!(\"keyword item was checked\")",
                false => "_ => false",
            };
            Some(format!("match item {{ {arms} {other} }}"))
        }
        _ => None,
    }
}
