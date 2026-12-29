//! :erlang.decode_packet/3, which takes a packet off the front of a binary. It
//! does no I/O, so both targets have it.
use super::{Analyzer, ExprKind, Type, TypedExpr, Unary};
use crate::analysis::Capability;
use crate::diagnostic::Diagnostic;

/// How the packets of a call are framed, which decides the type of its result.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PacketType {
    Raw,
    /// The length comes first, in this number of bytes.
    Length(u8),
    Line,
    /// Lines of HTTP, as binaries or charlists.
    Http {
        part: HttpPart,
        is_binary: bool,
    },
    /// One that OTP refuses, whatever the other arguments are.
    Unknown,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HttpPart {
    /// A request or status line.
    Start,
    Header,
}

pub struct DecodePacketCall {
    pub packet: PacketType,
    /// The packet type, the data and the options, which may be any terms.
    pub args: Vec<TypedExpr>,
    pub types: PacketTypes,
    /// The list of arguments that a failure in an actor reports.
    pub actor_arguments: Option<Type>,
}

/// The types that make up the result of a call.
pub struct PacketTypes {
    /// {:ok, packet, rest}
    pub success: Type,
    /// {:more, :undefined} and {:error, :invalid}
    pub atoms: Type,
    /// {:more, length}, where the packet tells its length.
    pub length: Option<Type>,
    pub http: Option<HttpTypes>,
}

/// The types of what a line of HTTP decodes to.
pub struct HttpTypes {
    pub packet: Type,
    /// A binary or a charlist.
    pub text: Type,
    /// {:http_error, line}
    pub error: Type,
    pub line: HttpLineTypes,
}

pub enum HttpLineTypes {
    Start {
        /// {:http_request, method, uri, version}
        request: Type,
        /// {:http_response, version, status, reason}
        response: Type,
        name: Type,
        uri: UriTypes,
    },
    Header {
        /// {:http_header, index, name, original name, value}
        field: Type,
        name: Type,
    },
}

/// The types of a request's target, other than an atom and plain text.
pub struct UriTypes {
    pub any: Type,
    /// {:abs_path, path}
    pub path: Type,
    /// {:absoluteURI, scheme, host, port, path}
    pub absolute: Type,
    pub port: Type,
    /// {:scheme, scheme, rest}
    pub scheme: Type,
}

