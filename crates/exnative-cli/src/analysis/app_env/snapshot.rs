use super::{Analyzer, EnvKey, ExprKind, Type, TypedExpr};
use crate::diagnostic::{Diagnostic, Span};
use std::collections::BTreeSet;

impl Analyzer<'_> {
    pub(in crate::analysis) fn application_env_snapshot(
        &mut self,
        app: &str,
        operation: &str,
        span: &Span,
    ) -> Result<TypedExpr, Diagnostic> {
        if self.project.applications.iter().any(|name| name == app) {
            self.require_native_runtime_config(operation, span)?;
        }
        let keys = self
            .project
            .application_env
            .iter()
            .filter(|entry| entry.app == app)
            .map(|entry| entry.key.clone())
            .chain(
                self.project
                    .application_specs
                    .iter()
                    .filter(|spec| spec.app == app && self.env_lifecycle.contains(app))
                    .flat_map(|spec| spec.defaults.keys().chain(spec.persisted.keys()).cloned()),
            )
            .chain(
                self.env_layouts
                    .keys()
                    .chain(self.env.writes.keys())
                    .filter_map(|key| match key {
                        EnvKey::Application(owner, name) if owner == app => Some(name.clone()),
                        _ => None,
                    }),
            )
            .collect::<BTreeSet<_>>();
        let mut entries = Vec::with_capacity(keys.len());
        for key in keys {
            let cell = self.environment_cell(app.to_owned(), key.clone())?;
            let layout = self.env.cells[cell].layout;
            let pair = self.shapes.tuple(vec![Type::ATOM, layout]);
            entries.push((key, cell, layout, pair));
        }
        // The first field selects a setting. Retain that association
        // even when several keys share a value representation.
        let element = (!entries.is_empty()).then(|| {
            self.shapes.union_with_tags(
                entries
                    .iter()
                    .map(|entry| (entry.3, Some(entry.0.as_str()))),
            )
        });
        let list = self.shapes.list(element);
        let typed = |id, ty, kind| TypedExpr {
            id,
            span: span.clone(),
            ty,
            kind,
        };
        let list_kind = |items| ExprKind::List { items, tail: None };
        let mut snapshot = typed(
            format!("application.{app}.env.end"),
            list,
            list_kind(Vec::new()),
        );
        for (key, cell, layout, pair) in entries.into_iter().rev() {
            let id = format!("application.{app}.env.{key}");
            let pair = typed(
                format!("{id}.pair"),
                pair,
                ExprKind::Tuple(vec![
                    typed(
                        format!("{id}.key"),
                        self.shapes.atom(&key),
                        ExprKind::Atom(key),
                    ),
                    typed(format!("{id}.value"), layout, ExprKind::EnvValue),
                ]),
            );
            let entry = typed(
                id.clone(),
                list,
                ExprKind::EnvRead {
                    cell,
                    present: Box::new(typed(format!("{id}.present"), list, list_kind(vec![pair]))),
                    absent: Some(Box::new(typed(
                        format!("{id}.absent"),
                        list,
                        list_kind(Vec::new()),
                    ))),
                },
            );
            snapshot = typed(
                format!("{id}.entries"),
                list,
                ExprKind::ListAppend(Box::new(entry), Box::new(snapshot)),
            );
        }
        Ok(snapshot)
    }
}
