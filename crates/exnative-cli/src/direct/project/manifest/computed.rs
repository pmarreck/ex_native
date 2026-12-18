//! Interpret the project callbacks in an isolated program. Mix.Project's
//! registration is handled by the dependency graph, so the only host
//! queries available here are the build environment and target.
use super::{
    Application, Diagnostic, Manifest, Profile, Term, application, atom, call, definition, triple,
    validate,
};
use crate::direct::{stopped, warning};
use exnative_eval::{Evaluated, Host, Value};
use exnative_expander::{Expansion, definitions::expand_file};
use std::rc::Rc;

impl Host for Profile {
    fn call(&self, module: &str, function: &str, args: &[Value]) -> Option<Evaluated<Value>> {
        let value = match (module, function, args) {
            ("Elixir.Mix", "env", []) => &self.environment,
            ("Elixir.Mix", "target", []) => &self.target,
            _ => return None,
        };
        Some(Ok(Value::atom(value)))
    }
}

fn form(name: &str, args: Vec<Term>) -> Term {
    Term::call(Term::atom(name), Term::list(Vec::new()), Term::list(args))
}

fn constant(def: &Term) -> bool {
    let Some([attr]) = call(def, "@") else {
        return false;
    };
    let Some((name, _, _)) = triple(attr) else {
        return false;
    };
    matches!(atom(name), Some("version" | "app" | "deps" | "paths"))
}

pub(super) fn evaluate(
    file: &str,
    name: &Term,
    defs: &[Term],
    profile: &Profile,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<Manifest, String> {
    // Do not discard unsupported callbacks, hooks or top-level effects.
    let mut project = false;
    let mut app = false;
    for def in defs {
        if !project && definition(def, "project").is_some() {
            project = true;
        } else if !app && definition(def, "application").is_some() {
            app = true;
        } else if call(def, "defp").is_none() && !constant(def) {
            return Err("unexpected declaration".into());
        }
    }
    if !project {
        return Err("missing project/0".into());
    }
    let body = form("__block__", defs.to_vec());
    let module = form(
        "defmodule",
        vec![name.clone(), Term::keywords(vec![("do", body)])],
    );
    let expansion = expand_file(&module, file).map_err(|reason| stopped(file, reason))?;
    let Expansion::Modules {
        mut modules,
        warnings,
        ..
    } = expansion
    else {
        return Err("project module did not expand".into());
    };
    if let Some(reason) = warnings.unsupported {
        return Err(reason);
    }
    for item in warnings.list {
        diagnostics.push(warning(
            &item.file,
            item.line as u32,
            item.column.map(|c| c as u32),
            item.message,
        ));
    }
    if !warnings.missing_require.is_empty() || modules.len() != 1 {
        return Err("expected a single self-contained project module".into());
    }
    let module = modules.pop().expect("checked module count");
    let payload = module.payload.map_err(|reason| stopped(file, reason))?;
    let mut program = profile
        .library
        .program()
        .with_host(Rc::new(profile.clone()));
    program
        .load(&module.name, &payload)
        .map_err(|err| format!("loading project: {err:?}"))?;
    let run = |function: &str| {
        program
            .call(&module.name, function, Vec::new(), false)
            .map_err(|err| format!("{function}/0: {err:?}"))?
            .to_term()
            .ok_or_else(|| format!("{function}/0 did not return data"))
    };
    let options = run("project")?;
    let application = if app {
        application(&run("application")?).ok_or("unsupported application options")?
    } else {
        Application::default()
    };
    validate(&options, application, profile).ok_or_else(|| "unsupported project options".into())
}
