use super::{FunctionId, IpFamily, Mapping, Representation, Shape, Type, TypedExpr};
use super::{TcpCall, TcpOperation};
use super::{expression, inet, integer_option, iodata, references, socket_active, socket_options};
use std::collections::BTreeMap;
use std::fmt::Write as _;

pub(super) fn emit<'a>(
    expression_type: Type,
    call: &'a TcpCall,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    use TcpOperation::*;
    rust.push_str("{ ");
    let (args, exit) = call.arguments();
    for (index, argument) in args.iter().enumerate() {
        write!(rust, "let _tcp_arg{index} = ").unwrap();
        expression(argument, indices, rust, line, mappings, representation);
        rust.push_str("; ");
    }
    // The sockets of both families share one Rust type.
    let socket = || {
        references::variants(
            "&_tcp_arg0",
            args[0].ty,
            "_socket",
            representation.shapes,
            |socket, _| socket.into(),
        )
    };
    if !call.operation.creates_socket() {
        write!(rust, "let _tcp_arg0 = {}; ", socket()).unwrap();
    }
    let exit = exit.map(|exit| {
        let mut code = String::new();
        expression(exit, indices, &mut code, line, mappings, representation);
        code
    });
    let operation = match call.operation {
        Listen => listen(call, exit.as_deref(), representation),
        Accept => {
            let timeout = timeout(args, 1, representation);
            format!("({}).accept({timeout}).await", socket())
        }
        Connect => match (call.lookup, exit.as_deref()) {
            (Some(family), Some(exit)) => connect_host(call, family, exit, representation),
            (_, exit) => connect(call, exit, representation),
        },
        Receive => {
            let length = unsigned("_tcp_arg1", "usize", representation);
            let timeout = timeout(args, 2, representation);
            format!("_tcp_arg0.recv({length}, {timeout}).await")
        }
        Send if call.args[1].ty.is_binary() => "_tcp_arg0.send(_tcp_arg1.as_bytes()).await".into(),
        Send => send_iodata(call.args[1].ty, representation),
        Shutdown => r#"{
            let how = match _tcp_arg1 {
                "read" => std::net::Shutdown::Read,
                "write" => std::net::Shutdown::Write,
                "read_write" => std::net::Shutdown::Both,
                _ => unreachable!("validated TCP shutdown direction"),
            };
            _tcp_arg0.shutdown_socket(how)
        }"#
        .replace('\n', " "),
        Port => "_tcp_arg0.port()".into(),
        Give if representation.active_sockets => {
            let messages = socket_active::constant(true);
            format!("_actor.hand_over_tcp(_tcp_arg0, _tcp_arg1, {messages})")
        }
        Give => "_actor.give_tcp(_tcp_arg0, _tcp_arg1)".into(),
        Close => {
            if representation.active_sockets {
                let messages = socket_active::constant(true);
                write!(rust, "_actor.close_tcp(_tcp_arg0, {messages}).await; ").unwrap();
            } else {
                rust.push_str("_tcp_arg0.close_after_output().await; ");
            }
            rust.push_str("\"ok\" }");
            return;
        }
    };
    let error = call
        .error
        .expect("all TCP operations except close can fail");
    let atom = if call.lookup.is_some() || call.operation == Give {
        "_error"
    } else {
        "_error.atom()"
    };
    let error = representation.shapes.convert(
        &format!("ExnShared::new((\"error\", {atom}))"),
        error,
        expression_type,
    );
    let success = match call.operation {
        Listen | Connect => "ExnShared::new((\"ok\", _value))",
        Accept => &accepted(args[0].ty, representation),
        Receive => "ExnShared::new((\"ok\", Binary::from_buffer(_value)))",
        Port if representation.bigint => {
            "ExnShared::new((\"ok\", Integer::Small(i64::from(_value))))"
        }
        Port => "ExnShared::new((\"ok\", i64::from(_value)))",
        Send | Shutdown | Give => "\"ok\"",
        Close => unreachable!("close was handled above"),
    };
    let success = representation
        .shapes
        .convert(success, call.success, expression_type);
    write!(rust, "match {operation} {{ Ok(_value) => {{ ").unwrap();
    if call.operation.creates_socket() {
        if representation.active_sockets {
            let messages = socket_active::constant(true);
            write!(rust, "_actor.own_tcp(&_value, {messages}); ").unwrap();
        } else {
            rust.push_str("_actor.retain_tcp(&_value); ");
        }
    }
    write!(rust, "{success} }}, Err(_error) => {error} }} }}").unwrap();
}

