mod actions;
mod api;
pub use api::{Api, Operation};
mod failure;
mod reply;
mod service;
mod stop;

pub use actions::{ServerActions, ServerEvent};
pub use reply::ServerReply;
pub use stop::ServerStop;

pub use service::{
    FailureContext, Request, RequestKind, ServerAnalysis, ServerCallback, ServerRequest,
};

use super::{Analyzer, ExprKind, FunctionId, Type, TypedExpr};
use crate::analysis::CanonicalTypes;
use crate::diagnostic::{Diagnostic, Span};
use crate::shapes::Shape;

pub struct GenServerStartPlan {
    pub argument: TypedExpr,
    pub name: Option<TypedExpr>,
    pub otp: bool,
    pub init: TypedExpr,
    pub state: Option<Type>,
    pub callbacks: Vec<ServerCallback>,
    pub stops: Vec<ServerStop>,
    pub terminate: Option<TypedExpr>,
    pub actions: Option<ServerActions>,
    pub exit_message: Option<Type>,
    pub exits: CanonicalTypes,
    pub bad_return: Type,
    pub already_started: Type,
    pub success: Type,
    pub failure: Type,
}

impl Analyzer<'_> {
    pub(super) fn gen_server_start(
        &mut self,
        module: TypedExpr,
        argument: TypedExpr,
        name: Option<TypedExpr>,
        api: Api,
        linked: bool,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let Some(module_name) = self.literal_module(&module) else {
            return Err(self.reject(
                "EXN-GENSERVER",
                "GenServer needs a literal callback module",
                &module.span,
            ));
        };
        let module_name = module_name.strip_prefix("Elixir.").unwrap_or(&module_name);
        let init_id = FunctionId::new(module_name, "init", 1);
        if !self
            .definitions
            .get(&init_id)
            .is_some_and(|init| init.public)
        {
            return Err(self.reject(
                "EXN-GENSERVER",
                format!("GenServer callback {init_id} must be public"),
                &module.span,
            ));
        }
        self.require_sendable(&argument)?;
        let input = TypedExpr {
            id: format!("{}.init.argument", argument.id),
            span: argument.span.clone(),
            ty: argument.ty,
            kind: ExprKind::ActorCallback,
        };
        let (target, init_type) = self.visit(&init_id, std::slice::from_ref(&input), span)?;
        let init = TypedExpr {
            id: format!("{}.init", argument.id),
            span: span.clone(),
            ty: init_type,
            kind: ExprKind::Call(target, vec![input]),
        };
        self.require_sendable(&init)?;
        let initial_state = self.server_state(init.ty);
        let state = initial_state.map(|initial| {
            let previous = self
                .servers
                .previous_states
                .get(&init_id)
                .copied()
                .unwrap_or(initial);
            let state = self.shapes.union([initial, previous]);
            self.seed_server_state(&init_id, state);
            state
        });
        let mut exits = CanonicalTypes::default();
        let mut callbacks = Vec::new();
        let mut stops = Vec::new();
        if let Some(state) = state {
            self.servers.initializers.insert(init_id.clone(), state);
            for request in self.servers.previous.clone() {
                if request.kind == RequestKind::Stop {
                    exits.extend(
                        self.shapes
                            .alternatives(&request.payload.ty())
                            .iter()
                            .copied(),
                    );
                    stops.push(self.server_stop_callback(request));
                } else {
                    callbacks.extend(self.server_callback(&init_id, state, request, span)?);
                }
            }
        }

        let actions = state
            .map(|state| self.server_actions(&init_id, state, init_type, span))
            .transpose()?;
        let mut init_exits = CanonicalTypes::default();
        for &alternative in self.shapes.alternatives(&init_type) {
            if let Some(Shape::Tuple(fields)) = self.shapes.get(alternative)
                && let [Type::Atom(_), reason] = fields.as_slice()
                && (self
                    .shapes
                    .may_have_tuple_tag(init_type, alternative, "stop")
                    || self
                        .shapes
                        .may_have_tuple_tag(init_type, alternative, "error"))
            {
                init_exits.extend(self.shapes.alternatives(reason).iter().copied());
            }
        }
        let results = callbacks
            .iter()
            .map(|callback| (callback.invocation.ty, callback.tag.as_deref()))
            .chain(
                actions
                    .iter()
                    .flat_map(|actions| actions.continued.iter().chain(actions.received.iter()))
                    .map(|event| (event.invocation.ty, event.tag.as_deref())),
            );
        for (result, tag) in results {
            for &member in self.shapes.alternatives(&result) {
                if let Some(Shape::Tuple(fields)) = self.shapes.get(member)
                    && matches!(fields.len(), 3 | 4)
                    && tag.is_none_or(|literal| literal == "stop")
                    && self.shapes.may_have_tuple_tag(result, member, "stop")
                {
                    exits.extend(self.shapes.alternatives(&fields[1]).iter().copied());
                }
            }
        }
        let bad_return = self.shapes.tuple(vec![Type::ATOM, init_type]);
        init_exits.insert(bad_return);
        exits.extend(init_exits.iter());
        self.observed_exits.extend(exits.iter());

        let terminate = state
            .map(|state| self.server_termination(&init_id, state, span))
            .transpose()?
            .flatten();
        let pid = self.shapes.actor_pid();
        let owner = self.shapes.union([Type::ATOM, pid]);
        let already_started = self.shapes.tuple(vec![Type::ATOM, owner]);
        // Startup returns an initializer failure. The completed server can
        // fail with other reasons after the startup call has returned.
        let reason = self
            .shapes
            .union([Type::ATOM, already_started].into_iter().chain(init_exits));
        let success = self.shapes.tuple(vec![Type::ATOM, pid]);
        let failure = self.shapes.tuple(vec![Type::ATOM, reason]);
        let exit_message = linked.then(|| self.observe_exit_message(pid));
        let result = self.shapes.union_with_tags(vec![
            (Type::ATOM, None),
            (success, Some("ok")),
            (failure, Some("error")),
        ]);
        self.record_capability("gen-server", "GenServer startup");
        Ok((
            result,
            ExprKind::GenServerStart(Box::new(GenServerStartPlan {
                argument,
                name,
                otp: api == Api::Erlang,
                init,
                state,
                callbacks,
                stops,
                terminate,
                actions,
                exit_message,
                exits,
                bad_return,
                already_started,
                success,
                failure,
            })),
        ))
    }

    fn gen_server_name(&self, options: Option<TypedExpr>) -> Result<Option<TypedExpr>, Diagnostic> {
        let Some(options) = options else {
            return Ok(None);
        };
        let unsupported = || {
            self.reject(
                "EXN-GENSERVER",
                "GenServer startup accepts a keyword list with an optional local atom name",
                &options.span,
            )
        };
        let ExprKind::List { items, tail: None } = options.kind else {
            return Err(unsupported());
        };
        if items.is_empty() {
            return Ok(None);
        }
        let [item]: [TypedExpr; 1] = items.try_into().map_err(|_| unsupported())?;
        let ExprKind::Tuple(fields) = item.kind else {
            return Err(unsupported());
        };
        let [key, value]: [TypedExpr; 2] = fields.try_into().map_err(|_| unsupported())?;
        if !matches!(key.kind, ExprKind::Atom(name) if name == "name") || !value.ty.is_atom() {
            return Err(unsupported());
        }
        Ok(Some(value))
    }
}
