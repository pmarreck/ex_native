//! `case :ets.info(table)` that only asks whether the table exists.
//!
//! info/1 returns a list of metadata that has no native form yet, so other
//! uses of it are refused. A `case` that tells `:undefined` from anything
//! else never reads the list, and needs no part of it.
use super::super::Analyzer;
use super::super::ets::EtsOperation;
use super::{PatternNode, pattern_atom};
use crate::analysis::{Diagnostic, FunctionId, Type, TypedExpr};
use crate::wire::{Clause, Expr, Node};

fn asks_only_for_existence(clauses: &[Clause]) -> bool {
    let any = |clause: &Clause| matches!(clause.patterns.as_slice(), [pattern] if matches!(pattern.node, PatternNode::Wildcard));
    let undefined = |clause: &Clause| matches!(clause.patterns.as_slice(), [pattern] if pattern_atom(pattern) == Some("undefined"));
    clauses.iter().all(|clause| clause.guards.is_empty() && (any(clause) || undefined(clause)))
        // Without a clause for the list, its CaseClauseError would hold it.
        && clauses.last().is_some_and(any)
}

impl Analyzer<'_> {
    pub(super) fn table_existence(
        &mut self,
        subject: &Expr,
        clauses: &[Clause],
        caller: &FunctionId,
        outer: &[(u32, Type)],
    ) -> Result<Option<TypedExpr>, Diagnostic> {
        let Node::Call { module, name, args } = &subject.node else {
            return Ok(None);
        };
        let [table] = args.as_slice() else {
            return Ok(None);
        };
        if module.as_deref() != Some("ets") || name != "info" || !asks_only_for_existence(clauses) {
            return Ok(None);
        }
        let table = self.expression(table, caller, outer)?;
        let (ty, kind) = self.lower_ets(EtsOperation::Exists, vec![table], &subject.span)?;
        self.retain_builtin_arguments(&kind);
        Ok(Some(TypedExpr {
            id: subject.id.clone(),
            span: subject.span.clone(),
            ty,
            kind,
        }))
    }
}