impl Analyzer<'_> {
    pub(super) fn lower_decode_packet(
        &mut self,
        args: Vec<TypedExpr>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let packet = self.packet_type(&args[0]).ok_or_else(|| {
            self.reject(
                "EXN-UNSUPPORTED",
                "erlang.decode_packet/3 currently requires a literal packet type, which may be :raw, :line, :http, :http_bin, :httph, :httph_bin, 0, 1, 2 or 4",
                &args[0].span,
            )
        })?;
        if matches!(packet, PacketType::Http { .. }) {
            self.record_capability(Capability::HTTP_PACKET_DECODING, "erlang.decode_packet/3");
        }
        let actor_arguments = (self.retains_arguments()
            && args.iter().all(|arg| self.shapes.is_sendable(arg.ty)))
        .then(|| {
            let element = self.shapes.union(args.iter().map(|arg| arg.ty));
            self.shapes.list(Some(element))
        });
        let (result, types) = self.packet_types(packet);
        let call = DecodePacketCall {
            packet,
            args,
            types,
            actor_arguments,
        };
        Ok((result, ExprKind::DecodePacket(Box::new(call))))
    }

    /// The packet type that a term names, unless only the running program
    /// knows it or the compiler does not have it yet.
    fn packet_type(&self, term: &TypedExpr) -> Option<PacketType> {
        let http = |part, is_binary| PacketType::Http { part, is_binary };
        Some(match &term.kind {
            ExprKind::Integer(0) => PacketType::Raw,
            ExprKind::Integer(1) => PacketType::Length(1),
            ExprKind::Integer(2) => PacketType::Length(2),
            ExprKind::Integer(4) => PacketType::Length(4),
            ExprKind::Integer(_) | ExprKind::LargeInteger(_) => PacketType::Unknown,
            ExprKind::IntegerUnary(Unary::Negate, number)
                if matches!(number.kind, ExprKind::Integer(1..)) =>
            {
                PacketType::Unknown
            }
            ExprKind::Atom(name) => match name.as_str() {
                "raw" => PacketType::Raw,
                "line" => PacketType::Line,
                "http" => http(HttpPart::Start, false),
                "http_bin" => http(HttpPart::Start, true),
                "httph" => http(HttpPart::Header, false),
                "httph_bin" => http(HttpPart::Header, true),
                "asn1" | "cdr" | "fcgi" | "ssl_tls" | "sunrm" | "tpkt" => return None,
                _ => PacketType::Unknown,
            },
            _ => {
                let may_name_one = |ty: &Type| ty.is_atom() || ty.is_integer();
                let mut types = self.shapes.alternatives(&term.ty).iter();
                return (!types.any(may_name_one)).then_some(PacketType::Unknown);
            }
        })
    }

    fn packet_types(&mut self, packet: PacketType) -> (Type, PacketTypes) {
        let http = match packet {
            PacketType::Http { part, is_binary } => Some(self.http_types(part, is_binary)),
            _ => None,
        };
        let body = http.as_ref().map_or(Type::Binary, |http| http.packet);
        let success = self.shapes.tuple(vec![Type::ATOM, body, Type::Binary]);
        let atoms = self.shapes.tuple(vec![Type::ATOM, Type::ATOM]);
        let length = matches!(packet, PacketType::Length(_))
            .then(|| self.shapes.tuple(vec![Type::ATOM, Type::Integer]));
        let mut results = vec![(success, Some("ok")), (atoms, Some("more"))];
        // Raw data has no limit to exceed.
        if packet != PacketType::Raw {
            results.push((atoms, Some("error")));
        }
        results.extend(length.map(|length| (length, Some("more"))));
        let result = self.shapes.union_with_tags(results);
        let types = PacketTypes {
            success,
            atoms,
            length,
            http,
        };
        (result, types)
    }

    fn http_types(&mut self, part: HttpPart, is_binary: bool) -> HttpTypes {
        let text = if is_binary {
            Type::Binary
        } else {
            self.shapes.list(Some(Type::Integer))
        };
        // OTP has atoms for the names that it knows.
        let name = self.shapes.union([Type::ATOM, text]);
        let error = self.shapes.tuple(vec![Type::ATOM, text]);
        let failure = (error, Some("http_error"));
        let (packet, line) = match part {
            HttpPart::Start => {
                let version = self.shapes.tuple(vec![Type::Integer, Type::Integer]);
                let uri = self.uri_types(text);
                let request = vec![Type::ATOM, name, uri.any, version];
                let request = self.shapes.tuple(request);
                let response = vec![Type::ATOM, version, Type::Integer, text];
                let response = self.shapes.tuple(response);
                let packet = self.shapes.union_with_tags([
                    (request, Some("http_request")),
                    (response, Some("http_response")),
                    failure,
                ]);
                let line = HttpLineTypes::Start {
                    request,
                    response,
                    name,
                    uri,
                };
                (packet, line)
            }
            HttpPart::Header => {
                let field = vec![Type::ATOM, Type::Integer, name, text, text];
                let field = self.shapes.tuple(field);
                let packet = self.shapes.union_with_tags([
                    (field, Some("http_header")),
                    failure,
                    (Type::ATOM, None),
                ]);
                (packet, HttpLineTypes::Header { field, name })
            }
        };
        HttpTypes {
            packet,
            text,
            error,
            line,
        }
    }

    fn uri_types(&mut self, text: Type) -> UriTypes {
        let port = self.shapes.union([Type::ATOM, Type::Integer]);
        let path = self.shapes.tuple(vec![Type::ATOM, text]);
        let absolute = vec![Type::ATOM, Type::ATOM, text, port, text];
        let absolute = self.shapes.tuple(absolute);
        let scheme = self.shapes.tuple(vec![Type::ATOM, text, text]);
        let any = self.shapes.union_with_tags([
            (Type::ATOM, None),
            (text, None),
            (path, Some("abs_path")),
            (absolute, Some("absoluteURI")),
            (scheme, Some("scheme")),
        ]);
        UriTypes {
            any,
            path,
            absolute,
            port,
            scheme,
        }
    }
}
