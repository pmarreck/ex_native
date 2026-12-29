//! The :inet calls between addresses and their text. They do no I/O, so both
//! targets have them.
use super::tcp::IpFamily;
use super::{Analyzer, ExprKind, Type, TypedExpr};
use crate::analysis::Capability;

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub enum InetTextOperation {
    /// Reads an address of a family, or of either one.
    Parse {
        family: Option<IpFamily>,
        strict: bool,
    },
    Format,
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub struct InetTextAdapter {
    pub operation: InetTextOperation,
    pub name: &'static str,
}

impl InetTextAdapter {
    pub fn resolve(name: &str, arity: usize) -> Option<Self> {
        use InetTextOperation::{Format, Parse};
        use IpFamily::{Inet, Inet6};
        if arity != 1 {
            return None;
        }
        let parse = |family, strict| Parse { family, strict };
        let (operation, name) = match name {
            "parse_address" => (parse(None, false), "inet.parse_address/1"),
            "parse_strict_address" => (parse(None, true), "inet.parse_strict_address/1"),
            "parse_ipv4_address" => (parse(Some(Inet), false), "inet.parse_ipv4_address/1"),
            "parse_ipv4strict_address" => {
                (parse(Some(Inet), true), "inet.parse_ipv4strict_address/1")
            }
            "parse_ipv6_address" => (parse(Some(Inet6), false), "inet.parse_ipv6_address/1"),
            "parse_ipv6strict_address" => {
                (parse(Some(Inet6), true), "inet.parse_ipv6strict_address/1")
            }
            "ntoa" => (Format, "inet.ntoa/1"),
            _ => return None,
        };
        Some(Self { operation, name })
    }

    pub fn capability(self) -> Capability {
        match self.operation {
            InetTextOperation::Parse { .. } => Capability::INET_ADDRESS_PARSING,
            InetTextOperation::Format => Capability::INET_ADDRESS_FORMATTING,
        }
    }

    /// The families of the addresses that the call may find.
    fn families(self) -> Vec<IpFamily> {
        match self.operation {
            InetTextOperation::Parse {
                family: Some(family),
                ..
            } => vec![family],
            _ => vec![IpFamily::Inet, IpFamily::Inet6],
        }
    }
}

pub struct InetTextCall {
    pub operation: InetTextOperation,
    /// The only argument, which may be any term.
    pub args: Vec<TypedExpr>,
    /// The tuple that stands for an address, or a union of both sizes.
    pub address: Type,
    pub success: Type,
    pub error: Type,
}

impl Analyzer<'_> {
    pub(super) fn lower_inet_text(
        &mut self,
        adapter: InetTextAdapter,
        args: Vec<TypedExpr>,
    ) -> (Type, ExprKind) {
        let address = self.ip_tuple(&adapter.families());
        let error = self.shapes.tuple(vec![Type::ATOM, Type::ATOM]);
        let (success, tag) = match adapter.operation {
            InetTextOperation::Parse { .. } => {
                (self.shapes.tuple(vec![Type::ATOM, address]), Some("ok"))
            }
            InetTextOperation::Format => (self.shapes.list(Some(Type::Integer)), None),
        };
        let result = self
            .shapes
            .union_with_tags([(success, tag), (error, Some("error"))]);
        let call = InetTextCall {
            operation: adapter.operation,
            args,
            address,
            success,
            error,
        };
        (result, ExprKind::InetText(call))
    }
}
