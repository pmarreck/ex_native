use super::{Mapping, Representation, expression, scalar_order};
use crate::analysis::{ExprKind, FunctionId, InspectionDocumentLayout, Program, Type};
use crate::compare::Comparison;
use crate::shapes::{Repr, Shape, Shapes};
use std::collections::BTreeMap;
use std::fmt::Write as _;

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
    rust.push_str(include_str!("../runtime/value_inspect.rs"));
    let shapes = representation.shapes;
    let mut layouts = BTreeMap::new();
    let mut custom_layouts = BTreeMap::<_, BTreeMap<_, _>>::new();
    for entry in program.functions.values() {
        entry.body.walk(&mut |expression| {
            if let ExprKind::InspectValue {
                value,
                sorted_maps,
                custom,
                ..
            } = &expression.kind
            {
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
                    shapes.inspect_layouts(value.ty, &mut layouts, *sorted_maps, &mut |ty| {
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
            write!(rust, "fn {name}(out: &mut ValueInspection, value: &{rust_type}) {{ (|| -> Result<(), RuntimeError> {{ match out.custom_site {{ ").unwrap();
            for (site, call) in dispatch {
                write!(rust, "Some({site}) => {{ let document = &(").unwrap();
                if let ExprKind::FlattenInspectionDocument { value, layout, .. } = &call.kind {
                    expression(value, indices, rust, line, mappings, representation);
                    rust.push_str("); ");
                    append_document(rust, layout, "out.text");
                } else {
                    expression(call, indices, rust, line, mappings, representation);
                    rust.push_str("); out.text.extend_from_slice(document.as_bytes()); ");
                }
                rust.push_str("}, ");
            }
            rust.push_str("_ => unreachable!(\"analyzed inspection dispatch\"), }; Ok(()) })().expect(\"verified inspection document\"); }\n");
        } else {
            let body = render(ty, representation, explicit_radix);
            writeln!(
                rust,
                "fn {name}(out: &mut ValueInspection, value: &{rust_type}) {{ {body} }}"
            )
            .unwrap();
        }
    }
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
                write!(rust, "Shape{id}::V{index}(document) => {{ ").unwrap();
                append_document(rust, member, output);
                rust.push_str("}, ");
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
            Shape::Map(Some((key, item)), _) => sorted_map(*key, *item, representation),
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
                let mut body = format!("if out.list_text(value.iter(), value.len(), |item| {ascii}) {{ return; }} ");
                write!(body, "out.sequence(\"[\", \"]\", SectionStyle::List, value.iter(), |out, item| match item {{
                    RecursiveItem::Leaf(leaf) => {nested}(out, leaf),
                    RecursiveItem::Branch(list) => {current}(out, list),
                }});").unwrap();
                body
            }
            Shape::ImproperList { item, terminal } => {
                let ascii = char_code(*item, "item", representation).unwrap_or_else(|| "None".into());
                let item = function(representation.shapes.repr(*item));
                let terminal = function(representation.shapes.repr(*terminal));
                format!(r#"let heads = value.0.len();
                    if out.printable_limit <= heads
                        && out.list_text(value.0.iter(), heads.saturating_add(1), |item| {ascii}) {{ return; }}
                    let mut _items = value.0.iter();
                    out.cons(heads, |out, _| {item}(out, _items.next().expect("cons cell index")), |out| {terminal}(out, &value.1));"#)
            }
            _ => unreachable!("analysis admitted a supported inspection layout"),
        },
    }
}

fn struct_fields<'a>(
    name: &str,
    fields: impl Iterator<Item = (usize, &'a str, Type)>,
    filter: &str,
    shapes: &Shapes,
) -> String {
    let open = format!("%{name}{{");
    let mut arms = String::new();
    let mut field_count = 0;
    for (index, label, ty) in fields {
        let nested = function(shapes.repr(ty));
        write!(arms, "{field_count} => {{ out.colored_text({label:?}, InspectColor::Atom); out.text.push(b' '); {nested}(out, &value.{index}); }}, ").unwrap();
        field_count += 1;
    }
    let indices = if filter.is_empty() {
        format!("0..{field_count}")
    } else {
        format!("(0..{field_count}){filter}")
    };
    format!(
        r#"out.sequence({open:?}, "}}", SectionStyle::Strict, {indices}, |out, index| match index {{ {arms} _ => unreachable!("struct field index"), }});"#
    )
}

