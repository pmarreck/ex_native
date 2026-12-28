use super::pattern::{CaseClause, MatchCheck};
use super::{Analyzer, ExprKind, FunctionId, Type, TypedExpr};
use crate::diagnostic::{Diagnostic, Span};

// Only build the full inventory for programs querying it. Presence in a
// release does not establish that we can lower arbitrary calls to a module.
pub(super) fn release_modules(project: &super::Project) -> Vec<String> {
    #[cfg(feature = "independent")]
    if let Some(apps) = &project.release_apps {
        let names = project
            .application_specs
            .iter()
            .filter(|spec| apps.contains(&spec.app))
            .flat_map(|spec| spec.modules.iter().cloned())
            .collect();
        return inventory(names, apps.iter().map(String::as_str), false);
    } else if project.standalone {
        return inventory(project.available_modules.clone(), std::iter::empty(), true);
    }
    project.available_modules.clone()
}

#[cfg(feature = "independent")]
fn inventory<'a>(
    mut names: Vec<String>,
    roots: impl Iterator<Item = &'a str>,
    standalone: bool,
) -> Vec<String> {
    use std::collections::{BTreeMap, BTreeSet};
    let mut apps = BTreeMap::new();
    for line in include_str!("release-modules.tsv").lines() {
        let (app, rest) = line.split_once('\t').expect("pinned application name");
        let (deps, modules) = rest.split_once('\t').expect("pinned application modules");
        apps.insert(app, (deps, modules));
    }
    // Standalone source has the pinned interpreter's code path. Releases
    // only carry dependencies of their applications and preloaded modules.
    let mut pending = vec!["erts", "elixir", "iex", "sasl"];
    if standalone {
        pending.extend(apps.keys().copied());
    } else {
        pending.extend(roots);
    }
    let mut seen = BTreeSet::new();
    while let Some(app) = pending.pop() {
        if seen.insert(app)
            && let Some(&(deps, modules)) = apps.get(app)
        {
            pending.extend(deps.split(',').filter(|name| !name.is_empty()));
            names.extend(
                modules
                    .split(',')
                    .filter(|name| !name.is_empty())
                    .map(str::to_owned),
            );
        }
    }
    names.sort_unstable();
    names.dedup();
    names
}

#[cfg(all(test, feature = "independent"))]
#[test]
fn release_uses_transitive_dependencies_and_preloaded_modules() {
    let modules = inventory(
        vec!["Elixir.MyApp".into()],
        ["logger", "ssl"].into_iter(),
        false,
    );
    for name in [
        "Elixir.MyApp",
        "Elixir.Logger",
        "logger",
        "crypto",
        "public_key",
        "gen_statem",
        "zlib",
        "erl_parse",
        "elixir",
        "logger_std_h",
        "compile",
        "Elixir.IEx",
        "sasl",
    ] {
        assert!(
            modules.binary_search_by(|m| m.as_str().cmp(name)).is_ok(),
            "{name}"
        );
    }
    assert!(!modules.iter().any(|m| m == "httpc"));
    let core = inventory(vec![], std::iter::empty(), false);
    assert!(
        !core
            .iter()
            .any(|m| matches!(m.as_str(), "Elixir.Logger" | "crypto" | "httpc"))
    );
}

pub(super) fn needs_runtime_code(id: &FunctionId) -> bool {
    matches!(
        (id.module.as_str(), id.name.as_str(), id.arity),
        ("Code", "eval_string" | "eval_quoted", 1..=3)
            | ("Code", "eval_quoted_with_env", 3 | 4)
            | ("Code", "eval_file" | "require_file", 1 | 2)
            | (
                "Code",
                "compile_file" | "compile_quoted" | "compile_string",
                1 | 2
            )
            | ("Module", "create", 3)
            | ("code", "load_binary", 3)
            | ("code", "load_abs", 1 | 2)
            | (
                "code",
                "load_file" | "atomic_load" | "prepare_loading" | "finish_loading",
                1
            )
    )
}

impl Analyzer<'_> {
    // A release has a fixed inventory. Loading and compiling a known
    // module are both presence checks, including for empty modules.
    pub(super) fn ensure_module(
        &mut self,
        module: TypedExpr,
        api: &str,
        predicate: bool,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let make = |label: &str, ty, kind| TypedExpr {
            id: format!("{}.probe.{label}", module.id),
            span: span.clone(),
            ty,
            kind,
        };
        let known = self.known_dispatch_atom(&module);
        let inventory = self
            .release_modules
            .get_or_init(|| release_modules(self.project));
        if known.is_none() && !module.ty.is_atom() {
            return Err(self.reject(
                "EXN-TYPE-UNRESOLVED",
                format!("{api} requires a module atom"),
                &module.span,
            ));
        }
        let subject = || {
            make(
                "subject",
                module.ty,
                ExprKind::CaseValue {
                    subject: 0,
                    steps: Vec::new(),
                },
            )
        };
        let mut result = |present: bool, name: Option<&str>| {
            let mut atom = |value: &str| {
                make(
                    value,
                    self.shapes.atom(value),
                    ExprKind::Atom(value.to_owned()),
                )
            };
            if predicate {
                return atom(if present { "true" } else { "false" });
            }
            let fields = if present {
                vec![atom("module"), name.map_or_else(subject, atom)]
            } else {
                vec![atom("error"), atom("nofile")]
            };
            let ty = self
                .shapes
                .tuple(fields.iter().map(|field| field.ty).collect());
            make("result", ty, ExprKind::Tuple(fields))
        };
        if let Some(name) = known {
            let present = inventory.binary_search(&name).is_ok();
            let body = result(present, Some(&name));
            // Preserve any effects in the argument even for a fixed answer.
            return Ok((body.ty, ExprKind::Block(vec![module, body])));
        }
        let cases = vec![
            CaseClause {
                checks: vec![MatchCheck::AvailableModule(subject())],
                bindings: vec![],
                guards: vec![],
                body: result(true, None),
            },
            CaseClause {
                checks: vec![],
                bindings: vec![],
                guards: vec![],
                body: result(false, None),
            },
        ];
        Ok(self.module_dispatch(vec![module], cases))
    }
}
