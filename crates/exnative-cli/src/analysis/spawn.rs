//! Spawn and hibernate evaluate the arguments in the caller. An actor
//! entry invokes the target in the child or on waking in the same process.
use super::{
    ActorSpawnMode, ActorSpawnSettings, Analyzer, Diagnostic, ExprKind, FunctionId, Shape, Span,
    SpawnSignal, Type, TypedExpr, known_spawn_monitor,
};
use crate::analysis::Capability;

pub struct Entry {
    pub module: String,
    pub name: String,
    pub arity: Option<usize>,
}

impl Analyzer<'_> {
    // A process started by a load callback may run on either side of
    // runtime.exs. It can use neither the callback's initial constants nor
    // the entry's post-boot constants. Keep the loader's full cell layout
    // and give calls in this process their own specializations.
    pub(super) fn in_child_process<T>(&mut self, lower: impl FnOnce(&mut Self) -> T) -> T {
        let previous = self.startup_child;
        self.startup_child = self.stack.first().is_some_and(|frame| {
            self.project.startup_phase(&frame.source) != super::StartupPhase::Running
        });
        let result = lower(self);
        self.startup_child = previous;
        result
    }

    pub(super) fn actor_entry(
        &mut self,
        mut args: impl Iterator<Item = TypedExpr>,
        span: &Span,
        spawn: Option<(ActorSpawnMode, bool)>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let module = args.next().expect("actor entry module");
        let function = args.next().expect("actor entry function");
        let inputs = args.next().expect("actor entry arguments");
        let entry = self
            .literal_module(&module)
            .zip(self.literal_module(&function))
            .map(|(module, name)| {
                let arity = match &inputs.kind {
                    ExprKind::List { items, tail: None } => Some(items.len()),
                    _ => None,
                };
                Box::new(Entry {
                    module,
                    name,
                    arity,
                })
            });
        let (callback, ty, kind) = if spawn.is_some() {
            self.in_child_process(|child| child.actor_mfa(module, function, inputs, span, true))?
        } else {
            self.actor_mfa(module, function, inputs, span, false)?
        };
        if let Some((mode, options)) = spawn {
            let (result, mut spawned) = self.spawn_body(
                callback,
                mode,
                options.then(|| (args.next().expect("spawn options"), 4)),
                span,
                ty,
                kind,
            )?;
            let ExprKind::ActorSpawn { entry: initial, .. } = &mut spawned else {
                unreachable!()
            };
            *initial = Some(entry.expect("resolved actor entry"));
            return Ok((result, spawned));
        }
        let body = TypedExpr {
            id: format!("{}.woken", callback.id),
            span: span.clone(),
            ty,
            kind,
        };
        Ok((
            Type::ATOM,
            ExprKind::ActorHibernate {
                callback: Box::new(callback),
                body: Box::new(body),
            },
        ))
    }

    fn actor_mfa(
        &mut self,
        module: TypedExpr,
        function: TypedExpr,
        arguments: TypedExpr,
        span: &Span,
        spawning: bool,
    ) -> Result<(TypedExpr, Type, ExprKind), Diagnostic> {
        if let (ExprKind::Atom(owner), ExprKind::Atom(name), ExprKind::List { tail: None, .. }) =
            (&module.kind, &function.kind, &arguments.kind)
        {
            let ExprKind::List { items, .. } = arguments.kind else {
                unreachable!()
            };
            let target = FunctionId::new(&self.project.module_id(owner), name, items.len());
            self.resolve_call(&target, true, span)?;
            let (ty, kind) = if items.is_empty() {
                (self.shapes.function(target, true), ExprKind::FunctionRef)
            } else {
                let captures = items.iter().map(|item| item.ty).collect();
                (
                    self.shapes.closure(target, captures, Default::default()),
                    ExprKind::Tuple(items),
                )
            };
            let callback = TypedExpr {
                ty,
                kind,
                ..arguments
            };
            if spawning {
                self.require_sendable(&callback)?;
            }
            let (ty, kind) = self.actor_callback_body(&callback, span)?;
            return Ok((callback, ty, kind));
        }
        let (Some(owner), Some(name)) =
            (self.literal_module(&module), self.literal_module(&function))
        else {
            return Err(self.reject(
                "EXN-CALL",
                if spawning {
                    "native module/function spawning requires a literal module, function, and proper argument list"
                } else {
                    "hibernate requires a resolved module and function"
                },
                span,
            ));
        };
        if spawning {
            self.require_sendable(&arguments)?;
        }
        let input = TypedExpr {
            id: arguments.id.clone(),
            span: arguments.span.clone(),
            ty: arguments.ty,
            kind: ExprKind::ActorCallback,
        };
        let (ty, kind) = self.apply_mfa(
            TypedExpr {
                kind: ExprKind::Atom(owner),
                id: module.id.clone(),
                span: module.span.clone(),
                ty: module.ty,
            },
            TypedExpr {
                kind: ExprKind::Atom(name),
                id: function.id.clone(),
                span: function.span.clone(),
                ty: function.ty,
            },
            input,
            span,
        )?;
        let callback = TypedExpr {
            id: arguments.id.clone(),
            span: arguments.span.clone(),
            ty: arguments.ty,
            kind: ExprKind::Block(vec![module, function, arguments]),
        };
        Ok((callback, ty, kind))
    }

    pub(super) fn spawn_actor_callback(
        &mut self,
        callback: TypedExpr,
        mode: ActorSpawnMode,
        options: Option<(TypedExpr, usize)>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        self.require_sendable(&callback)?;
        let (ty, kind) =
            self.in_child_process(|child| child.actor_callback_body(&callback, span))?;
        self.spawn_body(callback, mode, options, span, ty, kind)
    }

    fn actor_callback_body(
        &mut self,
        callback: &TypedExpr,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let callback_value = TypedExpr {
            id: format!("{}.task", callback.id),
            span: callback.span.clone(),
            ty: callback.ty,
            kind: ExprKind::ActorCallback,
        };
        self.invoke_values(&callback.id, span, callback_value, Vec::new())
    }

    fn spawn_body(
        &mut self,
        callback: TypedExpr,
        mode: ActorSpawnMode,
        options: Option<(TypedExpr, usize)>,
        span: &Span,
        ty: Type,
        kind: ExprKind,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let body = TypedExpr {
            id: format!("{}.spawned", callback.id),
            span: span.clone(),
            ty,
            kind,
        };
        let pid = self.shapes.actor_pid();
        if let Some((option_list, options_position)) = options {
            let monitor = known_spawn_monitor(&option_list);
            let reference = self.shapes.actor_reference();
            let monitored = self.shapes.tuple(vec![pid, reference]);
            let tag = self.spawn_monitor_tag_type(option_list.ty);
            let down = self.observe_tagged_monitor_message(pid, reference, tag);
            let exit = self.observe_exit_message(pid);
            let result = match monitor {
                Some(false) => pid,
                Some(true) => monitored,
                None => self.shapes.union([pid, monitored]),
            };
            self.record_capability(
                Capability::PROCESS_ALIASES,
                if options_position == 2 {
                    "erlang.spawn_opt/2"
                } else {
                    "erlang.spawn_opt/4"
                },
            );
            return Ok((
                result,
                ExprKind::ActorSpawn {
                    entry: None,
                    callback: Box::new(callback),
                    body: Box::new(body),
                    signal: None,
                    settings: Some(Box::new(ActorSpawnSettings {
                        option_list,
                        pid,
                        monitored,
                        down,
                        exit,
                        monitor,
                        options_position,
                    })),
                },
            ));
        }
        let (result, signal) = match mode {
            ActorSpawnMode::Plain => (pid, None),
            ActorSpawnMode::Link => (pid, Some(SpawnSignal::Exit(self.observe_exit_message(pid)))),
            ActorSpawnMode::Monitor => {
                let reference = self.shapes.actor_reference();
                (
                    self.shapes.tuple(vec![pid, reference]),
                    Some(SpawnSignal::Down(
                        self.observe_monitor_message(pid, reference),
                    )),
                )
            }
        };
        Ok((
            result,
            ExprKind::ActorSpawn {
                entry: None,
                callback: Box::new(callback),
                body: Box::new(body),
                signal,
                settings: None,
            },
        ))
    }

    fn spawn_monitor_tag_type(&mut self, options: Type) -> Type {
        let mut monitor_lists = Vec::new();
        for &list in self.shapes.alternatives(&options) {
            if let Some(Some(element)) = self.shapes.list_element(list) {
                for &option in self.shapes.alternatives(&element) {
                    if let Some(Shape::Tuple(fields)) = self.shapes.get(option)
                        && let [key, monitor_options] = fields.as_slice()
                        && self
                            .shapes
                            .alternatives(key)
                            .iter()
                            .any(|member| member.is_atom())
                    {
                        monitor_lists.push(*monitor_options);
                    }
                }
            }
        }
        if monitor_lists.is_empty() {
            Type::ATOM
        } else {
            let monitor_lists = self.shapes.union(monitor_lists);
            self.monitor_tag_type(monitor_lists)
        }
    }
}
