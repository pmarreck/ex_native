//! Lower the caller's lookup and the child's claim and cleanup separately.
//! Only the key crosses the process boundary. Directory parameters retain
//! their module identity through the usual call specialization.
use super::{Analyzer, Diagnostic, ExprKind, FunctionId, TypedExpr, api::StartOptions};

pub struct Directory {
    pub probe: TypedExpr,
    pub claim: TypedExpr,
    pub release: TypedExpr,
}

impl Analyzer<'_> {
    pub(super) fn prepare_directory(
        &mut self,
        api: super::Api,
        options: &mut StartOptions,
    ) -> Result<(), Diagnostic> {
        let Some(name) = options.name.take() else {
            return Ok(());
        };
        if name.ty.is_atom() && api == super::Api::Elixir {
            options.name = Some(name);
            return Ok(());
        }
        let address_id = name.id.clone();
        let span = name.span.clone();
        let invalid = || {
            self.reject(
                "EXN-GENSERVER",
                match api {
                    super::Api::Erlang => "expected a local gen_server registration {:local, atom}, a global name or a via address with a known directory",
                    super::Api::Elixir => "expected an atom name, a global name or a via address with a known directory",
                },
                &span,
            )
        };
        // Inline addresses may name a directory through a specialized
        // receiver parameter. Forwarded addresses evaluate the full input
        // exactly once, then project the key without replaying effects.
        let (module, directory_span, key) =
            if name.first_tuple_atom() == Some("via") && matches!(name.kind, ExprKind::Tuple(_)) {
                let ExprKind::Tuple(fields) = name.kind else {
                    unreachable!()
                };
                let [_, directory, key]: [_; 3] = fields.try_into().map_err(|_| invalid())?;
                (
                    self.literal_module(&directory).ok_or_else(invalid)?,
                    directory.span,
                    key,
                )
            } else {
                let registration = self.shapes.registration(name.ty).ok_or_else(invalid)?;
                let directory = registration.directory.map(str::to_owned);
                if directory.is_none() && api != super::Api::Erlang {
                    return Err(invalid());
                }
                let key = TypedExpr {
                    id: format!("{}.key", address_id),
                    span: span.clone(),
                    ty: registration.key,
                    kind: ExprKind::Project {
                        projection: crate::analysis::Projection::TupleElement(registration.index),
                        value: Box::new(name),
                    },
                };
                let Some(module) = directory else {
                    options.name = Some(key);
                    return Ok(());
                };
                (module, span.clone(), key)
            };
        self.require_sendable(&key)?;
        let mut invoke = |operation: &str| {
            let input = TypedExpr {
                id: format!("{}.{}.key", address_id, operation),
                span: key.span.clone(),
                ty: key.ty,
                kind: ExprKind::ActorCallback,
            };
            let receiver = TypedExpr {
                id: format!("{}.{}.directory", address_id, operation),
                span: directory_span.clone(),
                ty: self.shapes.atom(&module),
                kind: ExprKind::Atom(module.clone()),
            };
            let args = vec![receiver, input];
            let helper = FunctionId::new("ExNative.Native.ServerRegistration", operation, 2);
            let (target, ty) = self.visit(&helper, &args, &span)?;
            Ok::<_, Diagnostic>(TypedExpr {
                id: format!("{}.{}", address_id, operation),
                span: span.clone(),
                ty,
                kind: ExprKind::Call(target, args),
            })
        };
        let probe = invoke("probe")?;
        let claim = invoke("claim")?;
        let release = invoke("release")?;
        let probe = self.raising_call(probe);
        if !probe.diverges()
            && !matches!(self.shapes.get(probe.ty), Some(crate::shapes::Shape::Tuple(fields)) if fields.len()==2)
        {
            return Err(self.reject(
                "EXN-GENSERVER",
                "cannot determine the directory lookup result",
                &span,
            ));
        }
        options.directory = Some(Box::new(Directory {
            probe,
            claim,
            release,
        }));
        options.name = Some(key);
        Ok(())
    }
}
