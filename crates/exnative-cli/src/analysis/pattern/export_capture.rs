//! A positive export check proves a finite set of valid remote captures.
//! Only fuse the two operations when the operands are identical and pure.
use super::{Analyzer, Clause, Diagnostic, Expr, ExprKind, FunctionId, Node, Type, pattern_atom};

fn operands<'a>(expr: &'a Expr, name: &str) -> Option<(u32, &'a str, u8)> {
    let Node::Call {
        module: Some(module),
        name: called,
        args,
    } = &expr.node
    else {
        return None;
    };
    if !(module == "erlang" && called == name
        || module == "Kernel" && called == "function_exported?" && name == "function_exported")
    {
        return None;
    }
    let [module, function, arity] = args.as_slice() else {
        return None;
    };
    let (Node::Variable { version }, Node::Atom { value, .. }, Node::Integer { decimal }) =
        (&module.node, &function.node, &arity.node)
    else {
        return None;
    };
    Some((*version, value, decimal.parse().ok()?))
}

impl Analyzer<'_> {
    pub(super) fn capture_export(
        &mut self,
        subject: &Expr,
        lowered: &mut super::TypedExpr,
        clauses: &[Clause],
        caller: &FunctionId,
        outer: &[(u32, Type)],
    ) -> Result<Option<(Type, ExprKind)>, Diagnostic> {
        let [yes, no] = clauses else { return Ok(None) };
        let Some(query) = operands(subject, "function_exported") else {
            return Ok(None);
        };
        if operands(&yes.body, "make_fun") != Some(query)
            || !yes.guards.is_empty()
            || !no.guards.is_empty()
            || !matches!(yes.patterns.as_slice(), [pat] if pattern_atom(pat) == Some("true"))
            || !matches!(no.patterns.as_slice(), [pat] if pattern_atom(pat) == Some("false") || matches!(pat.node, super::PatternNode::Wildcard))
        {
            return Ok(None);
        }
        // Reuse the checked arguments only for dynamic dispatch. A literal
        // receiver or an invalid argument already has a precise lowering.
        let ExprKind::Case {
            module_subject: Some(0),
            subjects,
            ..
        } = &mut lowered.kind
        else {
            return Ok(None);
        };
        let fallback = self.expression(&no.body, caller, outer)?;
        self.export_dispatch(
            std::mem::take(subjects),
            query.1,
            i64::from(query.2),
            Some((&yes.body.span, fallback)),
        )
        .map(Some)
    }
}

// A successful query only proves a fact for the matching clause body.
// Keep that fact on the current function's frame so nested cases and try
// expressions may use it but a sibling or another function cannot.
pub(super) fn checked(subject: &Expr, lowered: &super::TypedExpr) -> Option<(u32, String, usize)> {
    if !matches!(
        lowered.kind,
        ExprKind::Case {
            module_subject: Some(0),
            ..
        }
    ) {
        return None;
    }
    let (variable, name, arity) = operands(subject, "function_exported")?;
    Some((variable, name.to_owned(), arity.into()))
}
