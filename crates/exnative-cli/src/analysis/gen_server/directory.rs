//! Lower the caller's lookup and the child's claim and cleanup separately.
//! Only the key crosses the process boundary. Directory parameters retain
//! their module identity through the usual call specialization.
use super::{Analyzer, Diagnostic, ExprKind, FunctionId, TypedExpr, api::StartOptions};

pub(in crate::analysis) enum Selector<'a> {
    Module(usize),
    Supervisor(usize, &'a super::Span),
    Registry,
    Via(usize),
}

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
    ) -> Option<&'static str> {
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
        Some(operation)
    }

    pub(in crate::analysis) fn lower_selected_directory(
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

impl Analyzer<'_> {
    fn literal_directory(&self, name: &TypedExpr) -> bool {
        matches!(&name.kind, ExprKind::Tuple(fields) if matches!(fields.as_slice(), [_, directory, _] if matches!(directory.kind,ExprKind::Atom(_))))
    }

    pub(in crate::analysis) fn lower_directory_call(
        &mut self,
        operation: &str,
        provider: super::Type,
        key: super::Type,
        args: Vec<TypedExpr>,
        span: &super::Span,
    ) -> Result<(super::Type, ExprKind), Diagnostic> {
        if let Some(name) = self.shapes.singleton_atom(provider)
            && (self.literal_directory(&args[0])
                || self.project.application_env.is_empty() && self.project.applications.is_empty())
        {
            return self.lower_selected_directory(operation, name.to_owned(), key, args, span);
        }
        self.select_server_module(
            provider,
            Selector::Via(0),
            args,
            |analyzer, module, inputs| {
                analyzer.lower_selected_directory(operation, module, key, inputs, span)
            },
        )
    }

    // Branch only over a proven finite set. Bind every argument before
    // testing the receiver, so effects and exits occur once in source order.
    pub(in crate::analysis) fn select_server_module(
        &mut self,
        provider: super::Type,
        selector: Selector<'_>,
        args: Vec<TypedExpr>,
        mut lower: impl FnMut(
            &mut Self,
            String,
            Vec<TypedExpr>,
        ) -> Result<(super::Type, ExprKind), Diagnostic>,
    ) -> Result<(super::Type, ExprKind), Diagnostic> {
        use crate::analysis::{CaseClause, Comparison, MatchCheck, MatchFailure, Projection, Type};
        let index = match selector {
            Selector::Module(i) | Selector::Supervisor(i, _) | Selector::Via(i) => i,
            Selector::Registry => 0,
        };
        let first = &args[index];
        let failure = match selector {
            Selector::Via(_) => "expected a known set of via directories",
            Selector::Supervisor(..) => "expected a supervisor callback module",
            Selector::Module(_) => "GenServer needs a literal callback module",
            Selector::Registry => "Registry.dispatch needs a known set of callback modules",
        };
        let names = self.shapes.exact_atoms(provider).cloned();
        // Supervisor needs a finite module set before lowering init/1.
        // Reuse the same projection for that check and the deferred proof.
        #[cfg(feature = "independent")]
        let projected = match selector {
            Selector::Via(_) => None,
            _ => self.callback_projection(first),
        };
        #[cfg(feature = "independent")]
        let unresolved = names.is_none() && projected.is_none();
        #[cfg(not(feature = "independent"))]
        let unresolved = names.is_none();
        if let Selector::Supervisor(_, span) = selector
            && unresolved
        {
            return Err(self.reject("EXN-SUPERVISOR", failure, span));
        }
        #[cfg(feature = "independent")]
        let written = if matches!(selector, Selector::Via(_)) {
            None
        } else {
            // Registry passes [module, function, extra...]. The callback
            // receives the entries followed by those extra arguments.
            let export = if matches!(selector, Selector::Registry) {
                self.shapes
                    .singleton_atom(args[1].ty)
                    .map(|name| (name.to_owned(), args.len() - 1))
            } else {
                None
            };
            self.written_callback(first, names.as_ref(), export, failure, projected)?
        };
        #[cfg(not(feature = "independent"))]
        let written = None;
        // Resolving a callback needs its definition before the final
        // receiver pass. A provisional branch set is verified there.
        let names = if written.is_some() {
            written
        } else {
            self.configured_receiver(first, &[])?;
            #[cfg(feature = "independent")]
            if self.project.runtime_loader.is_some() {
                self.check_configured_operand(first)?;
            }
            names
        };
        #[cfg(feature = "independent")]
        let names = if !matches!(selector, Selector::Via(_))
            && let Some(selected) = self.local_keyword_modules(first)
        {
            let owner = self
                .stack
                .last()
                .expect("server dispatch inside a function");
            self.env
                .local_dispatch
                .uses
                .entry((owner.instance.clone(), first.id.clone()))
                .or_default()
                .extend(selected.iter().cloned());
            Some(selected)
        } else {
            self.configured_server_modules(first, names, failure)?
        };
        let Some(names) = names else {
            let code = if matches!(selector, Selector::Registry) {
                "EXN-REGISTRY-UNSUPPORTED"
            } else {
                "EXN-GENSERVER"
            };
            return Err(self.reject(code, failure, &first.span));
        };
        #[cfg(feature = "independent")]
        let names = {
            let mut names = names;
            if !matches!(selector, Selector::Via(_)) {
                self.defer_map_callbacks(first, &mut names, failure)?;
            }
            names
        };
        let expr = |suffix: &str, ty, kind| TypedExpr {
            id: format!("{}.directory.{suffix}", first.id),
            span: first.span.clone(),
            ty,
            kind,
        };
        let input = |subject: usize| TypedExpr {
            id: format!("{}.input", args[subject].id),
            span: args[subject].span.clone(),
            ty: args[subject].ty,
            kind: ExprKind::CaseValue {
                subject,
                steps: Vec::new(),
            },
        };
        let mut clauses = Vec::with_capacity(names.len());
        for name in names {
            let selected = if let Selector::Via(position) = selector {
                expr(
                    "provider",
                    provider,
                    ExprKind::Project {
                        projection: Projection::TupleElement(1),
                        value: Box::new(input(position)),
                    },
                )
            } else {
                input(index)
            };
            let literal = expr(
                "name",
                self.shapes.atom(&name),
                ExprKind::Atom(name.clone()),
            );
            let check = expr(
                "matches",
                Type::ATOM,
                ExprKind::Compare(
                    Comparison::ExactEqual,
                    Box::new(selected),
                    Box::new(literal),
                ),
            );
            let (ty, kind) = lower(self, name, (0..args.len()).map(input).collect())?;
            clauses.push(CaseClause {
                checks: vec![MatchCheck::Predicate(check)],
                bindings: Vec::new(),
                guards: Vec::new(),
                body: expr("branch", ty, kind),
            });
        }
        let receiver = Some(index);
        Ok(self.case_with_receiver(args, clauses, true, MatchFailure::Unreachable, receiver))
    }
}