/// An accepted socket is of the same alternative of its type as the listener.
fn accepted(listener: Type, representation: Representation<'_>) -> String {
    let shapes = representation.shapes;
    let socket = references::variants("&_tcp_arg0", listener, "_", shapes, |_, ty| {
        shapes.convert("_value", ty, listener)
    });
    format!("ExnShared::new((\"ok\", {socket}))")
}

/// The result of a listen call. With an `exit`, the call makes it for a port
/// or an address out of range, and for any address of the other family.
fn listen(call: &TcpCall, exit: Option<&str>, representation: Representation<'_>) -> String {
    let (args, _) = call.arguments();
    let options = socket_options::given(&call.options.0);
    let backlog = call.backlog;
    let Some(exit) = exit else {
        let port = unsigned("_tcp_arg0", "u16", representation);
        let address = if args.len() == 1 {
            "std::net::Ipv4Addr::UNSPECIFIED".into()
        } else {
            ipv4("_tcp_arg1", representation)
        };
        return format!(
            "tcp_runtime::TcpSocket::listen(({address}, {port}).into(), {options}, {backlog})"
        );
    };
    let address = bind_address("_tcp_arg1", args.get(1), call.mismatched, representation);
    let port = integer_option("_tcp_arg0", "u16", representation);
    format!(
        "match {address}.zip({port}) {{ \
         Some(_tcp_address) => tcp_runtime::TcpSocket::listen(_tcp_address.into(), {options}, {backlog}), \
         None => {exit} }}"
    )
}

/// The address to bind an IPv6 socket to, or None if OTP refuses it.
pub(super) fn bind_address(
    value: &str,
    address: Option<&TypedExpr>,
    mismatched: bool,
    representation: Representation<'_>,
) -> String {
    match address {
        _ if mismatched => "None::<std::net::Ipv6Addr>".into(),
        Some(address) => address_option(value, address.ty, representation),
        None => "Some(std::net::Ipv6Addr::UNSPECIFIED)".into(),
    }
}

/// The result of a connect call. OTP checks the timeout, the address, its
/// family and the port in turn. With an `exit`, the call makes it for every
/// :einval, whether a part of the address is out of range or the system
/// refuses it, as for a link-local address without its scope.
fn connect(call: &TcpCall, exit: Option<&str>, representation: Representation<'_>) -> String {
    let (args, _) = call.arguments();
    let timeout = timeout(args, 2, representation);
    let port = unsigned("_tcp_arg1", "u16", representation);
    let options = socket_options::given(&call.options.0);
    let connected = |address: &str| {
        format!(
            "tcp_runtime::TcpSocket::connect(({address}, {port}).into(), {options}, _tcp_timeout).await"
        )
    };
    let result = if let Some(exit) = exit {
        let address = address_option("_tcp_arg0", args[0].ty, representation);
        let connected = if call.mismatched {
            "Err::<tcp_runtime::TcpSocket, _>(tcp_runtime::TcpError::AddressFamilyUnsupported)"
                .into()
        } else {
            connected("_tcp_address")
        };
        format!(
            "match match {address} {{ \
             Some(_tcp_address) => {connected}, \
             None => Err(tcp_runtime::TcpError::Invalid) }} {{ \
             Err(tcp_runtime::TcpError::Invalid) => {exit}, \
             _tcp_result => _tcp_result }}"
        )
    } else {
        connected(&ipv4("_tcp_arg0", representation))
    };
    format!("{{ let _tcp_timeout: Option<std::time::Duration> = {timeout}; {result} }}")
}

/// The result of a connect call whose host may be a name, with an error as its
/// atom. OTP looks the host up before it checks the port, and exits for a term
/// that is no host as well as for an address that the system refuses.
fn connect_host(
    call: &TcpCall,
    family: IpFamily,
    exit: &str,
    representation: Representation<'_>,
) -> String {
    let (args, _) = call.arguments();
    let timeout = timeout(args, 2, representation);
    let host = inet::host("&_tcp_arg0", args[0].ty, true, representation);
    let family = inet::family(family);
    let port = unsigned("_tcp_arg1", "u16", representation);
    let options = socket_options::given(&call.options.0);
    format!(
        "{{ let _tcp_timeout: Option<std::time::Duration> = {timeout}; \
         let _tcp_started = std::time::Instant::now(); \
         match match inet_runtime::lookup({host}, Some({family})).await {{ \
         Ok(_tcp_found) => {{ let _tcp_port = {port}; \
         tcp_runtime::TcpSocket::connect_host(_tcp_found, _tcp_port, {options}, _tcp_timeout, _tcp_started) \
         .await.map_err(tcp_runtime::TcpError::atom) }}, \
         Err(_error) => Err(_error) }} {{ \
         Err(\"einval\") => {exit}, _tcp_result => _tcp_result }} }}"
    )
}

