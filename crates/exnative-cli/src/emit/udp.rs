use super::{FunctionId, Mapping, Representation, Type, UdpCall, UdpOperation};
use super::{coerce, expression, integer_option, tcp};
use std::collections::BTreeMap;
use std::fmt::Write as _;

pub(super) fn emit<'a>(
    expression_type: Type,
    call: &'a UdpCall,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    use UdpOperation::*;
    rust.push_str("{ ");
    for (index, argument) in call.args.iter().enumerate() {
        write!(rust, "let _udp_arg{index} = ").unwrap();
        expression(argument, indices, rust, line, mappings, representation);
        rust.push_str("; ");
    }
    let operation = match call.operation {
        Open => {
            let port = tcp::unsigned("_udp_arg0", "u16", representation);
            let address = if call.args.len() == 1 {
                "std::net::Ipv4Addr::UNSPECIFIED".into()
            } else {
                tcp::ipv4("_udp_arg1", representation)
            };
            format!("udp_runtime::UdpSocket::open({address}, {port}, udp_runtime::UdpOptions)")
        }
        Send => {
            let address = tcp::ipv4("_udp_arg1", representation);
            let port = tcp::unsigned("_udp_arg2", "u16", representation);
            format!("_udp_arg0.send({address}, {port}, _udp_arg3.as_bytes()).await")
        }
        Receive => {
            let length = integer_option("_udp_arg1", "i64", representation);
            let timeout = if call
                .args
                .get(2)
                .is_none_or(|argument| argument.ty == Type::Atom)
            {
                "None".into()
            } else {
                let duration = integer_option("_udp_arg2", "u64", representation);
                format!(
                    "Some(std::time::Duration::from_millis(({duration}).unwrap_or(u64::from(u32::MAX))))"
                )
            };
            format!("_udp_arg0.recv(({length}).unwrap_or(-1), {timeout}).await")
        }
        Port => "_udp_arg0.port()".into(),
        Close => {
            rust.push_str("_udp_arg0.close(); \"ok\" }");
            return;
        }
    };
    let error = coerce(
        "ExnShared::new((\"error\", _error.atom()))",
        call.error
            .expect("all UDP operations except close can fail"),
        expression_type,
        representation.shapes,
    );
    let success = match call.operation {
        Open => "ExnShared::new((\"ok\", _value))".into(),
        Port => format!(
            "ExnShared::new((\"ok\", {}))",
            integer("_value", representation)
        ),
        Send => "\"ok\"".into(),
        Receive => {
            let [a, b, c, d] = ["a", "b", "c", "d"].map(|octet| integer(octet, representation));
            let port = integer("_value.1", representation);
            format!(
                "{{ let [a, b, c, d] = _value.0.octets(); let address = ExnShared::new(({a}, {b}, {c}, {d})); ExnShared::new((\"ok\", ExnShared::new((address, {port}, Binary::from_buffer(_value.2))))) }}"
            )
        }
        Close => unreachable!("close was handled above"),
    };
    let success = coerce(
        &success,
        call.success,
        expression_type,
        representation.shapes,
    );
    write!(rust, "match {operation} {{ Ok(_value) => {{ ").unwrap();
    if call.operation == Open {
        rust.push_str("_actor.retain_udp(&_value); ");
    }
    write!(rust, "{success} }}, Err(_error) => {error} }} }}").unwrap();
}

fn integer(value: &str, representation: Representation<'_>) -> String {
    if representation.bigint {
        format!("Integer::Small(i64::from({value}))")
    } else {
        format!("i64::from({value})")
    }
}
