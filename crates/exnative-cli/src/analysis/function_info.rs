use super::{Adapter, Analyzer, CaseClause, ExprKind, MatchCheck, MatchFailure, Type, TypedExpr};
use crate::diagnostic::{Diagnostic, Span};
use crate::shapes::Shape;

#[derive(Clone, Copy)]
pub(super) enum CallableInfo {
    Mfa,
    Module,
    Name,
    Kind,
}

impl Analyzer<'_> {
    pub(super) fn lower_function_field(
        &mut self,
        function: TypedExpr,
        field: TypedExpr,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let selection = match &field.kind {
            ExprKind::Atom(name) if name == "arity" => None,
            ExprKind::Atom(name) if name == "module" => Some(CallableInfo::Module),
            ExprKind::Atom(name) if name == "name" => Some(CallableInfo::Name),
            ExprKind::Atom(name) if name == "type" => Some(CallableInfo::Kind),
            _ => {
                return Err(self.reject(
                    "EXN-CALL",
                    "native function info supports literal :arity, :module, :name, and :type",
                    &field.span,
                ));
            }
        };
        if let Some(selection) = selection {
            return self.lower_callable_info(function, selection, span);
        }
        let arities = self
            .shapes
            .alternatives(&function.ty)
            .iter()
            .map(|&ty| {
                self.shapes
                    .function_arity(ty)
                    .map(|arity| arity as i64)
                    .ok_or_else(|| {
                        self.reject(
                            "EXN-CALL",
                            "invocation requires function values for all alternatives",
                            &function.span,
                        )
                    })
            })
            .collect::<Result<_, _>>()?;
        let count = TypedExpr {
            id: format!("{}.arity", function.id),
            span: function.span.clone(),
            ty: Type::Integer,
            kind: ExprKind::FunctionArity(Box::new(function), arities),
        };
        Ok((
            self.shapes.tuple(vec![field.ty, Type::Integer]),
            ExprKind::Tuple(vec![field, count]),
        ))
    }

    pub(super) fn lower_callable_info(
        &mut self,
        function: TypedExpr,
        info: CallableInfo,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let alternatives = self.shapes.alternatives(&function.ty).to_vec();
        let expression = |suffix: &str, ty, kind| TypedExpr {
            id: format!("{}.function_info.{suffix}", function.id),
            span: span.clone(),
            ty,
            kind,
        };
        let mut clauses = Vec::new();
        for (member, &layout) in alternatives.iter().enumerate() {
            let (ty, kind) = match self.callable_info(layout, info, span)? {
                Some(fields) => {
                    let ty = self
                        .shapes
                        .tuple(fields.iter().map(|(ty, _)| *ty).collect());
                    let items = fields
                        .into_iter()
                        .enumerate()
                        .map(|(index, (ty, field))| {
                            expression(&format!("{member}.{index}"), ty, field)
                        })
                        .collect();
                    (ty, ExprKind::Tuple(items))
                }
                None => {
                    let badarg = self.shapes.atom("badarg");
                    self.lower_adapter(
                        Adapter::ErlangError,
                        vec![expression(
                            "badarg",
                            badarg,
                            ExprKind::Atom("badarg".into()),
                        )],
                        span,
                    )?
                }
            };
            let checks = if alternatives.len() == 1 {
                Vec::new()
            } else {
                vec![MatchCheck::Variant {
                    value: expression(
                        "value",
                        function.ty,
                        ExprKind::CaseValue {
                            subject: 0,
                            steps: Vec::new(),
                        },
                    ),
                    member,
                    id: 0,
                }]
            };
            clauses.push(CaseClause {
                checks,
                bindings: Vec::new(),
                guards: Vec::new(),
                body: expression(&member.to_string(), ty, kind),
            });
        }
        Ok(self.case_expression(vec![function], clauses, true, MatchFailure::Unreachable))
    }

    fn callable_info(
        &mut self,
        ty: Type,
        info: CallableInfo,
        span: &Span,
    ) -> Result<Option<Vec<(Type, ExprKind)>>, Diagnostic> {
        let missing = || {
            self.reject(
                "EXN-CALL",
                "native function info requires a verified function identity",
                span,
            )
        };
        let (id, name, arity, remote) = match self.shapes.get(ty) {
            Some(Shape::Function { id, remote, .. }) => {
                (id, Some(id.name.as_str()), id.arity, *remote)
            }
            Some(Shape::Closure { id, captures, .. }) => {
                let name = self
                    .definitions
                    .get(id)
                    .and_then(|definition| definition.stack_origin.as_ref())
                    .map(|origin| origin.name.as_str());
                (id, name, id.arity - captures.len(), false)
            }
            _ if self.shapes.function_arity(ty).is_some() => return Err(missing()),
            _ => return Ok(None),
        };
        let module = || {
            self.shapes
                .function_module(ty)
                .or_else(|| self.definitions.get(id)?.module_atom.as_deref())
                .ok_or_else(missing)
        };
        let atom = |name: &str| (Type::ATOM, ExprKind::Atom(name.to_owned()));
        let fields = match info {
            CallableInfo::Mfa => vec![
                atom(module()?),
                atom(name.ok_or_else(missing)?),
                (Type::Integer, ExprKind::Integer(arity as i64)),
            ],
            CallableInfo::Module => vec![atom("module"), atom(module()?)],
            CallableInfo::Name => vec![atom("name"), atom(name.ok_or_else(missing)?)],
            CallableInfo::Kind => vec![
                atom("type"),
                atom(if remote { "external" } else { "local" }),
            ],
        };
        Ok(Some(
            fields
                .into_iter()
                .map(|(ty, kind)| {
                    let ty = if let ExprKind::Atom(name) = &kind {
                        self.shapes.atom(name)
                    } else {
                        ty
                    };
                    (ty, kind)
                })
                .collect(),
        ))
    }
}