/// Flattens the payload before sending any of it, because the VM refuses a
/// term that is not iodata before the driver writes a byte.
fn send_iodata(payload: Type, representation: Representation<'_>) -> String {
    let payload = flatten("_tcp_arg1", payload, representation);
    format!(
        "{{ let _payload = {payload};
           match _payload {{
               Ok(_bytes) => _tcp_arg0.send(&_bytes).await,
               Err(_) => Err(_tcp_arg0.refuse_payload()) }} }}"
    )
}

/// The bytes of a payload, or an error if it is not iodata. OTP passes the
/// payload on as an element of a list, where a bare byte is iodata too.
pub(super) fn flatten(value: &str, payload: Type, representation: Representation<'_>) -> String {
    let append = iodata::append_element(payload, representation);
    format!(
        "{{ let _source = {value};
           (|| -> Result<Vec<u8>, RuntimeError> {{
               let mut _iodata = Vec::new(); {append}; Ok(_iodata) }})() }}"
    )
}

pub(super) fn ipv4(value: &str, representation: Representation<'_>) -> String {
    let octets = (0..4)
        .map(|field| unsigned(&format!("{value}.{field}"), "u8", representation))
        .collect::<Vec<_>>();
    format!("std::net::Ipv4Addr::new({})", octets.join(", "))
}

/// An address of either family, or None if one of its parts is out of range.
pub(super) fn address_option(value: &str, ty: Type, representation: Representation<'_>) -> String {
    let Some(Shape::Tuple(parts)) = representation.shapes.get(ty) else {
        unreachable!("validated IP address")
    };
    let (name, primitive) = if parts.len() == 8 {
        ("Ipv6Addr", "u16")
    } else {
        ("Ipv4Addr", "u8")
    };
    let parts = (0..parts.len())
        .map(|part| {
            let part = integer_option(&format!("{value}.{part}"), primitive, representation);
            format!("({part})?")
        })
        .collect::<Vec<_>>();
    format!("(|| Some(std::net::{name}::new({})))()", parts.join(", "))
}

fn timeout(args: &[TypedExpr], index: usize, representation: Representation<'_>) -> String {
    if args.get(index).is_none_or(|argument| argument.ty.is_atom()) {
        return "None".into();
    }
    let milliseconds = unsigned(&format!("_tcp_arg{index}"), "u64", representation);
    format!("Some(std::time::Duration::from_millis({milliseconds}))")
}

pub(super) fn unsigned(value: &str, primitive: &str, representation: Representation<'_>) -> String {
    let conversion = integer_option(value, primitive, representation);
    format!("({conversion}).ok_or(RuntimeError::SocketArgument)?")
}

#[cfg(all(test, target_os = "linux"))]
#[path = "../runtime/tcp_error.rs"]
#[expect(
    dead_code,
    reason = "runtime template: generated programs use what the compiler's tests do not"
)]
mod tcp_error;

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::tcp_error::TcpError;

    // Linux refuses an IPv6 address on an IPv4 socket with the error that it
    // gives for an IPv6 socket where the kernel has no IPv6.
    #[test]
    fn names_an_address_family_that_the_system_lacks() {
        let socket = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let error = socket.connect("[::1]:9").unwrap_err();
        assert_eq!(TcpError::from(error).atom(), "eafnosupport");
    }
}

#[cfg(test)]
mod exit_timeout_tests {
    use std::ffi::OsStr;
    use std::io::{self, ErrorKind};
    use std::time::Duration;

    include!("../runtime/exit_timeout.rs");

    #[test]
    fn has_a_limit_unless_the_user_takes_it_away() {
        let limit = |value: &str| exit_timeout(Some(OsStr::new(value))).ok();
        assert_eq!(exit_timeout(None).unwrap(), Some(Duration::from_secs(10)));
        assert_eq!(limit("0"), Some(Some(Duration::ZERO)));
        assert_eq!(limit("2500"), Some(Some(Duration::from_millis(2_500))));
        assert_eq!(limit("infinity"), Some(None));
        for value in ["", "-1", "1.5", "10s", "Infinity", "18446744073709551616"] {
            assert_eq!(limit(value), None, "{value:?}");
        }
    }
}
