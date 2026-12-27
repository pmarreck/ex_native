//! Calls that always raise, and whether they leave a frame of their caller.
//!
//! The BEAM compiler removes the code after a call when it proves that the
//! function never returns. The call is then in tail position and leaves no
//! frame. It proves that for functions of the same module only, and not for a
//! map field that is missing, since it does not follow the keys of a map.
use super::{Analyzer, BTreeSet, DotFieldAccess, ExprKind, FunctionId, Type, TypedExpr};

mod source;

impl Analyzer<'_> {
    /// Whether the BEAM compiler knows that the function never returns for
    /// arguments of the types that rule out what is in `impossible`.
    pub(super) fn beam_proves_function(
        &self,
        id: &FunctionId,
        impossible: &BTreeSet<String>,
    ) -> bool {
        source::never_returns(id, impossible, self.definitions)
    }

    /// Notes that the patterns of a clause or match cannot match the types
    /// here, by the id of the body or the value.
    pub(super) fn note_impossible(&mut self, id: &str) {
        if let Some(frame) = self.stack.last_mut() {
            frame.impossible.insert(id.to_owned());
        }
    }

    /// Whether the BEAM compiler knows that `body`, in `module`, always
    /// raises.
    fn beam_proves_no_return(&self, body: &TypedExpr, module: &str) -> bool {
        let mut proven = body.diverges();
        body.walk(&mut |expression| match &expression.kind {
            ExprKind::MapField { members, .. } => {
                proven &= !members.iter().all(|member| {
                    matches!(member, DotFieldAccess::Missing | DotFieldAccess::BadMap)
                });
            }
            ExprKind::Block(items) => {
                if let [.., call, last] = items.as_slice()
                    && matches!(last.kind, ExprKind::Unreachable)
                    && let ExprKind::Call(target, _) = &call.kind
                {
                    proven &= self.lowered.get(target).is_some_and(|function| {
                        function.beam_proves_no_return && function.origin.module == module
                    });
                }
            }
            _ => {}
        });
        proven
    }

    /// The parts of a call, a tuple or a list, which run in this order. If one
    /// always raises, the later ones and the whole never happen: `Err` has
    /// the statements that are left then.
    pub(super) fn unless_raises(
        &self,
        mut parts: Vec<TypedExpr>,
    ) -> Result<Vec<TypedExpr>, Vec<TypedExpr>> {
        let Some(position) = parts.iter().position(TypedExpr::diverges) else {
            return Ok(parts);
        };
        parts.truncate(position + 1);
        let raises = parts.pop().expect("the part that raises");
        parts.push(self.before_rest(raises));
        Err(parts)
    }

    /// What `unless_raises` left, as an expression.
    pub(super) fn raising(statements: Vec<TypedExpr>) -> (Type, ExprKind) {
        let ty = statements.last().expect("the part that raises").ty;
        (ty, ExprKind::Block(statements))
    }

    /// `raises`, which always raises, in the place of source code that has
    /// more to run after it. Unless BEAM removes that code as well, a call
    /// in it is in no tail position.
    pub(super) fn before_rest(&self, raises: TypedExpr) -> TypedExpr {
        if self.beam_proves_no_return(&raises, &self.stack_origin().module) {
            return raises;
        }
        let marker = TypedExpr {
            id: format!("{}.rest", raises.id),
            span: raises.span.clone(),
            ty: raises.ty,
            kind: ExprKind::Unreachable,
        };
        TypedExpr {
            id: format!("{}.before-rest", raises.id),
            span: raises.span.clone(),
            ty: raises.ty,
            kind: ExprKind::Block(vec![raises, marker]),
        }
    }
}
