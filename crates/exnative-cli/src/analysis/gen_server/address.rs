//! A pair can address a registered name on a node or a global key.
//! Function parameters and unions can hide which one until execution.
use super::{Analyzer, Api, Diagnostic, RequestKind, Shape, Type, TypedExpr};
use crate::analysis::Capability;

pub struct QualifiedAddress {
    pub disconnected: Option<Type>,
    pub malformed: Option<InvalidCall>,
}

pub struct InvalidCall {
    pub failure: Type,
    pub location: Type,
    pub file: Type,
}

impl Analyzer<'_> {
    pub(super) fn qualified_address(
        &mut self,
        destination: &TypedExpr,
        api: Api,
        kind: RequestKind,
        pid: Type,
    ) -> Result<Option<QualifiedAddress>, Diagnostic> {
        let mut qualified = false;
        let mut non_atom_key = false;
        for &target in self.shapes.alternatives(&destination.ty) {
            if target.is_atom() || self.shapes.same_repr(target, pid) {
                continue;
            }
            if let Some(Shape::Tuple(fields)) = self.shapes.get(target)
                && let [tag, key] = fields.as_slice()
                && tag.is_atom()
                && self.shapes.is_ets_term(*key)
            {
                qualified = true;
                non_atom_key |= !key.is_atom();
                continue;
            }
            return Err(self.reject(
                "EXN-GENSERVER",
                "expected a local PID or registered name",
                &destination.span,
            ));
        }
        if !qualified {
            return Ok(None);
        }
        self.record_capability(Capability::ACTOR_GLOBAL, kind.tag());
        let disconnected = (kind != RequestKind::Cast
            && !(api == Api::Elixir && kind == RequestKind::Stop))
            .then(|| self.shapes.tuple(vec![Type::ATOM, Type::ATOM]));
        // gen_server:call catches errors from gen:do_for_proc/2 and
        // exits with the error and stack inside its invocation frame.
        let malformed =
            (non_atom_key && api == Api::Erlang && kind == RequestKind::Call).then(|| {
                let (stack, location, file, _) = self.source_stack_layout(Type::Integer);
                let failure = self.shapes.tuple(vec![Type::ATOM, stack]);
                InvalidCall {
                    failure,
                    location,
                    file,
                }
            });
        Ok(Some(QualifiedAddress {
            disconnected,
            malformed,
        }))
    }
}
