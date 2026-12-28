use super::{Representation, default_value, scalar_order};
use crate::analysis::Type;
use crate::compare::Comparison;
use crate::shapes::Repr;
use crate::shapes::Shape;
use crate::wire::StructInspection;
use std::fmt::Write as _;

mod library;
pub(super) use library::prints_library_struct;

/// The text of a value in a message, on one line.
pub(super) fn value_text(value: &str, ty: Type, representation: Representation<'_>) -> String {
    let text = marked_text(value, ty, representation);
    let shape = matches!(representation.shapes.repr(ty), Repr::Shape(_));
    if shape && !representation.message_inspections.is_empty() {
        format!("plain_text(&{text})")
    } else {
        text
    }
}

/// The text of a value that `message_term` lays out over several lines.
pub(super) fn term_text(value: &str, ty: Type, representation: Representation<'_>) -> String {
    representation.lays_out_terms.set(true);
    marked_text(value, ty, representation)
}

/// The text of a value, with marks around what the program's own inspectors
/// wrote.
// A value layout may appear at many failure sites and along many paths
// through a union. Expand its diagnostic code once, even for recursive
// maps. Scalars stay inline.
fn marked_text(value: &str, ty: Type, representation: Representation<'_>) -> String {
    if representation
        .shapes
        .recursive_source_stack_body(ty)
        .is_some()
    {
        return format!("inspect_recursive_source_stack({value})");
    }
    if representation
        .shapes
        .recursive_actor_exit_body(ty)
        .is_some()
    {
        return format!("inspect_recursive_exit({value})");
    }
    if let Repr::Shape(id) = representation.shapes.repr(ty) {
        representation.diagnostic_shapes.borrow_mut().insert(id);
        return format!("inspect_diagnostic_{id}({value})");
    }
    render(value, ty, representation)
}

pub(super) fn declaration(id: usize, representation: Representation<'_>) -> String {
    let ty = representation.shapes.witness(id);
    let body = representation.shapes.recursive_map_body(ty).unwrap_or(ty);
    let text = render("_value", body, representation);
    format!("fn inspect_diagnostic_{id}(_value: &Shape{id}) -> String {{ {text} }}\n")
}