fn version(
    fields: &[(String, Type)],
    order: [usize; 5],
    representation: Representation<'_>,
) -> String {
    let [_, _, _, pre, build] = order;
    let pre_present = if representation.shapes.is_empty_list(fields[pre].1) {
        "false".to_owned()
    } else {
        format!("value.{pre}.len() != 0")
    };
    let build_type = fields[build].1;
    let build_present = if representation
        .shapes
        .alternatives(&build_type)
        .iter()
        .any(|member| member.is_atom())
    {
        let atom =
            representation.project_operand(&format!("&value.{build}"), build_type, Type::ATOM);
        format!("!({atom}).is_some_and(|atom| *atom == \"nil\")")
    } else {
        "true".to_owned()
    };
    let filter = format!(
        ".filter(|index| match *index {{ 3 => {pre_present}, 4 => {build_present}, _ => true }})"
    );
    let fields = order
        .into_iter()
        .zip(["major:", "minor:", "patch:", "pre:", "build:"])
        .map(|(index, label)| (index, label, fields[index].1));
    struct_fields("Version", fields, &filter, representation.shapes)
}

fn iso_year_fits_sigil(year: usize, bigint: bool) -> String {
    if bigint {
        format!("matches!(&value.{year}, Integer::Small(-9999..=9999))")
    } else {
        format!("(-9999..=9999).contains(&value.{year})")
    }
}

fn iso_time_components([hour, minute, second, microsecond]: [usize; 4], bigint: bool) -> String {
    iso_integer_values(
        &format!(
            "&value.{hour}, &value.{minute}, &value.{second}, &value.{microsecond}.0, &value.{microsecond}.1"
        ),
        bigint,
    )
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

fn regex(
    source: usize,
    options: usize,
    options_ty: Type,
    representation: Representation<'_>,
) -> String {
    let opts = representation
        .shapes
        .list_element(options_ty)
        .expect("regex options list");
    let modifiers = match opts {
        Some(ty) => {
            let option = regex_option(ty, "_option", representation);
            format!("regex_modifiers(value.{options}.iter().map(|_option| {option}))")
        }
        None => "Some(String::new())".into(),
    };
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

fn sorted_map(key: Type, item: Type, representation: Representation<'_>) -> String {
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
        "let mut entries: Vec<_> = value.iter().collect(); entries.sort_unstable_by(|(_left, _), (_right, _)| {order}); {keyword} out.sequence(\"%{{\", \"}}\", SectionStyle::Strict, entries.into_iter(), |out, (key, value)| {{ {render} }});"
    )
}

fn tuple(fields: &[Type], shapes: &Shapes) -> String {
    let mut body = format!(
        "out.sequence(\"{{\", \"}}\", SectionStyle::Flexible, 0..{}, |out, index| match index {{ ",
        fields.len()
    );
    for (index, &ty) in fields.iter().enumerate() {
        let nested = function(shapes.repr(ty));
        write!(body, "{index} => {nested}(out, &value.{index}), ").unwrap();
    }
    body.push_str("_ => unreachable!(\"tuple field index\"), });");
    body
}

fn list(element: Type, representation: Representation<'_>) -> String {
    let ascii = char_code(element, "item", representation).unwrap_or_else(|| "None".into());
    let mut body =
        format!("if out.list_text(value.iter(), value.len(), |item| {ascii}) {{ return; }} ");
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
            for (index, &member) in members.iter().enumerate() {
                if let Some(body) = keyword_item(member, shapes, render) {
                    write!(arms, "Shape{id}::V{index}(item) => {{ {body} }}, ").unwrap();
                }
            }
            if arms.is_empty() {
                return None;
            }
            let other = if render {
                "unreachable!(\"keyword item was checked\")"
            } else {
                "false"
            };
            Some(format!("match item {{ {arms} _ => {other} }}"))
        }
        _ => None,
    }
}
