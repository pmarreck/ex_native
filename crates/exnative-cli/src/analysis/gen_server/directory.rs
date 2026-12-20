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
pub(crate) fn directory_operation(module: &str, name: &str, arity: usize) -> Option<&'static str> {
    match (module, name, arity) {
        ("Elixir.GenServer", "whereis", 1) => Some("resolve"),
        ("Elixir.GenServer", "call", 2 | 3) => Some("call"),
        ("gen_server", "call", 2 | 3) => Some("erlang_call"),
        ("gen_server", "send_request", 2 | 4) => Some("send_request"),
        ("Elixir.GenServer", "stop", 1..=3) => Some("stop"),
        ("gen_server", "stop", 1 | 3) => Some("erlang_stop"),
        ("Elixir.GenServer" | "gen_server", "cast", 2) => Some("cast"),
        _ => None,
    }
}

impl Analyzer<'_> {
    // Direct tuple syntax is handled during source lowering. When the
    // address arrives through a parameter its protocol is first known here.
    pub(in crate::analysis) fn forwarded_directory_operation(
        &self,
        id: &FunctionId,
        args: &[TypedExpr],
    ) -> Option<(&'static str, String, super::Type)> {
        let module = match id.module.as_str() {
            "GenServer" => "Elixir.GenServer",
            "gen_server" => "gen_server",
            _ => return None,
        };
        let operation = directory_operation(module, &id.name, id.arity)?;
        #[cfg(feature = "independent")]
        if self.project.source_modules.contains(module) {
            return None;
        }
        if self.definitions.get(id).is_some_and(|f| !f.native_helper) {
            return None;
        }
        let registration = self.shapes.registration(args.first()?.ty)?;
        if registration.index != 2 {
            return None;
        }
        Some((
            operation,
            registration.directory?.to_owned(),
            registration.key,
        ))
    }

    pub(in crate::analysis) fn lower_directory_call(
        &mut self,
        operation: &str,
        module: String,
        key: super::Type,
        mut args: Vec<TypedExpr>,
        span: &super::Span,
    ) -> Result<(super::Type, ExprKind), Diagnostic> {
        let address = args.remove(0);
        let directory = TypedExpr {
            id: format!("{}.directory", address.id),
            span: address.span.clone(),
            ty: self.shapes.atom(&module),
            kind: ExprKind::Atom(module),
        };
        let input = TypedExpr {
            id: format!("{}.key", address.id),
            span: address.span.clone(),
            ty: key,
            kind: ExprKind::Project {
                projection: crate::analysis::Projection::TupleElement(2),
                value: Box::new(address),
            },
        };
        args.splice(0..0, [directory, input]);
        let target = FunctionId::new("ExNative.Native.ServerDirectory", operation, args.len());
        let adapter = self.resolve_call(&target, true, span)?;
        self.lower_call(target, adapter, args, span)
    }
}
