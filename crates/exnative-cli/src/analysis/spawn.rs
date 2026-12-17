//! A spawn evaluates its arguments in the parent. The callback invokes
//! the resolved target in the child, including argument-list dispatch.
use super::{
    ActorSpawnMode, ActorSpawnSettings, Analyzer, Diagnostic, ExprKind, Shape, Span, SpawnSignal,
    Type, TypedExpr, known_spawn_monitor,
};

impl Analyzer<'_> {
    pub(super) fn spawn_mfa_list(
        &mut self,
        module: TypedExpr,
        function: TypedExpr,
        arguments: TypedExpr,
        mode: ActorSpawnMode,
        options: Option<(TypedExpr, usize)>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let (Some(owner), Some(name)) =
            (self.literal_module(&module), self.literal_module(&function))
        else {
            return Err(self.reject(
                "EXN-CALL",
                "native module/function spawning requires a literal module, function, and proper argument list",
                span,
            ));
        };
        self.require_sendable(&arguments)?;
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
        self.spawn_body(callback, mode, options, span, ty, kind)
    }

    pub(super) fn spawn_actor_callback(
        &mut self,
        callback: TypedExpr,
        mode: ActorSpawnMode,
        options: Option<(TypedExpr, usize)>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        self.require_sendable(&callback)?;
        let callback_value = TypedExpr {
            id: format!("{}.task", callback.id),
            span: callback.span.clone(),
            ty: callback.ty,
            kind: ExprKind::ActorCallback,
        };
        let (ty, kind) = self.invoke_values(&callback.id, span, callback_value, Vec::new())?;
        self.spawn_body(callback, mode, options, span, ty, kind)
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
                "process-aliases",
                if options_position == 2 {
                    "erlang.spawn_opt/2"
                } else {
                    "erlang.spawn_opt/4"
                },
            );
            return Ok((
                result,
                ExprKind::ActorSpawn {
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
