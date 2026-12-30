//! Optional runtime support for an atom raised with a supplied stack.
//! Ordinary erlang:error/1 sites already have a static call identity.
use super::{ExprKind, Program};
use crate::analysis::RaiseOrigin;

pub(super) fn needed(program: &Program) -> bool {
    program
        .functions
        .values()
        .map(|function| &function.body)
        .chain(program.message_inspections.values())
        .any(|body| {
            let mut found = false;
            body.walk(&mut |value| {
                if let ExprKind::ErlangAtomRaise { origin, .. } = &value.kind {
                    found |= match origin {
                        RaiseOrigin::Call(_) => false,
                        RaiseOrigin::Caught | RaiseOrigin::Forwarded => true,
                    };
                }
            });
            found
        })
}

pub(super) const VARIANT: &str = r#"    // Unlike an ordinary erlang:error/1 site, a supplied trace may be
    // empty, or begin with a different function on each execution.
    TracedAtom {
        reason: &'static str,
        identity: Option<Box<(&'static str, &'static str, i64)>>,
    },
"#;

pub(super) const CLASS: &str = r#"            Self::TracedAtom { reason, .. } => match *reason {
                "function_clause" => "FunctionClauseError",
                "undef" => "UndefinedFunctionError",
                other => return Self::normalize_plain_atom(other).map_or(Some("ErlangError"), |error|error.class()),
            },
"#;

pub(super) const DISPLAY: &str = r#"            Self::TracedAtom { reason, identity } => match (*reason, identity.as_deref()) {
                ("undef", Some((module, name, arity))) => write!(formatter, "** (UndefinedFunctionError) {}", undefined_function_message(module, name, &arity.to_string(), "nil")),
                ("undef", None) => formatter.write_str("** (UndefinedFunctionError) undefined function"),
                ("function_clause", Some((module, name, arity))) => write!(formatter, "** (FunctionClauseError) no function clause matching in {}.{}/{arity}", inspect_atom(module), atom_function_name(name)),
                ("function_clause", None) => formatter.write_str("** (FunctionClauseError) no function clause matches"),
                _ => match Self::normalize_plain_atom(reason) {
                    Some(error) => std::fmt::Display::fmt(&error, formatter),
                    None => write!(formatter, "** (ErlangError) Erlang error: {}", inspect_atom(reason)),
                },
            },
"#;

pub(super) const REASON: &str = r#" | Self::TracedAtom { reason, .. }"#;

pub(super) const PLAIN: &str = r#"            "badarg" => Self::BifArgument(""),
            "badarith" => Self::Arithmetic,
            "system_limit" => Self::SystemLimit,
            "cond_clause" => Self::CondClause,
"#;

pub(super) const SERVER: &str = r#"            Self::TracedAtom { reason, .. } if self.class() == Some("ErlangError") => format!("** (stop) {}", crate::exit_atom_text(reason)),
"#;

pub(super) fn helpers(enabled: bool) -> String {
    if !enabled {
        return String::new();
    }
    format!(
        r#"    fn normalize_plain_atom(reason: &str) -> Option<Self> {{
        Some(match reason {{
{PLAIN}            _ => return None,
        }})
    }}

    fn traced_identity(&self, expected: &str) -> Option<(&'static str, &'static str, Option<i64>)> {{
        match self.source_error() {{
            Self::TracedAtom {{ reason, identity }} if *reason == expected =>
                Some(identity.as_deref().map_or(("nil", "nil", None), |&(m, f, a)| (m, f, Some(a)))),
            _ => None,
        }}
    }}

"#
    )
}
