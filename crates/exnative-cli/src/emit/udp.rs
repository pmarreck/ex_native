use super::{FunctionId, IpFamily, Mapping, Representation, Shape, Type, TypedExpr};
use super::{UdpCall, UdpOperation};
use super::{expression, inet, integer_option, references, socket_active, socket_options, tcp};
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
        Give => {
            let failure = exit.expect("a closed socket makes the call fail");
            let give = if representation.active_sockets {
                let messages = socket_active::constant(false);
                format!("hand_over_udp(_udp_socket, _udp_arg1, {messages})")
            } else {
                "give_udp(_udp_socket, _udp_arg1)".into()
            };
            format!(
                "match _actor.{give} {{ \
                 Err(\"closed\") => {{ {failure} }}, _given => _given }}"
            )
        }
        Close => {
            rust.push_str("_udp_socket.close(); \"ok\" }");
            return;
        }
    };
    let atom = if call.lookup || call.operation == Give {
        "_error"
    } else {
        "_error.atom()"
    };
    let error = representation.shapes.convert(
        &format!("ExnShared::new((\"error\", {atom}))"),
        call.error
            .expect("all UDP operations except close can fail"),
        expression_type,
    );
    let success = match call.operation {
        Open => "ExnShared::new((\"ok\", _value))".into(),
        Port => format!(
            "ExnShared::new((\"ok\", {}))",
            inet::integer("_value", representation)
        ),
        Send | Give => "\"ok\"".into(),
        Receive => {
            let address = inet::ip_tuple(
                "_value.0.ip()",
                peer(call.success, representation),
                representation,
            );
            let port = inet::integer("_value.0.port()", representation);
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
        if representation.active_sockets {
            let messages = socket_active::constant(false);
            write!(rust, "_actor.own_udp(&_value, {messages}); ").unwrap();
        } else {
            rust.push_str("_actor.retain_udp(&_value); ");
        }
    }
    write!(rust, "{success} }}, Err(_error) => {error} }} }}").unwrap();
}

/// The result of an open call. With an `exit`, the call makes it for a port
/// or an address out of range, and for any address of the other family.
fn open(call: &UdpCall, exit: Option<&str>, representation: Representation<'_>) -> String {
    let (args, _) = call.arguments();
    let options = socket_options::given(&call.options.0);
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
    if let (true, Some(exit)) = (call.lookup, exit) {
        let result = send_to_host(args, payload, exit, representation);
        return format!("{{ {flattened}{result} }}");
    }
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
    let port = destination_port(representation);
    format!(
        "{{ {flattened}match {address} {{ \
         Some(_udp_address) => match _udp_socket.check_destination(_udp_address) {{ \
         Ok(()) => {{ \
         let _udp_port = {port}; \
         _udp_socket.send(_udp_address, _udp_port, {payload}).await }}, \
         Err(_error) => Err(_error) }}, \
         None if _udp_socket.is_open() => {exit}, \
         None => Err(udp_runtime::UdpError::Closed) }} }}"
    )
}

/// The result of a send call whose host may be a name, with an error as its
/// atom. As in OTP, the family is that of the socket and the first address gets
/// the packet. A closed socket looks nothing up.
fn send_to_host(
    args: &[TypedExpr],
    payload: &str,
    exit: &str,
    representation: Representation<'_>,
) -> String {
    let shapes = representation.shapes;
    let host = inet::host("&_udp_arg1", args[1].ty, true, representation);
    let family = references::variants("&_udp_arg0", args[0].ty, "_", shapes, |_, ty| {
        inet::family(if shapes.is_ipv6_socket(ty) {
            IpFamily::Inet6
        } else {
            IpFamily::Inet
        })
        .into()
    });
    let port = destination_port(representation);
    format!(
        "match if _udp_socket.is_open() {{ \
         inet_runtime::lookup({host}, Some({family})).await }} else {{ Err(\"closed\") }} {{ \
         Ok(_udp_found) => {{ let _udp_address = _udp_found[0]; let _udp_port = {port}; \
         _udp_socket.send(_udp_address, _udp_port, {payload}).await.map_err(udp_runtime::UdpError::atom) }}, \
         Err(\"einval\") => {exit}, \
         Err(_error) => Err(_error) }}"
    )
}

/// The port to send to. For one out of range, the call raises the error of the
/// function that OTP hands the packet to.
fn destination_port(representation: Representation<'_>) -> String {
    let port = integer_option("_udp_arg2", "u16", representation);
    let [inet, inet6] =
        [":inet_udp.send/4", ":inet6_udp.send/4"].map(super::builtin_function_clause);
    format!(
        "match {port} {{ Some(_port) => _port, \
         None => return Err(if _udp_address.is_ipv6() {{ {inet6} }} else {{ {inet} }}) }}"
    )
}

/// The type of the address in a received packet, whose size the socket's
/// family decides.
fn peer(success: Type, representation: Representation<'_>) -> Type {
    let field = |ty, index: usize| match representation.shapes.get(ty) {
        Some(Shape::Tuple(fields)) => fields[index],
        _ => unreachable!("a received packet is a tuple"),
    };
    field(field(success, 1), 0)
}