impl Analyzer<'_> {
    pub(super) fn start_with_directory(
        &mut self,
        module: TypedExpr,
        argument: TypedExpr,
        mut options: StartOptions,
        api: super::Api,
        relation: super::api::Relation,
        span: &super::Span,
    ) -> Result<(super::Type, ExprKind), Diagnostic> {
        // The callback can be a field in a mixed keyword list. Preserve
        // its storage layout and select only proven module values. A via
        // tuple is a registration address, never a callback module.
        #[cfg(feature = "independent")]
        let local = self.local_keyword_modules(&module).is_some();
        #[cfg(not(feature = "independent"))]
        let local = false;
        if self.literal_module(&module).is_none()
            && (local
                || self.shapes.exact_atoms(module.ty).is_some()
                || cfg!(feature = "independent")
                    && !self.env.cells.is_empty()
                    && self
                        .shapes
                        .alternatives(&module.ty)
                        .iter()
                        .any(|ty| ty.is_atom()))
        {
            return self.select_callback(module, argument, options, api, relation, span);
        }
        let multiple = options.name.as_ref().and_then(|name| {
            let (provider, _) = self.shapes.via_layout(name.ty)?;
            let choices = self.shapes.exact_atoms(provider);
            // Bind a configured address exactly once, including when its
            // directory is statically unique. A selected case input has
            // already passed through this step.
            let configured = !self.literal_directory(name)
                && !matches!(name.kind, ExprKind::CaseValue { .. })
                && (!self.project.application_env.is_empty()
                    || !self.project.applications.is_empty());
            (choices.is_none_or(|names| names.len() > 1) || configured).then_some(provider)
        });
        let mixed = options
            .name
            .as_ref()
            .is_some_and(|name| self.shapes.alternatives(&name.ty).len() > 1);
        if !mixed && multiple.is_none() {
            self.prepare_directory(api, &mut options)?;
            return self.in_child_process(|child| {
                child.gen_server_start(module, argument, options, api, relation, span)
            });
        };
        let Some(callback) = self.literal_module(&module) else {
            return Err(self.reject(
                "EXN-GENSERVER",
                "GenServer needs a literal callback module",
                &module.span,
            ));
        };

        // Erlang passes the address first. In Elixir the init argument
        // precedes the options, which keep their own source order.
        let mut operands = vec![argument];
        let first = options.timeout_first;
        if let Some(timeout) = options.timeout {
            operands.push(timeout);
        }
        let index = if api == super::Api::Erlang {
            0
        } else if first {
            2
        } else {
            1
        };
        operands.insert(index, options.name.expect("registration address"));
        let start = |analyzer: &mut Self, mut values: Vec<TypedExpr>| {
            let address = values.remove(index);
            let argument = values.remove(0);
            let options = StartOptions {
                name: Some(address),
                timeout: values.pop(),
                timeout_first: first,
                directory: None,
            };
            let module = TypedExpr {
                id: module.id.clone(),
                span: module.span.clone(),
                ty: module.ty,
                kind: ExprKind::Atom(callback.clone()),
            };
            analyzer.start_with_directory(module, argument, options, api, relation, span)
        };
        if let Some(provider) = multiple {
            return self.select_server_module(
                provider,
                Selector::Via(index),
                operands,
                |analyzer, name, mut values| {
                    values[index].ty = analyzer.shapes.selected_directory(values[index].ty, &name);
                    start(analyzer, values)
                },
            );
        }
        self.dispatch_addresses(index, operands, start)
    }
}
