//! The mailbox of a program with active sockets: the messages that they send
//! in it, and how to find those of a socket again.
use super::{Program, Representation, Shape, SocketMessages, Type};
use super::{inet, references};
use std::fmt::Write as _;

/// The kinds of sockets that the program uses. If those of one kind are active,
/// the runtime asks for the messages of the other one too.
pub(super) fn emit(
    program: &Program,
    messages: &[SocketMessages],
    representation: Representation<'_>,
) -> String {
    let mut rust = String::new();
    for (is_used, is_tcp) in [(program.uses_tcp(), true), (program.uses_udp(), false)] {
        if !is_used {
            continue;
        }
        let (kind, module, socket, event) = if is_tcp {
            ("tcp", "tcp_runtime", "TcpSocket", "TcpEvent")
        } else {
            ("udp", "udp_runtime", "UdpSocket", "UdpEvent")
        };
        let mut families = String::new();
        for messages in messages.iter().filter(|messages| messages.is_tcp == is_tcp) {
            let is_ipv6 = representation.shapes.is_ipv6_socket(messages.socket);
            let message = message(*messages, representation);
            write!(families, "{is_ipv6} => {message}, ").unwrap();
        }
        let mailbox = representation
            .actor_message
            .expect("active sockets contribute their messages");
        let tag = tag("&message.0", mailbox, is_tcp, representation);
        write!(
            rust,
            "\nconst {}: actor_runtime::SocketMessages<{module}::{socket}, ActorMessage> = \
             actor_runtime::SocketMessages {{ message: {kind}_message, tag: {kind}_tag }};\n\
             #[allow(unreachable_patterns)]\n\
             fn {kind}_message(socket: &{module}::{socket}, event: {module}::{event}) -> ActorMessage {{\n    \
             match socket.is_ipv6() {{ {families}_ => unreachable!(\"validated passive socket\") }}\n}}\n\
             fn {kind}_tag(message: &ActorMessage, socket: &{module}::{socket}) -> Option<(&'static str, usize)> {{\n    \
             {tag}\n}}\n",
            constant(is_tcp)
        )
        .unwrap();
    }
    rust
}

/// The name of the description that the runtime takes for a kind of socket.
pub(super) fn constant(is_tcp: bool) -> &'static str {
    if is_tcp {
        "TCP_MESSAGES"
    } else {
        "UDP_MESSAGES"
    }
}

/// The message for an event of a socket of one type.
fn message(messages: SocketMessages, representation: Representation<'_>) -> String {
    let shapes = representation.shapes;
    let mailbox = representation
        .actor_message
        .expect("active sockets contribute their messages");
    let mail = |fields: &str, ty| {
        let message = shapes.convert(&format!("ExnShared::new(({fields}))"), ty, mailbox);
        format!("ActorMessage({message})")
    };
    if messages.is_tcp {
        let data = mail(
            "\"tcp\", socket.clone(), Binary::from_buffer(data)",
            messages.data,
        );
        let passive = mail("\"tcp_passive\", socket.clone()", messages.notice);
        let closed = mail("\"tcp_closed\", socket.clone()", messages.notice);
        let error = mail(
            "\"tcp_error\", socket.clone(), error.atom()",
            messages.error,
        );
        return format!(
            "match event {{ tcp_runtime::TcpEvent::Data(data) => {data}, \
             tcp_runtime::TcpEvent::Passive => {passive}, \
             tcp_runtime::TcpEvent::Closed => {closed}, \
             tcp_runtime::TcpEvent::Error(error) => {error} }}"
        );
    }
    let Some(Shape::Tuple(fields)) = shapes.get(messages.data) else {
        unreachable!("a packet is a tuple")
    };
    let address = inet::ip_tuple("source.ip()", fields[2], representation);
    let port = inet::integer("source.port()", representation);
    let data = format!("\"udp\", socket.clone(), {address}, {port}, Binary::from_buffer(data)");
    let data = mail(&data, messages.data);
    let passive = mail("\"udp_passive\", socket.clone()", messages.notice);
    let error = mail(
        "\"udp_error\", socket.clone(), error.atom()",
        messages.error,
    );
    format!(
        "match event {{ udp_runtime::UdpEvent::Data(source, data) => {data}, \
         udp_runtime::UdpEvent::Passive => {passive}, \
         udp_runtime::UdpEvent::Error(error) => {error} }}"
    )
}

/// The first element and the size of a referenced message, if it is a tuple of
/// a size that OTP looks for and has the socket as its second element.
fn tag(value: &str, ty: Type, is_tcp: bool, representation: Representation<'_>) -> String {
    let shapes = representation.shapes;
    references::variants(value, ty, "_member", shapes, |value, ty| {
        let Some(Shape::Tuple(fields)) = shapes.get(ty) else {
            return "None".into();
        };
        let size = fields.len();
        let sizes: &[usize] = if is_tcp { &[2, 3] } else { &[5] };
        if !sizes.contains(&size) {
            return "None".into();
        }
        let is_socket = |ty| match shapes.get(ty) {
            Some(Shape::TcpSocket) => is_tcp,
            Some(Shape::UdpSocket) => !is_tcp,
            _ => false,
        };
        if !shapes
            .alternatives(&fields[1])
            .iter()
            .any(|&ty| is_socket(ty))
        {
            return "None".into();
        }
        let field = |index: usize| format!("&({value}).{index}");
        let is_same = references::variants(&field(1), fields[1], "_peer", shapes, |peer, ty| {
            if is_socket(ty) {
                format!("*({peer}) == *socket")
            } else {
                "false".into()
            }
        });
        let tag = references::variants(&field(0), fields[0], "_tag", shapes, |tag, ty| {
            if ty.is_atom() {
                format!("Some((*({tag}), {size}))")
            } else {
                "None".into()
            }
        });
        format!("if {is_same} {{ {tag} }} else {{ None }}")
    })
}
