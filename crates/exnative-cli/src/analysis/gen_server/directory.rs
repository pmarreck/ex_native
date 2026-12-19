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
        options: &mut StartOptions,
    ) -> Result<(), Diagnostic> {
        if !options
            .name
            .as_ref()
            .is_some_and(|name| name.first_tuple_atom() == Some("via"))
        {
            return Ok(());
        }
        let name = options.name.take().expect("via name");
        let invalid = || {
            self.reject(
                "EXN-GENSERVER",
                "expected {:via, directory, key} with a known directory",
                &name.span,
            )
        };
        let ExprKind::Tuple(fields) = name.kind else {
            return Err(invalid());
        };
        let [_, directory, key]: [_; 3] = fields.try_into().map_err(|_| invalid())?;
        let module = self.literal_module(&directory).ok_or_else(invalid)?;
        self.require_sendable(&key)?;
        let mut invoke = |operation: &str| {
            let input = TypedExpr {
                id: format!("{}.{}.key", name.id, operation),
                span: key.span.clone(),
                ty: key.ty,
                kind: ExprKind::ActorCallback,
            };
            let receiver = TypedExpr {
                id: format!("{}.{}.directory", name.id, operation),
                span: directory.span.clone(),
                ty: directory.ty,
                kind: ExprKind::Atom(module.clone()),
            };
            let args = vec![receiver, input];
            let helper = FunctionId::new("ExNative.Native.ServerRegistration", operation, 2);
            let (target, ty) = self.visit(&helper, &args, &name.span)?;
            Ok::<_, Diagnostic>(TypedExpr {
                id: format!("{}.{}", name.id, operation),
                span: name.span.clone(),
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
                &name.span,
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
