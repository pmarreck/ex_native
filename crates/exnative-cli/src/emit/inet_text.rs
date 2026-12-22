use super::{FunctionId, InetTextCall, InetTextOperation, IpFamily, Mapping, Representation, Type};
use super::{expression, inet, references};
use std::collections::BTreeMap;
use std::fmt::Write as _;

pub(super) fn emit<'a>(
    expression_type: Type,
    call: &'a InetTextCall,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let shapes = representation.shapes;
    let argument = &call.args[0];
    rust.push_str("{ let _inet_arg0 = ");
    expression(argument, indices, rust, line, mappings, representation);
    let error = "ExnShared::new((\"error\", \"einval\"))";
    let error = shapes.convert(error, call.error, expression_type);
    match call.operation {
        InetTextOperation::Parse { family, strict } => {
            let function = match (family, strict) {
                (None, false) => "address",
                (None, true) => "strict_address",
                (Some(IpFamily::Inet), false) => "ipv4_address",
                (Some(IpFamily::Inet), true) => "strict_ipv4_address",
                (Some(IpFamily::Inet6), false) => "ipv6_address",
                (Some(IpFamily::Inet6), true) => "strict_ipv6_address",
            };
            let text =
                references::variants("&_inet_arg0", argument.ty, "_text", shapes, |text, ty| {
                    inet::charlist(text, ty, representation)
                });
            let address = inet::ip_tuple("_found", call.address, representation);
            let success = format!("ExnShared::new((\"ok\", {address}))");
            let success = shapes.convert(&success, call.success, expression_type);
            write!(
                rust,
                "; let (_text, _proper) = {text}; \
                 let _text = inet_parse_runtime::Text::new(&_text, _proper); \
                 match inet_parse_runtime::{function}(_text) {{ \
                 Ok(_found) => {success}, \
                 Err(inet_parse_runtime::Refusal::Invalid) => {error}, \
                 Err(inet_parse_runtime::Refusal::NoClause(_function)) => \
                 return Err(RuntimeError::SourceFunctionClause(_function, None)) }} }}"
            )
        }
        InetTextOperation::Format => {
            let address = references::variants(
                "&_inet_arg0",
                argument.ty,
                "_address",
                shapes,
                |address, ty| {
                    inet::address(address, ty, representation)
                        .unwrap_or_else(|| "None::<std::net::IpAddr>".into())
                },
            );
            let byte = inet::integer("_byte", representation);
            let success = format!("List::from_values(_text.bytes().map(|_byte| {byte}))");
            let success = shapes.convert(&success, call.success, expression_type);
            write!(
                rust,
                "; match {address} {{ \
                 Some(_ip) => {{ let _text = inet_format_runtime::address(_ip); {success} }} \
                 None => {error} }} }}"
            )
        }
    }
    .unwrap();
}
