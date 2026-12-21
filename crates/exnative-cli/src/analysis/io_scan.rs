use super::{
    Adapter, Analyzer, CaseClause, ExprKind, FunctionId, MatchCheck, MatchFailure, MatchStep,
    Target, Type, TypedExpr, pattern,
};
use crate::diagnostic::{Diagnostic, Span};
use crate::shapes::Shape;
use crate::wire::Function;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

fn scan_device() -> FunctionId {
    FunctionId::new("ExNative.Native.StringDevice", "scan_device", 4)
}

pub(super) fn actor_tuple_tags(
    target: Target,
    definitions: &BTreeMap<FunctionId, &Function>,
) -> Rc<BTreeMap<usize, BTreeSet<String>>> {
    if target != Target::Actor {
        return Rc::default();
    }
    Rc::new(pattern::tuple_tags_in_heads(definitions.values().copied()))
}

impl Analyzer<'_> {
    pub(super) fn dispatch_scan(
        &mut self,
        inputs: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let scan = scan_device();
        let request = &inputs[2];
        let layouts = self.shapes.alternatives(&request.ty).to_vec();
        if layouts.len() == 1 {
            return self.lower_call(scan, None, inputs, span);
        }
        // Specialize the entire scan to the chosen callback. A continuation
        // returned by one request never becomes input to another callback.
        let subject = |index: usize, ty, steps| TypedExpr {
            id: format!("{}.scan.request.{index}", request.id),
            span: inputs[index].span.clone(),
            ty,
            kind: ExprKind::CaseValue {
                subject: index,
                steps,
            },
        };
        let mut clauses = Vec::new();
        for (index, layout) in layouts.iter().copied().enumerate() {
            let args = inputs
                .iter()
                .enumerate()
                .map(|(position, input)| {
                    if position == 2 {
                        subject(position, layout, vec![MatchStep::Variant(index)])
                    } else {
                        subject(position, input.ty, Vec::new())
                    }
                })
                .collect();
            let (ty, kind) = self.lower_call(scan.clone(), None, args, span)?;
            clauses.push(CaseClause {
                checks: vec![MatchCheck::Variant {
                    value: subject(2, request.ty, Vec::new()),
                    member: index,
                    id: index,
                }],
                bindings: Vec::new(),
                guards: Vec::new(),
                body: TypedExpr {
                    id: format!("{}.scan.device.{index}", request.id),
                    span: span.clone(),
                    ty,
                    kind,
                },
            });
        }
        Ok(self.case_expression(inputs, clauses, true, MatchFailure::Unreachable))
    }

    pub(super) fn tuple_literal_layout(
        &mut self,
        caller: &FunctionId,
        items: &[TypedExpr],
    ) -> Type {
        let mut fields: Vec<_> = items.iter().map(|item| item.ty).collect();
        // A directory passed separately may have been specialized at the
        // caller. Preserve that fact when its address is forwarded again.
        if let [tag, directory, _] = items
            && matches!(&tag.kind, ExprKind::Atom(tag) if tag=="via")
        {
            if let Some(provider) = self.literal_module(directory) {
                fields[1] = self.shapes.atom(&provider);
            } else if let Some(provider) = self.configured_keyword_type(directory) {
                fields[1] = provider;
            }
        }
        // Keep the callback identity with the request as it passes through
        // ordinary send, receive, and tuple patterns. Its wire fields stay atoms.
        if matches!(items.len(), 5 | 6)
            && matches!(&items[0].kind, ExprKind::Atom(tag) if tag == "get_until")
            && let Some(module) = self.literal_module(&items[items.len() - 3])
            && let Some(function) = self.literal_module(&items[items.len() - 2])
        {
            self.shapes.io_scan_request(fields, module, function)
        } else if let Some(tag) = items.first().and_then(|first| self.literal_module(first))
            && self.refine_actor_tuple_tag(caller, items.len(), &tag)
        {
            self.shapes.tagged_tuple(fields, &tag)
        } else {
            self.shapes.tuple(fields)
        }
    }

    fn refine_actor_tuple_tag(&self, caller: &FunctionId, arity: usize, tag: &str) -> bool {
        // Enumerable's native reducer and continuation share a command
        // layout. Literal control tags must preserve that recursive layout.
        if arity == 2
            && matches!(tag, "cont" | "halt" | "suspend")
            && self
                .definitions
                .get(caller)
                .is_some_and(|function| function.native_helper)
        {
            return false;
        }
        self.actor_tuple_tags
            .get(&arity)
            .is_some_and(|tags| tags.contains(tag))
    }

    pub(super) fn call_scan_callback(
        &mut self,
        request: TypedExpr,
        continuation: TypedExpr,
        input: TypedExpr,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let layouts = self.shapes.alternatives(&request.ty).to_vec();
        let project = |subject, ty, steps| TypedExpr {
            id: format!("{}.scan.{subject}", request.id),
            span: span.clone(),
            ty,
            kind: ExprKind::CaseValue { subject, steps },
        };
        let atom_value = |shapes: &mut crate::shapes::Shapes, name: String, field| TypedExpr {
            id: format!("{}.scan.{field}", request.id),
            span: span.clone(),
            ty: shapes.atom(&name),
            kind: ExprKind::Atom(name),
        };
        let mut clauses = Vec::new();
        for (index, layout) in layouts.iter().copied().enumerate() {
            let Some((module, function)) = self.shapes.io_scan_callback(layout).cloned() else {
                return Err(self.reject(
                    "EXN-TYPE-UNRESOLVED",
                    "get_until needs a statically resolved callback module and function",
                    &request.span,
                ));
            };
            let Some(Shape::Tuple(fields)) = self.shapes.get(layout) else {
                unreachable!("an IO scan request is a tuple");
            };
            let args_index = fields.len() - 1;
            let args_type = fields[args_index];

            let mut checks = Vec::new();
            let mut path = Vec::new();
            if layouts.len() > 1 {
                checks.push(MatchCheck::Variant {
                    value: project(0, request.ty, Vec::new()),
                    member: index,
                    id: index,
                });
                path.push(MatchStep::Variant(index));
            }
            path.push(MatchStep::Field(args_index));
            let extra = project(0, args_type, path);
            let chunk = match &input.kind {
                ExprKind::Atom(atom) => atom_value(&mut self.shapes, atom.clone(), "input"),
                _ => project(2, input.ty, Vec::new()),
            };
            let (args_type, kind) = self.list_literal(
                vec![project(1, continuation.ty, Vec::new()), chunk],
                Some(Box::new(extra)),
            )?;
            let arguments = TypedExpr {
                id: format!("{}.scan.args", request.id),
                span: span.clone(),
                ty: args_type,
                kind,
            };
            self.record_adapter(Adapter::MfaApply);
            let module = atom_value(&mut self.shapes, module, "module");
            let function = atom_value(&mut self.shapes, function, "function");
            let (ty, kind) = self.apply_mfa(module, function, arguments, span)?;
            clauses.push(CaseClause {
                checks,
                bindings: Vec::new(),
                guards: Vec::new(),
                body: TypedExpr {
                    id: format!("{}.scan.callback.{index}", request.id),
                    span: span.clone(),
                    ty,
                    kind,
                },
            });
        }
        Ok(self.case_expression(
            vec![request, continuation, input],
            clauses,
            true,
            MatchFailure::Unreachable,
        ))
    }
}
