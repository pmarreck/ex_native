use super::{DecodePacketCall, FunctionId, HttpLineTypes, HttpTypes, Mapping, PacketType};
use super::{Representation, Shape, Type, TypedExpr, UriTypes};
use super::{expression, inet, list_element, located_bif_error, references};
use crate::emit::owned;
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// The packet type as the runtime names it.
pub(super) fn framing(packet: PacketType) -> String {
    let name = match packet {
        PacketType::Raw => "Raw".into(),
        PacketType::Length(width) => format!("Length({width})"),
        PacketType::Line => "Line".into(),
        PacketType::Http { part, .. } => format!("Http{part:?}"),
        PacketType::Unknown => "Unknown".into(),
    };
    format!("decode_packet_runtime::Framing::{name}")
}

pub(super) fn emit<'a>(
    call_expression: &'a TypedExpr,
    call: &'a DecodePacketCall,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let shapes = representation.shapes;
    rust.push_str("{ ");
    for (index, argument) in call.args.iter().enumerate() {
        write!(rust, "let _packet_arg{index} = ").unwrap();
        expression(argument, indices, rust, line, mappings, representation);
        rust.push_str("; ");
    }
    let framing = framing(call.packet);
    let options = options("&_packet_arg2", call.args[2].ty, representation);
    let data = data("&_packet_arg1", call.args[1].ty, representation);
    let error = located_bif_error(
        call_expression,
        "decode_packet",
        "RuntimeError::ComputedBifArgument(_details)".into(),
        call.actor_arguments,
        |arguments| {
            let element = list_element(arguments, shapes).expect("BIF arguments have an element");
            let values = call.args.iter().enumerate().map(|(index, argument)| {
                let value = owned(&format!("_packet_arg{index}"), argument.ty, representation);
                shapes.convert(&value, argument.ty, element)
            });
            values.collect::<Vec<_>>().join(", ")
        },
        representation,
    );
    let result = call_expression.ty;
    let types = &call.types;
    let finish = |value: &str, ty| shapes.convert(&format!("ExnShared::new({value})"), ty, result);
    let start = match call.packet {
        PacketType::Length(width) => usize::from(width),
        _ => 0,
    };
    let packet = match &types.http {
        Some(http) => http_packet(http, representation),
        None => format!("_data.byte_slice({start}, _size - {start})"),
    };
    let rest = "_data.byte_slice(_size, _data.byte_length() - _size)";
    let success = finish(&format!("(\"ok\", {packet}, {rest})"), types.success);
    let more = finish("(\"more\", \"undefined\")", types.atoms);
    let more = match types.length {
        None => format!("More(_) => {more}"),
        Some(ty) => {
            let length = inet::integer("_length", representation);
            let length = finish(&format!("(\"more\", {length})"), ty);
            format!(
                "More(None) => {more}, \
                 decode_packet_runtime::Found::More(Some(_length)) => {length}"
            )
        }
    };
    let invalid = if call.packet == PacketType::Raw {
        "unreachable!(\"raw data has any length\")".into()
    } else {
        finish("(\"error\", \"invalid\")", types.atoms)
    };
    write!(
        rust,
        "let mut _options = decode_packet_runtime::Options::new({framing}); \
         {options} let _data: Option<Binary> = {data}; \
         match (_options.find(_data.as_ref().map(Binary::as_bytes)), &_data) {{ \
         (Ok(_found), Some(_data)) => match _found {{ \
         decode_packet_runtime::Found::Packet(_size) => {success}, \
         decode_packet_runtime::Found::{more}, \
         decode_packet_runtime::Found::Invalid => {invalid} }}, \
         (Ok(_), None) => unreachable!(\"a packet is found in data\"), \
         (Err(_details), _) => return Err({error}) }} }}"
    )
    .unwrap();
}

