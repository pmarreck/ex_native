use super::controller::{RequestTerm, environment_argument};
use super::{Analyzer, EnvKey, EnvOp, ExprKind, Type, TypedExpr};
use crate::analysis::Capability;
use crate::diagnostic::{Diagnostic, Span};

impl Analyzer<'_> {
    pub(super) fn lower_environment_batch(
        &mut self,
        operation: EnvOp,
        mut config: TypedExpr,
        options: Option<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let unsupported_shape = |value: &TypedExpr| {
            self.reject(
                "EXN-TYPE",
                format!(
                    "{} needs statically known configuration entries",
                    operation.name()
                ),
                &value.span,
            )
        };
        let entries = list(&config).ok_or_else(|| unsupported_shape(&config))?;
        if let Err(problem) = self.validate_environment_batch(entries) {
            let message = problem.map_err(unsupported_shape)?;
            return Ok(self.invalid_environment_batch(config, options, message, span));
        }
        let mut cells = Vec::new();
        let mut arguments = Vec::new();
        for entry in list_entries(&mut config) {
            let (app, parameters) = pair_entries(entry);
            let app = atom(app).expect("validated application name").to_owned();
            if self.project.applications.contains(&app) {
                self.require_native_runtime_config(operation.name(), span)?;
            }
            for parameter in list_entries(parameters) {
                let (key, value) = pair_entries(parameter);
                let key = atom(key).expect("validated parameter name").to_owned();
                let cell = self.environment_cell(app.clone(), key.clone())?;
                #[cfg(feature = "independent")]
                {
                    self.record_application_write(cell, value);
                }
                self.env
                    .writes
                    .entry(EnvKey::Application(app.clone(), key))
                    .or_default()
                    .insert(value.ty);
                cells.push((cell, self.env.cells[cell].layout));
                let reference = environment_argument(arguments.len(), value);
                arguments.push(std::mem::replace(value, reference));
            }
        }
        self.record_capability(Capability::APPLICATION_ENVIRONMENT_BATCH, operation.name());
        let value_count = arguments.len();
        let options =
            self.application_environment_options(operation, options, &config, &mut arguments)?;
        let persistent = options.persistence();
        if !self.uses_environment_controller() && !options.needs_scope() {
            return Ok((
                Type::ATOM,
                ExprKind::EnvBatchWrite {
                    cells,
                    values: arguments,
                    persistent,
                },
            ));
        }

        let values = arguments[..value_count]
            .iter()
            .enumerate()
            .map(|(index, value)| environment_argument(index, value))
            .collect();
        let action = RequestTerm(&config).node(
            "batch",
            Type::ATOM,
            ExprKind::EnvBatchWrite {
                cells,
                values,
                persistent,
            },
        );
        let builder = RequestTerm(&action);
        let tag = builder.atom(&mut self.shapes, "set_env");
        let command = builder.tuple(&mut self.shapes, "command", vec![tag, config, options.term]);
        self.wrap_environment_call(
            action,
            arguments,
            options.timeout,
            options.persistent,
            Some((command, options.raw_timeout)),
        )
    }

    // A malformed batch has a runtime badarg reason. An unknown configuration
    // shape needs a different lowering before we can decide its validity.
    fn validate_environment_batch<'a>(
        &self,
        entries: &'a [TypedExpr],
    ) -> Result<(), Result<String, &'a TypedExpr>> {
        let malformed = |value, prefix: &str, suffix: &str| {
            term_text(value)
                .map(|term| format!("{prefix}{term}{suffix}"))
                .ok_or(value)
        };
        for (index, entry) in entries.iter().enumerate() {
            let Some((app, parameters)) = pair(entry) else {
                return Err(malformed(entry, "invalid application config: ", ""));
            };
            let Some(parameters) = list(parameters) else {
                if self.shapes.is_list_domain(parameters.ty) {
                    return Err(Err(parameters));
                }
                return Err(malformed(
                    app,
                    "application: ",
                    "; parameters must be a list",
                ));
            };
            let Some(app) = atom(app) else {
                return Err(malformed(
                    app,
                    "application: ",
                    "; application name must be an atom",
                ));
            };
            if later_key(&entries[index + 1..], app) {
                return Err(Ok(format!("duplicate application config: {app}")));
            }
            for (index, parameter) in parameters.iter().enumerate() {
                let Some((key, value)) = pair(parameter) else {
                    return Err(malformed(
                        parameter,
                        &format!("application: {app}; invalid parameter: "),
                        "",
                    ));
                };
                let Some(key) = atom(key) else {
                    return Err(malformed(
                        key,
                        &format!("application: {app}; invalid parameter name: "),
                        "",
                    ));
                };
                if later_key(&parameters[index + 1..], key) {
                    return Err(Ok(format!(
                        "application: {app}; duplicate parameter: {key}"
                    )));
                }
                if app == "kernel" && key == "distributed" {
                    let Some(distribution) = list(value) else {
                        if self.shapes.is_list_domain(value.ty) {
                            return Err(Err(value));
                        }
                        return Err(Ok(
                            "application: kernel; erroneous parameter: distributed".into()
                        ));
                    };
                    for specification in distribution {
                        let valid = match &specification.kind {
                            ExprKind::Tuple(fields) => match fields.as_slice() {
                                [app, nodes] => {
                                    app.ty.is_atom() && self.shapes.is_list_domain(nodes.ty)
                                }
                                [app, timeout, nodes] => {
                                    app.ty.is_atom()
                                        && (timeout.ty.is_integer()
                                            || atom(timeout) == Some("infinity"))
                                        && self.shapes.is_list_domain(nodes.ty)
                                }
                                _ => false,
                            },
                            _ => return Err(Err(specification)),
                        };
                        if !valid {
                            return Err(Ok(
                                "application: kernel; erroneous parameter: distributed".into(),
                            ));
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn invalid_environment_batch(
        &mut self,
        config: TypedExpr,
        options: Option<TypedExpr>,
        message: String,
        span: &Span,
    ) -> (Type, ExprKind) {
        let id = config.id.clone();
        let node = |suffix, ty, kind| TypedExpr {
            id: format!("{id}.{suffix}"),
            span: span.clone(),
            ty,
            kind,
        };
        let charlist = self.shapes.list(Some(Type::Integer));
        let message = node(
            "message",
            charlist,
            ExprKind::List {
                items: message
                    .chars()
                    .enumerate()
                    .map(|(offset, character)| TypedExpr {
                        id: format!("{id}.message.{offset}"),
                        span: span.clone(),
                        ty: Type::Integer,
                        kind: ExprKind::Integer(i64::from(u32::from(character))),
                    })
                    .collect(),
                tail: None,
            },
        );
        let reason = node(
            "reason",
            self.shapes.tuple(vec![Type::ATOM, charlist]),
            ExprKind::Tuple(vec![
                node(
                    "badarg",
                    self.shapes.atom("badarg"),
                    ExprKind::Atom("badarg".into()),
                ),
                message,
            ]),
        );
        let error = ExprKind::ErlangRaise {
            reason: Box::new(reason),
            origin: self.source_origin().map(crate::analysis::RaiseOrigin::Call),
        };
        self.record_capability(
            Capability::ERLANG_ERROR,
            "application configuration validation",
        );
        let arguments =
            std::iter::once(config)
                .chain(options)
                .chain([node("failure", Type::ATOM, error)]);
        (Type::ATOM, ExprKind::Block(arguments.collect()))
    }
}

fn list(value: &TypedExpr) -> Option<&[TypedExpr]> {
    match &value.kind {
        ExprKind::List { items, tail: None } => Some(items),
        _ => None,
    }
}

fn pair(value: &TypedExpr) -> Option<(&TypedExpr, &TypedExpr)> {
    let ExprKind::Tuple(fields) = &value.kind else {
        return None;
    };
    let [first, last] = fields.as_slice() else {
        return None;
    };
    Some((first, last))
}

fn atom(value: &TypedExpr) -> Option<&str> {
    match &value.kind {
        ExprKind::Atom(name) => Some(name),
        _ => None,
    }
}

fn later_key(items: &[TypedExpr], name: &str) -> bool {
    items.iter().any(|item| match &item.kind {
        ExprKind::Tuple(fields) => fields.first().and_then(atom) == Some(name),
        _ => false,
    })
}

fn term_text(value: &TypedExpr) -> Option<String> {
    match &value.kind {
        ExprKind::Integer(value) => Some(value.to_string()),
        ExprKind::Atom(name)
            if name.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'@'))
                && !matches!(
                    name.as_str(),
                    "after"
                        | "and"
                        | "andalso"
                        | "band"
                        | "begin"
                        | "bnot"
                        | "bor"
                        | "bsl"
                        | "bsr"
                        | "bxor"
                        | "case"
                        | "catch"
                        | "cond"
                        | "div"
                        | "else"
                        | "end"
                        | "fun"
                        | "if"
                        | "let"
                        | "maybe"
                        | "not"
                        | "of"
                        | "or"
                        | "orelse"
                        | "receive"
                        | "rem"
                        | "try"
                        | "when"
                        | "xor"
                ) =>
        {
            Some(name.clone())
        }
        ExprKind::Atom(name)
            if name
                .bytes()
                .all(|byte| byte.is_ascii_graphic() || byte == b' ') =>
        {
            Some(format!(
                "'{}'",
                name.replace('\\', "\\\\").replace('\'', "\\'")
            ))
        }
        _ => None,
    }
}

fn list_entries(value: &mut TypedExpr) -> &mut [TypedExpr] {
    match &mut value.kind {
        ExprKind::List { items, tail: None } => items,
        _ => unreachable!("validated parameter list"),
    }
}

fn pair_entries(value: &mut TypedExpr) -> (&mut TypedExpr, &mut TypedExpr) {
    let ExprKind::Tuple(fields) = &mut value.kind else {
        unreachable!("validated parameter tuple");
    };
    let [first, last] = fields.as_mut_slice() else {
        unreachable!("validated pair")
    };
    (first, last)
}
