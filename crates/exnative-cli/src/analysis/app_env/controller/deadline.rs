use super::{
    Analyzer, EnvOp, EnvironmentOption, ExprKind, FunctionId, RequestTerm, Target, Type, TypedExpr,
    environment_argument,
};
use crate::analysis::Capability;
use crate::analysis::TransferKind;
use crate::diagnostic::Diagnostic;

pub struct EnvironmentFailures {
    pub command: TypedExpr,
    pub expired: Option<Box<TypedExpr>>,
    pub invalid_timeout: Option<Box<TypedExpr>>,
    pub invalid_raw: Option<Box<TypedExpr>>,
    pub late_reply: Option<Type>,
}

impl EnvironmentFailures {
    pub fn expressions(&self) -> impl Iterator<Item = &TypedExpr> {
        std::iter::once(&self.command).chain(
            [
                self.expired.as_deref(),
                self.invalid_timeout.as_deref(),
                self.invalid_raw.as_deref(),
            ]
            .into_iter()
            .flatten(),
        )
    }
}

impl Analyzer<'_> {
    pub(super) fn environment_failures(
        &mut self,
        action: &TypedExpr,
        command: TypedExpr,
        raw: Option<EnvOp>,
        deadline: &EnvironmentOption<Option<u64>>,
        arguments: usize,
        queued: bool,
    ) -> Result<Option<EnvironmentFailures>, Diagnostic> {
        let invalid_possible = oversized_or_selected(deadline);
        let can_expire = queued
            && match deadline {
                EnvironmentOption::Literal(value) => {
                    value.is_some_and(|ms| u32::try_from(ms).is_ok())
                }
                EnvironmentOption::Selected(_) => true,
            };
        if !invalid_possible && !can_expire {
            return Ok(None);
        }

        let builder = RequestTerm(action);
        let timeout = || match deadline {
            EnvironmentOption::Literal(Some(ms)) => builder.node(
                "milliseconds",
                Type::Integer,
                ExprKind::Integer(i64::try_from(*ms).expect("source timeout fit in i64")),
            ),
            EnvironmentOption::Selected(value) => environment_argument(arguments, value),
            EnvironmentOption::Literal(None) => {
                unreachable!("an infinite wait has no deadline errors")
            }
        };
        let expired = if can_expire {
            let reason = builder.atom(&mut self.shapes, "timeout");
            Some(self.environment_timeout_exit(
                &builder,
                environment_argument(arguments + 1, &command),
                timeout(),
                reason,
            )?)
        } else {
            None
        };
        let invalid_timeout = if invalid_possible {
            let atom =
                environment_argument(arguments + 2, &builder.atom(&mut self.shapes, "wait_error"));
            let stack = self.environment_wait_stack(&builder);
            let reason = builder.tuple(&mut self.shapes, "wait_error", vec![atom, stack]);
            Some(self.environment_timeout_exit(
                &builder,
                environment_argument(arguments + 1, &command),
                timeout(),
                reason,
            )?)
        } else {
            None
        };
        let invalid_raw = raw
            .filter(|_| matches!(deadline, EnvironmentOption::Selected(_)))
            .map(|op| {
                let (name, arity) = match op {
                    EnvOp::Put { .. } => ("set_env", 4),
                    EnvOp::Delete { .. } => ("unset_env", 3),
                    _ => unreachable!("raw scalar deadline needs a single-key update"),
                };
                self.record_capability(Capability::ERLANG_ERROR, op.name());
                Box::new(builder.node(
                    "invalid_raw_timeout",
                    Type::ATOM,
                    ExprKind::ErlangAtomRaise {
                        reason: Box::new(builder.atom(&mut self.shapes, "function_clause")),
                        origin: crate::analysis::RaiseOrigin::Call(FunctionId::new(
                            "application",
                            name,
                            arity,
                        )),
                    },
                ))
            });
        let late_reply = (queued && invalid_possible).then(|| {
            let reference = self.shapes.actor_reference();
            let tag = self.shapes.improper_cons(Type::ATOM, reference);
            let message = self.shapes.tuple(vec![tag, action.ty]);
            self.observed_messages.insert((message, None));
            self.record_capability(
                Capability::PROCESS_ALIASES,
                "application controller late reply",
            );
            message
        });
        Ok(Some(EnvironmentFailures {
            command,
            expired,
            invalid_timeout,
            invalid_raw,
            late_reply,
        }))
    }

    fn environment_wait_stack(&mut self, builder: &RequestTerm<'_>) -> TypedExpr {
        let origin = self.stack_origin();
        let span = &builder.0.span;
        let file = std::path::Path::new(&span.file);
        let file = if file.is_absolute() {
            file.file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("")
        } else {
            &span.file
        };
        let file = builder.list(
            &mut self.shapes,
            "file",
            file.chars()
                .enumerate()
                .map(|(index, character)| {
                    builder.integer(&format!("file.{index}"), i64::from(u32::from(character)))
                })
                .collect(),
        );
        let file_key = builder.atom(&mut self.shapes, "file");
        let line_key = builder.atom(&mut self.shapes, "line");
        let module = builder.atom(&mut self.shapes, &origin.module);
        let name = builder.atom(&mut self.shapes, &origin.name);
        let file = builder.tuple(&mut self.shapes, "file_entry", vec![file_key, file]);
        let line = builder.tuple(
            &mut self.shapes,
            "line_entry",
            vec![line_key, builder.integer("line", i64::from(span.line))],
        );
        let properties = builder.list(&mut self.shapes, "stack_location", vec![file, line]);
        let frame = builder.tuple(
            &mut self.shapes,
            "stack_frame",
            vec![
                module,
                name,
                builder.integer(
                    "arity",
                    i64::try_from(origin.arity).expect("source arity fits i64"),
                ),
                properties,
            ],
        );
        builder.list(&mut self.shapes, "stack", vec![frame])
    }

    fn environment_timeout_exit(
        &mut self,
        builder: &RequestTerm<'_>,
        request: TypedExpr,
        timeout: TypedExpr,
        error: TypedExpr,
    ) -> Result<Box<TypedExpr>, Diagnostic> {
        let controller = builder.atom(&mut self.shapes, "application_controller");
        let server = builder.atom(&mut self.shapes, "gen_server");
        let call = builder.atom(&mut self.shapes, "call");
        let args = builder.list(
            &mut self.shapes,
            "arguments",
            vec![controller, request, timeout],
        );
        let mfa = builder.tuple(&mut self.shapes, "mfa", vec![server, call, args]);
        let reason = builder.tuple(&mut self.shapes, "reason", vec![error, mfa]);
        if self.target == Target::Actor {
            self.require_sendable(&reason)?;
        }
        self.observed_exits.insert(reason.ty);
        Ok(Box::new(builder.node(
            "exit",
            Type::ATOM,
            ExprKind::Transfer(TransferKind::Exit, Box::new(reason), None),
        )))
    }
}

pub(super) fn oversized_or_selected(deadline: &EnvironmentOption<Option<u64>>) -> bool {
    match deadline {
        EnvironmentOption::Literal(value) => value.is_some_and(|ms| u32::try_from(ms).is_err()),
        EnvironmentOption::Selected(_) => true,
    }
}