/// A referenced term as the data to decode, or None if it is no binary.
fn data(value: &str, ty: Type, representation: Representation<'_>) -> String {
    references::variants(
        value,
        ty,
        "_bytes",
        representation.shapes,
        |value, ty| match ty {
            Type::Binary => format!("Some(({value}).clone())"),
            Type::Bitstring => format!(
                "{{ let _view = ({value}).bit_view(); let _bits = _view.bit_length(); \
                 _bits.is_multiple_of(8).then(|| _view.binary_slice(0, _bits)) }}"
            ),
            _ => "None".into(),
        },
    )
}

/// Statements that read a referenced term as the options of the call.
fn options(value: &str, ty: Type, representation: Representation<'_>) -> String {
    let shapes = representation.shapes;
    references::variants(value, ty, "_part", shapes, |part, ty| {
        match shapes.get(ty) {
            Some(Shape::ImproperCons { head, tail }) => {
                let head = option(&format!("&({part}).0"), *head, representation);
                let tail = tail_options(&format!("&({part}).1"), *tail, representation);
                format!("{{ {head} {tail} }}")
            }
            Some(Shape::ImproperList { item, terminal }) => {
                let items = option("_item", *item, representation);
                let tail = tail_options(&format!("&({part}).1"), *terminal, representation);
                format!("{{ for _item in ({part}).0.iter() {{ {items} }} {tail} }}")
            }
            Some(Shape::RecursiveList(leaf)) => {
                let leaf = option("_leaf", *leaf, representation);
                format!(
                    "{{ for _item in ({part}).iter() {{ match _item {{ \
                 RecursiveItem::Leaf(_leaf) => {{ {leaf} }}, \
                 RecursiveItem::Branch(_) => _options.refuse() }} }} }}"
                )
            }
            _ => match shapes.list_element(ty) {
                Some(None) => "{}".into(),
                Some(Some(element)) => {
                    let item = option("_item", element, representation);
                    format!("{{ for _item in ({part}).iter() {{ {item} }} }}")
                }
                None => "{ _options.refuse_list(); }".into(),
            },
        }
    }) + ";"
}

/// The rest of a list, where a term that is no list makes it improper.
fn tail_options(value: &str, ty: Type, representation: Representation<'_>) -> String {
    let shapes = representation.shapes;
    references::variants(value, ty, "_tail", shapes, |tail, ty| {
        if shapes.is_elixir_list(ty) {
            options(tail, ty, representation)
        } else {
            "_options.end_improperly();".into()
        }
    })
}

/// A statement that takes a referenced term as an option.
fn option(value: &str, ty: Type, representation: Representation<'_>) -> String {
    let shapes = representation.shapes;
    let option = references::variants(value, ty, "_pair", shapes, |pair, ty| {
        let Some(Shape::Tuple(fields)) = shapes.get(ty) else {
            return "_options.refuse()".into();
        };
        let &[name, number] = fields.as_slice() else {
            return "_options.refuse()".into();
        };
        let name = references::variants(
            &format!("&({pair}).0"),
            name,
            "_name",
            shapes,
            |name, ty| {
                if ty.is_atom() {
                    format!("Some(*({name}))")
                } else {
                    "None".into()
                }
            },
        );
        let number = inet::number_option(&format!("&({pair}).1"), number, "u32", representation);
        format!("_options.set({name}, {number})")
    });
    format!("{option};")
}