fn render(value: &str, ty: Type, representation: Representation<'_>) -> String {
    match representation.shapes.repr(ty) {
        Repr::Atom => format!("inspect_atom(*({value}))"),
        Repr::Integer => format!("({value}).to_string()"),
        Repr::Float => format!("float_message(f64::from_bits(({value}).0))"),
        Repr::Bitstring => format!("({value}).bit_view().inspect_segments()"),
        Repr::Binary => {
            let bytes = if representation.owned_binary {
                format!("({value}).as_bytes()")
            } else {
                format!("*({value})")
            };
            format!("inspect_binary({bytes})")
        }
        Repr::Shape(id) => match representation.shapes.get(ty).expect("interned case type") {
            Shape::Union(members) => {
                let mut text = format!("match {value} {{ ");
                for (index, ty) in members.iter().enumerate() {
                    let text_for_type = marked_text("_member", *ty, representation);
                    write!(text, "Shape{id}::V{index}(_member) => {text_for_type}, ").unwrap();
                }
                text.push('}');
                text
            }
            Shape::Tuple(fields) => {
                let fields: Vec<_> = fields
                    .iter()
                    .enumerate()
                    .map(|(index, ty)| {
                        marked_text(&format!("&({value}).{index}"), *ty, representation)
                    })
                    .collect();
                format!("inspect_sequence(\"{{\", \"}}\", [{}])", fields.join(", "))
            }
            Shape::List(Some(element)) => list_text(value, *element, representation),
            Shape::ListPrefix { element, .. } => list_text(value, *element, representation),
            Shape::List(None) => "\"[]\".to_owned()".into(),
            Shape::ImproperCons { .. } => {
                let (heads, tail) = representation.shapes.cons_prefix(ty);
                let tail_ref = format!("&({value}){}", ".1".repeat(heads.len()));
                let tail = marked_text(&tail_ref, tail, representation);
                let fields = heads
                    .iter()
                    .enumerate()
                    .map(|(index, &head)| {
                        let field = format!("&({value}){}.0", ".1".repeat(index));
                        marked_text(&field, head, representation)
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(r#"format!("[{{}} | {{}}]", [{fields}].join(", "), {tail})"#)
            }
            Shape::RecursiveList(leaf) => {
                let leaf = marked_text("_leaf", *leaf, representation);
                format!("inspect_recursive_list({value}, &|_leaf| {leaf})")
            }
            Shape::ImproperList { item, terminal } => {
                let head = marked_text("_head", *item, representation);
                let terminal = marked_text(&format!("&({value}).1"), *terminal, representation);
                format!(
                    r#"format!("[{{}} | {{}}]", ({value}).0.iter().map(|_head| {head}).collect::<Vec<_>>().join(", "), {terminal})"#
                )
            }
            Shape::Map(Some((key, item)), _) => map_text(value, *key, *item, representation),
            Shape::Map(None, _) => "\"%{}\".to_owned()".into(),
            // Its own inspector decides which fields may be shown.
            Shape::Struct { .. } if representation.message_inspections.contains_key(&id) => {
                format!("inspect_own_{id}({value})")
            }
            // A message that cannot call the inspector shows no field.
            Shape::Struct { module, .. } if representation.shapes.has_own_inspection(module) => {
                let name = module.strip_prefix("Elixir.").unwrap_or(module);
                format!("{:?}.to_owned()", format!("#{name}<...>"))
            }
            Shape::Struct { .. } if let Some(text) = library::text(value, ty, representation) => {
                text
            }
            Shape::Struct {
                module,
                fields,
                declaration_order,
            } if let Some(inspection) = representation
                .shapes
                .struct_inspection(module)
                .filter(|inspection| inspection.derived.is_some()) =>
            {
                derived_text(value, inspection, fields, declaration_order, representation)
            }
            Shape::Struct { module, fields, .. }
                if module == "Elixir.Range" && fields.iter().all(|(_, ty)| ty.is_integer()) =>
            {
                range_text(value, representation)
            }
            Shape::Struct {
                module,
                fields,
                declaration_order,
            } => struct_text(value, module, fields, declaration_order, representation),
            Shape::Function { .. }
                if let Some(text) = representation.shapes.function_inspection(ty) =>
            {
                format!("{text:?}.to_owned()")
            }
            Shape::Function {
                id, remote: true, ..
            } => {
                format!("{:?}.to_owned()", format!("&{id}"))
            }
            // Without the numbers and the place that depend on Elixir's
            // compiler, as inspect/1 shows them here.
            Shape::Closure { .. } | Shape::Function { .. } => {
                let arity = representation.shapes.function_arity(ty);
                let arity = arity.expect("local function");
                format!("\"#Function<{arity}>\".to_owned()")
            }
            Shape::StreamIterate { .. }
            | Shape::StreamUnfold { .. }
            | Shape::StreamResource { .. } => "\"#Function<2>\".to_owned()".into(),
            Shape::RegexProgram => "\"#ExNative.RegexProgram<opaque>\".to_owned()".into(),
            Shape::BinaryPatternReference => "\"<binary pattern reference>\".to_owned()".into(),
            Shape::ActorPid => "\"<local PID>\".to_owned()".into(),
            Shape::TcpSocket => "\"<local TCP socket>\".to_owned()".into(),
            Shape::RawFile { .. } => "\"<local raw file descriptor>\".to_owned()".into(),
            Shape::UdpSocket => "\"<local UDP socket>\".to_owned()".into(),
            Shape::ForeignHandle(_) => "\"<scoped C handle>\".to_owned()".into(),
            Shape::ActorReference => "\"<local reference>\".to_owned()".into(),
        },
        Repr::BinaryList => list_text(value, Type::Binary, representation),
    }
}

/// `%Name{...}` with every field.
fn struct_text(
    value: &str,
    module: &str,
    fields: &[(String, Type)],
    order: &[usize],
    representation: Representation<'_>,
) -> String {
    let fields: Vec<_> = order
        .iter()
        .filter(|&&index| fields[index].0 != "__exception__")
        .map(|&index| {
            let (field, ty) = &fields[index];
            let text = marked_text(&format!("&({value}).{index}"), *ty, representation);
            format!("format!(\"{{}}: {{}}\", atom_key({field:?}), {text})")
        })
        .collect();
    format!(
        "format!(\"%{{}}{{}}\", inspect_atom({module:?}), inspect_sequence(\"{{\", \"}}\", [{}]))",
        fields.join(", ")
    )
}

/// The fields that a derived Inspect shows.
fn derived_text(
    value: &str,
    inspection: &StructInspection,
    fields: &[(String, Type)],
    order: &[usize],
    representation: Representation<'_>,
) -> String {
    let shown = order.iter().filter_map(|&index| {
        let (field, ty) = &fields[index];
        if !inspection.shows(field) {
            return None;
        }
        let place = format!("&({value}).{index}");
        let text = marked_text(&place, *ty, representation);
        let text = format!(
            "format!(\"{{}} {{}}\", {:?}, {text})",
            inspection.labels[field]
        );
        let default = inspection.optional(field).map_or_else(
            || "false".into(),
            |default| default_value::equals(&place, *ty, default, representation),
        );
        Some(if default == "false" {
            format!("Some({text})")
        } else {
            format!("(!({default})).then(|| {text})")
        })
    });
    let rest = inspection
        .is_partial()
        .then(|| "Some(\"...\".to_owned())".to_owned());
    let (open, close) = inspection.delimiters();
    let fields = shown.chain(rest).collect::<Vec<_>>().join(", ");
    format!(
        "inspect_sequence({open:?}, {close:?}, Vec::<Option<String>>::from([{fields}]).into_iter().flatten())"
    )
}

/// `first..last`, with the step if a reader could not tell it.
fn range_text(value: &str, representation: Representation<'_>) -> String {
    let order = scalar_order(
        Comparison::LessEqual,
        Type::Integer,
        Type::Integer,
        representation,
    );
    let one = if representation.bigint {
        "Integer::Small(1)"
    } else {
        "1"
    };
    format!(
        "{{ let (_left, _right, _step) = (&({value}).0, &({value}).1, &({value}).2); \
         let _plain = *_step == {one} && ({order}).is_le(); \
         if _plain {{ format!(\"{{_left}}..{{_right}}\") }} else {{ format!(\"{{_left}}..{{_right}}//{{_step}}\") }} }}"
    )
}

fn list_text(value: &str, element: Type, representation: Representation<'_>) -> String {
    let items = format!("({value}).iter()");
    let list = items_text(&items, element, representation);
    if !element.is_integer() {
        return list;
    }
    let ascii = if representation.bigint {
        "match _item { Integer::Small(value) => u8::try_from(*value).ok(), Integer::Big(_) => None }"
    } else {
        "u8::try_from(*_item).ok()"
    };
    format!("inspect_charlist({items}.map(|_item| {ascii})).unwrap_or_else(|| {list})")
}

/// The items of an iterator as a list or a keyword list.
fn items_text(items: &str, element: Type, representation: Representation<'_>) -> String {
    let item = marked_text("_item", element, representation);
    let list = format!("inspect_sequence(\"[\", \"]\", {items}.map(|_item| {item}))");
    if let Some(keyword) = keyword_item_text("_item", element, representation) {
        // Inspect.List shows a list as a keyword list when every item is a
        // pair whose key is an atom other than an alias.
        return format!(
            "match {items}.map(|_item| {keyword}).collect::<Option<Vec<String>>>() {{ Some(_items) => inspect_sequence(\"[\", \"]\", _items), None => {list} }}"
        );
    }
    list
}

/// `Option<String>`: a list item shown as `key: value`, when it is a pair
/// whose first element is an atom that does not start with `Elixir.`.
fn keyword_item_text(value: &str, ty: Type, representation: Representation<'_>) -> Option<String> {
    match representation.shapes.get(ty)? {
        Shape::Tuple(fields) if fields.len() == 2 => {
            let key = match representation.shapes.layout(fields[0]) {
                (Repr::Atom, _) => format!("Some(*(&({value}).0))"),
                (Repr::Shape(id), Some(Shape::Union(members)))
                    if members.iter().any(|member| member.is_atom()) =>
                {
                    let index = members.iter().position(|&member| member.is_atom())?;
                    format!(
                        "match &({value}).0 {{ Shape{id}::V{index}(_key) => Some(*_key), _ => None }}"
                    )
                }
                _ => return None,
            };
            let item = marked_text(&format!("&({value}).1"), fields[1], representation);
            Some(format!(
                "({key}).and_then(keyword_label).map(|_key| format!(\"{{}}: {{}}\", atom_key(_key), {item}))"
            ))
        }
        Shape::Union(members) => {
            let Repr::Shape(id) = representation.shapes.repr(ty) else {
                return None;
            };
            let arms: Vec<_> = members
                .iter()
                .enumerate()
                .map(|(index, &member)| {
                    let text = keyword_item_text("_member", member, representation)
                        .unwrap_or_else(|| "None".into());
                    format!("Shape{id}::V{index}(_member) => {text}, ")
                })
                .collect();
            arms.iter()
                .any(|arm| !arm.ends_with("=> None, "))
                .then(|| format!("match {value} {{ {} }}", arms.concat()))
        }
        _ => None,
    }
}

fn map_text(value: &str, key: Type, item: Type, representation: Representation<'_>) -> String {
    let label = match representation.shapes.layout(key) {
        (Repr::Atom, _) => "keyword_label(*_key)".into(),
        (Repr::Shape(id), Some(Shape::Union(members))) => members
            .iter().position(|ty| ty.is_atom())
            .map_or_else(|| "None".into(), |member| {
                format!("match _key {{ Shape{id}::V{member}(atom) => keyword_label(*atom), _ => None }}")
            }),
        _ => "None".into(),
    };
    let key = marked_text("_key", key, representation);
    let item = marked_text("_item", item, representation);
    format!("inspect_map(({value}).iter(), |_key| {label}, |_key| {key}, |_item| {item})")
}

// Exception.normalize/3 distinguishes a field access from other invalid
// receivers, including when a field itself is an anonymous function.
pub(super) fn module_field(
    value: &str,
    ty: Type,
    function: &str,
    shapes: &crate::shapes::Shapes,
) -> String {
    let callable = |value: &str, ty: Type| match shapes.layout(ty) {
        (Repr::Shape(id), Some(Shape::Union(members))) => {
            let arms: Vec<_> = members
                .iter()
                .enumerate()
                .filter(|(_, member)| shapes.function_arity(**member).is_some())
                .map(|(n, _)| format!("Shape{id}::V{n}(_)"))
                .collect();
            if arms.is_empty() {
                "false".into()
            } else {
                format!("matches!({value}, {})", arms.join(" | "))
            }
        }
        _ => shapes.function_arity(ty).is_some().to_string(),
    };
    match shapes.layout(ty) {
        (Repr::Shape(id), Some(Shape::Union(members))) => {
            let mut result = format!("match {value} {{ ");
            for (n, member) in members.iter().enumerate() {
                let field = module_field("_member", *member, function, shapes);
                write!(result, "Shape{id}::V{n}(_member) => {field}, ").unwrap();
            }
            result.push('}');
            result
        }
        (_, Some(Shape::Struct { fields, .. })) => {
            if function == "__struct__" {
                return "Some(false)".into();
            }
            fields
                .iter()
                .enumerate()
                .find(|(_, (key, _))| key == function)
                .map(|(index, (_, field))| {
                    format!("Some({})", callable(&format!("&({value}).{index}"), *field))
                })
                .unwrap_or_else(|| "None".into())
        }
        (_, Some(Shape::Map(Some((key, item)), _))) => {
            let test = match shapes.layout(*key) {
                (Repr::Atom, _) => format!("*_key == {function:?}"),
                (Repr::Shape(id), Some(Shape::Union(keys))) => {
                    let Some(n) = keys.iter().position(|k| k.is_atom()) else {
                        return "None".into();
                    };
                    format!("matches!(_key, Shape{id}::V{n}(atom) if *atom == {function:?})")
                }
                _ => return "None".into(),
            };
            let check = callable("_item", *item);
            format!("({value}).iter().find_map(|(_key, _item)| ({test}).then(|| {check}))")
        }
        _ => "None".into(),
    }
}
