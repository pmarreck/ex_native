use super::{FunctionId, Mapping, Representation, Shape, Type, UdpCall, UdpOperation};
use super::{expression, integer_option, references, tcp};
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
    let (args, exit) = call.arguments();
    for (index, argument) in args.iter().enumerate() {
        write!(rust, "let _udp_arg{index} = ").unwrap();
        expression(argument, indices, rust, line, mappings, representation);
        rust.push_str("; ");
    }
    if call.operation != Open {
        // The sockets of both families share one Rust type.
        let socket = references::variants(
            "&_udp_arg0",
            args[0].ty,
            "_socket",
            representation.shapes,
            |socket, _| socket.into(),
        );
        write!(rust, "let _udp_socket = {socket}; ").unwrap();
    }
    let exit = exit.map(|exit| {
        let mut code = String::new();
        expression(exit, indices, &mut code, line, mappings, representation);
        code
    });
    let operation = match call.operation {
        Open => open(call, exit.as_deref(), representation),
        Send => send(call, exit.as_deref(), representation),
        Receive => {
            let length = integer_option("_udp_arg1", "i64", representation);
            let timeout = if args.get(2).is_none_or(|argument| argument.ty.is_atom()) {
                "None".into()
            } else {
                let duration = integer_option("_udp_arg2", "u64", representation);
                format!(
                    "Some(std::time::Duration::from_millis(({duration}).unwrap_or(u64::from(u32::MAX))))"
                )
            };
            format!("_udp_socket.recv(({length}).unwrap_or(-1), {timeout}).await")
        }
        Port => "_udp_socket.port()".into(),
        Close => {
            rust.push_str("_udp_socket.close(); \"ok\" }");
            return;
        }
    };
    let error = representation.shapes.convert(
        "ExnShared::new((\"error\", _error.atom()))",
        call.error
            .expect("all UDP operations except close can fail"),
        expression_type,
    );
    let success = match call.operation {
        Open => "ExnShared::new((\"ok\", _value))".into(),
        Port => format!(
            "ExnShared::new((\"ok\", {}))",
            integer("_value", representation)
        ),
        Send => "\"ok\"".into(),
        Receive => {
            let address = peer(call.success, representation);
            let port = integer("_value.0.port()", representation);
            format!(
                "ExnShared::new((\"ok\", ExnShared::new(({address}, {port}, Binary::from_buffer(_value.1)))))"
            )
        }
        Close => unreachable!("close was handled above"),
    };
    let success = representation
        .shapes
        .convert(&success, call.success, expression_type);
    write!(rust, "match {operation} {{ Ok(_value) => {{ ").unwrap();
    if call.operation == Open {
        rust.push_str("_actor.retain_udp(&_value); ");
    }
    write!(rust, "{success} }}, Err(_error) => {error} }} }}").unwrap();
}

/// The result of an open call. With an `exit`, the call makes it for a port
/// or an address out of range, and for any address of the other family.
fn open(call: &UdpCall, exit: Option<&str>, representation: Representation<'_>) -> String {
    let (args, _) = call.arguments();
    let options = format!(
        "udp_runtime::UdpOptions {{ reuseaddr: {} }}",
        call.reuseaddr
    );
    let Some(exit) = exit else {
        let port = tcp::unsigned("_udp_arg0", "u16", representation);
        let address = if args.len() == 1 {
            "std::net::Ipv4Addr::UNSPECIFIED".into()
        } else {
            tcp::ipv4("_udp_arg1", representation)
        };
        return format!("udp_runtime::UdpSocket::open(({address}, {port}).into(), {options})");
    };
    let address = tcp::bind_address("_udp_arg1", args.get(1), call.mismatched, representation);
    // OTP lets -1 stand for no port, so the system chooses one as for 0.
    let port = integer_option("_udp_arg0", "i32", representation);
    format!(
        "match {address}.zip(({port}).and_then(|port| if port == -1 {{ Some(0) }} else {{ u16::try_from(port).ok() }})) {{ \
         Some(_udp_address) => udp_runtime::UdpSocket::open(_udp_address.into(), {options}), \
         None => {exit} }}"
    )
}

