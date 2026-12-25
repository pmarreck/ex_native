//! Format exit reasons without changing the terms delivered to monitors.
use super::{Representation, Type, case::value_text};
use crate::shapes::{Repr, Shape};
use std::fmt::Write;

pub(super) fn emit_transfer(rust: &mut String, repr: Representation<'_>) {
    let text = describe("&self.0", repr.transfer_type, repr);
    writeln!(
        rust,
        "impl TransferReason {{ fn exit_text(&self) -> String {{ {text} }} }}"
    )
    .unwrap();
}

pub(super) fn emit_server(rust: &mut String, repr: Representation<'_>) {
    let text = describe("&self.0", repr.actor_exit, repr);
    writeln!(
        rust,
        "impl ActorExitReason {{ fn exit_text(&self) -> String {{ {text} }} }}"
    )
    .unwrap();
    rust.push_str(
        "impl MatchExceptionTerm { fn match_exit_text(&self) -> String { match *self {\n",
    );
    for (index, &ty) in repr.match_exception_terms.iter().enumerate() {
        let text = describe("_term", ty, repr);
        writeln!(rust, "    Self::V{index}(ref _term) => {text},").unwrap();
    }
    rust.push_str("} } }\n");
}

fn describe(value: &str, ty: Type, repr: Representation<'_>) -> String {
    match repr.shapes.layout(ty) {
        (Repr::Atom, _) => format!("exit_atom_text(*({value}))"),
        (Repr::Shape(id), Some(Shape::Union(members))) => {
            let mut branches = format!("match {value} {{ ");
            for (index, &member) in members.iter().enumerate() {
                let text = describe("_reason", member, repr);
                write!(branches, "Shape{id}::V{index}(_reason) => {text}, ").unwrap();
            }
            branches.push('}');
            branches
        }
        (_, Some(Shape::Tuple(fields))) if fields.len() == 2 && fields[0].is_atom() => {
            let tail = format!("&({value}).1");
            let reason = format!("({value}).0");
            let detail = value_text(&tail, fields[1], repr);
            let ordinary = value_text(value, ty, repr);
            if let Some(Shape::Tuple(mfa)) = repr.shapes.get(fields[1])
                && let [module, function, args] = mfa.as_slice()
                && module.is_atom()
                && function.is_atom()
                && let Some(element) = repr.shapes.list_element(*args)
            {
                let arguments = element.map_or_else(
                    || r#""()".to_owned()"#.to_owned(),
                    |element| {
                        let item = value_text("_arg", element, repr);
                        format!(r#"inspect_sequence("(", ")", _mfa.2.iter().map(|_arg| {item}))"#)
                    },
                );
                return format!(
                    r#"{{ let _mfa = {tail}; let name = inspect_atom(_mfa.1);
                    format!("exited in: {{}}.{{}}{{}}\n    ** (EXIT) {{}}", inspect_atom(_mfa.0),
                        name.strip_prefix(':').unwrap_or(&name), {arguments}, exit_atom_text({reason})) }}"#
                );
            }
            format!(
                r#"match {reason} {{
                "bad_return_value" => format!("bad return value: {{}}", {detail}),
                "already_started" => format!("already started: {{}}", {detail}),
                "shutdown" => format!("shutdown: {{}}", {detail}),
                _ => {ordinary},
            }}"#
            )
        }
        _ => value_text(value, ty, repr),
    }
}