/// The packet that a line of HTTP decodes to.
fn http_packet(http: &HttpTypes, representation: Representation<'_>) -> String {
    let shapes = representation.shapes;
    let text = |value: &str| text(value, http.text, representation);
    let packet =
        |value: &str, ty| shapes.convert(&format!("ExnShared::new({value})"), ty, http.packet);
    let known = |value: &str, name| {
        let known = shapes.convert("_known", Type::ATOM, name);
        let other = shapes.convert(&text("_other"), http.text, name);
        format!(
            "match {value} {{ decode_packet_http_runtime::Name::Known(_known) => {known}, \
             decode_packet_http_runtime::Name::Other(_other) => {other} }}"
        )
    };
    let (function, lines) = match &http.line {
        HttpLineTypes::Start {
            request,
            response,
            name,
            uri,
        } => {
            let number = |value: &str| inet::integer(value, representation);
            let version = format!(
                "ExnShared::new(({}, {}))",
                number("_version.0"),
                number("_version.1")
            );
            let method = known("_method", *name);
            let uri = self::uri(uri, http.text, representation);
            let found = format!("(\"http_request\", {method}, {uri}, {version})");
            let request = packet(&found, *request);
            let status = number("_status");
            let reason = text("_reason");
            let found = format!("(\"http_response\", {version}, {status}, {reason})");
            let response = packet(&found, *response);
            (
                "start_line",
                format!(
                    "Some(decode_packet_http_runtime::StartLine::Request {{ \
                     method: _method, uri: _uri, version: _version }}) => {request}, \
                     Some(decode_packet_http_runtime::StartLine::Response {{ \
                     version: _version, status: _status, reason: _reason }}) => {response}, "
                ),
            )
        }
        HttpLineTypes::Header { field, name } => {
            let index = inet::integer("_index", representation);
            let name = known("_name", *name);
            let (original, value) = (text("_original"), text("_value"));
            let field = packet(
                &format!("(\"http_header\", {index}, {name}, {original}, {value})"),
                *field,
            );
            let end = shapes.convert("\"http_eoh\"", Type::ATOM, http.packet);
            (
                "header_line",
                format!(
                    "Some(decode_packet_http_runtime::HeaderLine::Field {{ \
                     index: _index, name: _name, original: _original, value: _value }}) => {field}, \
                     Some(decode_packet_http_runtime::HeaderLine::End) => {end}, "
                ),
            )
        }
    };
    let line = text("decode_packet_http_runtime::Text::Part(0.._size)");
    let error = packet(&format!("(\"http_error\", {line})"), http.error);
    format!(
        "match decode_packet_http_runtime::{function}(&_data.as_bytes()[.._size]) {{ \
         {lines}None => {error} }}"
    )
}

/// The target of a request.
fn uri(types: &UriTypes, text_type: Type, representation: Representation<'_>) -> String {
    let shapes = representation.shapes;
    let text = |value: &str| text(value, text_type, representation);
    let target =
        |value: &str, ty| shapes.convert(&format!("ExnShared::new({value})"), ty, types.any);
    let star = shapes.convert("\"*\"", Type::ATOM, types.any);
    let path = target(&format!("(\"abs_path\", {})", text("_path")), types.path);
    let port = inet::integer("_port", representation);
    let port = shapes.convert(&port, Type::Integer, types.port);
    let no_port = shapes.convert("\"undefined\"", Type::ATOM, types.port);
    let absolute = target(
        &format!(
            "(\"absoluteURI\", _scheme, {}, if _port == 0 {{ {no_port} }} else {{ {port} }}, {})",
            text("_host"),
            text("_path")
        ),
        types.absolute,
    );
    let scheme = target(
        &format!("(\"scheme\", {}, {})", text("_scheme"), text("_rest")),
        types.scheme,
    );
    let other = shapes.convert(&text("_other"), text_type, types.any);
    format!(
        "match _uri {{ decode_packet_http_runtime::Uri::Star => {star}, \
         decode_packet_http_runtime::Uri::Path(_path) => {path}, \
         decode_packet_http_runtime::Uri::Absolute {{ \
         scheme: _scheme, host: _host, port: _port, path: _path }} => {absolute}, \
         decode_packet_http_runtime::Uri::Scheme(_scheme, _rest) => {scheme}, \
         decode_packet_http_runtime::Uri::Other(_other) => {other} }}"
    )
}

/// Text of a line as a binary, which shares the bytes of the data where it
/// can, or as a charlist.
fn text(value: &str, ty: Type, representation: Representation<'_>) -> String {
    if ty.is_binary() {
        return format!(
            "match {value} {{ decode_packet_http_runtime::Text::Part(_range) => \
             _data.byte_slice(_range.start, _range.len()), \
             decode_packet_http_runtime::Text::New(_bytes) => Binary::from_buffer(_bytes) }}"
        );
    }
    let byte = inet::integer("*_byte", representation);
    format!("List::from_values(({value}).bytes(_data.as_bytes()).iter().map(|_byte| {byte}))")
}