/// The result of a send call. With an `exit`, the call makes it for an
/// address out of range, unless the socket is closed. For a port out of range
/// it then raises the error of the function that OTP hands the packet to.
fn send(call: &UdpCall, exit: Option<&str>, representation: Representation<'_>) -> String {
    let (args, _) = call.arguments();
    let (flattened, payload) = if args[3].ty.is_binary() {
        (String::new(), "Some(_udp_arg3.as_bytes())")
    } else {
        let flattened = tcp::flatten("_udp_arg3", args[3].ty, representation);
        (
            format!("let _udp_payload = {flattened}.ok(); "),
            "_udp_payload.as_deref()",
        )
    };
    let Some(exit) = exit else {
        let address = tcp::ipv4("_udp_arg1", representation);
        let port = tcp::unsigned("_udp_arg2", "u16", representation);
        return format!(
            "{{ {flattened}_udp_socket.send({address}.into(), {port}, {payload}).await }}"
        );
    };
    let address = references::variants(
        "_udp_arg1",
        args[1].ty,
        "_address",
        representation.shapes,
        |address, ty| {
            let address = tcp::address_option(address, ty, representation);
            format!("{address}.map(std::net::IpAddr::from)")
        },
    );
    let port = integer_option("_udp_arg2", "u16", representation);
    let [inet, inet6] =
        [":inet_udp.send/4", ":inet6_udp.send/4"].map(super::builtin_function_clause);
    format!(
        "{{ {flattened}match {address} {{ \
         Some(_udp_address) => match _udp_socket.check_destination(_udp_address) {{ \
         Ok(()) => {{ \
         let Some(_udp_port) = ({port}) else {{ \
         return Err(if _udp_address.is_ipv6() {{ {inet6} }} else {{ {inet} }}); }}; \
         _udp_socket.send(_udp_address, _udp_port, {payload}).await }}, \
         Err(_error) => Err(_error) }}, \
         None if _udp_socket.is_open() => {exit}, \
         None => Err(udp_runtime::UdpError::Closed) }} }}"
    )
}

/// The address of a received packet's sender, a tuple whose size the socket's
/// family decides.
fn peer(success: Type, representation: Representation<'_>) -> String {
    let shapes = representation.shapes;
    let field = |ty, index: usize| match shapes.get(ty) {
        Some(Shape::Tuple(fields)) => fields[index],
        _ => unreachable!("a received packet is a tuple"),
    };
    let address = field(field(success, 1), 0);
    let families = shapes.alternatives(&address);
    let mut code = String::from("match _value.0.ip() { ");
    for &family in families {
        let Some(Shape::Tuple(parts)) = shapes.get(family) else {
            unreachable!("an IP address is a tuple")
        };
        let (variant, split) = if parts.len() == 8 {
            ("V6", "segments")
        } else {
            ("V4", "octets")
        };
        let parts = (0..parts.len())
            .map(|part| integer(&format!("_parts[{part}]"), representation))
            .collect::<Vec<_>>()
            .join(", ");
        let tuple = shapes.convert(&format!("ExnShared::new(({parts}))"), family, address);
        write!(
            code,
            "std::net::IpAddr::{variant}(_address) => {{ let _parts = _address.{split}(); {tuple} }} "
        )
        .unwrap();
    }
    if families.len() == 1 {
        code.push_str("_ => unreachable!(\"a socket has peers of its own family\") ");
    }
    code.push('}');
    code
}

fn integer(value: &str, representation: Representation<'_>) -> String {
    if representation.bigint {
        format!("Integer::Small(i64::from({value}))")
    } else {
        format!("i64::from({value})")
    }
}
