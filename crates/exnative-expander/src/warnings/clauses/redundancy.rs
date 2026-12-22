//! The Elixir type checker and the Erlang pattern compiler can both
//! warn at a single location. Keep separate histories. A type may
//! cover more than one later head, even past intervening clauses.
use super::{CheckerWarning, Env, Term, atom, list, meta, small, triple};
use crate::quoted::to_string;
use domain::{Domain, Pattern};
use guards::Guard;
pub(super) use guards::ListBindings;

mod domain;
mod guards;

#[derive(Clone, Copy)]
pub(super) enum Site<'a> {
    Definition(&'a str, &'a str, &'a ListBindings),
    Arrow,
    Case,
    Catch,
}

#[derive(Default)]
pub(super) struct Previous(Vec<Vec<Domain>>);

impl Previous {
    pub(super) fn check(
        &mut self,
        e: &Env,
        site: Site<'_>,
        at: &Term,
        args: &[Term],
        guards: &[Term],
    ) {
        if args.is_empty() || meta::is_true(at, "generated") {
            return;
        }
        let mut pattern = Pattern::default();
        let Some(mut fields) = args
            .iter()
            .map(|arg| pattern.read(arg))
            .collect::<Option<Vec<_>>>()
        else {
            return;
        };
        let guard = match guards {
            [] => None,
            [g] if atom(g) == Some("true") => None,
            [g] => {
                let Some(test) = guards::refine(g, args) else {
                    return;
                };
                if let Site::Definition(_, _, bindings) = site
                    && bindings.contains(&args[test.index])
                {
                    return;
                }
                fields[test.index] = test.domain.clone();
                Some(test)
            }
            _ => return,
        };
        if matches!(site, Site::Catch) {
            if fields.len() == 1 {
                fields.insert(0, Domain::Atom("throw".into()));
            } else if fields[0] == Domain::Any {
                fields[0] = Domain::Classes;
            }
        }
        if let Some(prior) = self.0.iter().find(|p| domain::covers(p, &fields)) {
            // Exhaustion of a case expression gets its own diagnostic
            // about the scrutinee. It is not a redundant-type report.
            if matches!(site, Site::Case) && prior == &[Domain::Any] {
                return;
            }
            if let Some(message) = self.report(e, site, args, guard.as_ref(), &fields) {
                e.warnings.borrow_mut().checker.push(CheckerWarning {
                    line: meta::line(at),
                    column: small(meta::get(at, "column")),
                    message,
                    reason: Some(crate::warnings::Reason::Redundant),
                    missing_require: None,
                });
            }
        } else if !pattern.restricted {
            self.0.push(fields);
        }
    }

    fn report(
        &self,
        e: &Env,
        site: Site<'_>,
        args: &[Term],
        guard: Option<&Guard<'_>>,
        fields: &[Domain],
    ) -> Option<String> {
        let mut text = args
            .iter()
            .map(to_string)
            .collect::<Option<Vec<_>>>()?
            .join(", ");
        if matches!(site, Site::Catch) && args.len() == 1 {
            text = format!(":throw, {text}");
        }
        if let Site::Definition(kind, name, _) = site {
            text = format!("{kind} {name}({text})");
        }
        if let Some(test) = guard {
            text.push_str(&format!(" when {}", test.text));
        }
        if let Site::Definition(..) = site {
            let typed = fields
                .iter()
                .map(Domain::argument)
                .collect::<Option<Vec<_>>>()?
                .join(", ");
            text.push_str(&format!("\n\nit has type:\n\n    {typed}"));
        } else {
            text.push_str(" ->");
        }
        let mut message = format!(
            "the following clause is redundant:\n\n    {text}\n\nprevious clauses have already matched on the following types:\n\n"
        );
        for previous in &self.0 {
            message.push_str(&format!("    {}\n", domain::describe(previous)?));
        }
        if !matches!(site, Site::Definition(..)) {
            for (i, arg) in args.iter().enumerate() {
                if let Some((Term::Atom(name), at, Term::Atom(_))) = triple(arg)
                    && name != "_"
                {
                    trace(
                        &mut message,
                        &e.relative_file,
                        name,
                        at,
                        guard.filter(|g| g.index == i),
                    )?;
                }
            }
        }
        Some(message)
    }
}

fn trace(
    message: &mut String,
    file: &str,
    name: &str,
    at: &Term,
    guard: Option<&Guard<'_>>,
) -> Option<()> {
    let (kind, ty) = match guard {
        Some(test) => ("types", test.domain.argument()?),
        None => ("type", "dynamic()".into()),
    };
    message.push_str(&format!("\nwhere \"{name}\" was given the {kind}:\n"));
    let mut note = |at: &Term, expr: &str| {
        let line = meta::line(at);
        let column = small(meta::get(at, "column"))
            .map(|n| format!(":{n}"))
            .unwrap_or_default();
        message.push_str(&format!(
            "\n    # type: {ty}\n    # from: {file}:{line}{column}\n    {expr}\n"
        ));
    };
    note(at, name);
    if let Some(test) = guard {
        note(test.at, &test.text);
    }
    Some(())
}
