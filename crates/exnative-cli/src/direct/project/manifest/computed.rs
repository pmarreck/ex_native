//! Interpret the project callbacks in an isolated program. Mix.Project's
//! registration is handled by the dependency graph, so the only host
//! queries available here are the build environment and target.
use super::{
    Application, Diagnostic, Manifest, PROJECT_BOOL_METADATA_KEYS, PROJECT_IGNORED_KEYS, Profile,
    Term, application, atom, call, definition, triple, validate,
};
use crate::direct::{stopped, warning};
use exnative_eval::{Evaluated, Host, Value};
use exnative_expander::{Expansion, definitions::expand_file_with_host};
use std::collections::BTreeSet;
use std::rc::Rc;

impl Host for Profile {
    fn call(&self, module: &str, function: &str, args: &[Value]) -> Option<Evaluated<Value>> {
        let value = match (module, function, args) {
            ("Elixir.Mix", "env", []) => Value::atom(&self.environment),
            ("Elixir.Mix", "target", []) => Value::atom(&self.target),
            ("Elixir.Mix", "compilers", []) => Value::List {
                items: ["yecc", "leex", "erlang", "elixir", "app"]
                    .into_iter()
                    .map(Value::atom)
                    .collect(),
                tail: None,
            },
            ("Elixir.System", "version", []) => {
                Value::Binary(crate::ELIXIR_VERSION.as_bytes().to_vec())
            }
            ("Elixir.System", "get_env", [Value::Binary(name)]) => std::str::from_utf8(name)
                .ok()
                .and_then(|key| std::env::var(key).ok())
                .map_or_else(|| Value::atom("nil"), |val| Value::Binary(val.into_bytes())),
            ("Elixir.System", "get_env", [Value::Binary(name), default]) => {
                std::str::from_utf8(name)
                    .ok()
                    .and_then(|key| std::env::var(key).ok())
                    .map_or_else(|| default.clone(), |val| Value::Binary(val.into_bytes()))
            }
            _ => return None,
        };
        Some(Ok(value))
    }
}

fn form(name: &str, args: Vec<Term>) -> Term {
    Term::call(Term::atom(name), Term::list(Vec::new()), Term::list(args))
}

fn constant(def: &Term) -> bool {
    let Some([attr]) = call(def, "@") else {
        return false;
    };
    let Some((name, _, args)) = triple(attr) else {
        return false;
    };
    matches!(super::list(args), Some([_]))
        && atom(name).is_some_and(exnative_expander::at_macro::ordinary_attribute)
}

fn allowed_declaration(def: &Term) -> bool {
    call(def, "def").is_some()
        || call(def, "defp").is_some()
        || constant(def)
        || call(def, "if").is_some()
}

fn strip_ignored_project_keys(term: &Term) -> Term {
    if let Term::List { items, tail: None } = term {
        let rewritten = items
            .iter()
            .map(|item| {
                if let Term::Tuple(pair) = item
                    && let [Term::Atom(key), _] = pair.as_slice()
                    && PROJECT_IGNORED_KEYS.contains(&key.as_str())
                {
                    Term::Tuple(vec![Term::Atom(key.clone()), Term::Atom("nil".to_owned())])
                } else {
                    item.clone()
                }
            })
            .collect();
        return Term::List {
            items: rewritten,
            tail: None,
        };
    }
    if let Term::Tuple(parts) = term
        && let [Term::Atom(op), meta, Term::List { items, tail: None }] = parts.as_slice()
        && op == "++"
        && let [lhs, rhs] = items.as_slice()
    {
        return Term::Tuple(vec![
            Term::Atom(op.clone()),
            meta.clone(),
            Term::List {
                items: vec![
                    strip_ignored_project_keys(lhs),
                    strip_ignored_project_keys(rhs),
                ],
                tail: None,
            },
        ]);
    }
    term.clone()
}

fn rewrite_project_def(def: &Term) -> Term {
    if definition(def, "project").is_none() {
        return def.clone();
    }
    let Term::Tuple(parts) = def else {
        return def.clone();
    };
    let [
        def_kw,
        meta,
        Term::List {
            items: def_args,
            tail: None,
        },
    ] = parts.as_slice()
    else {
        return def.clone();
    };
    let [
        head,
        Term::List {
            items: opts,
            tail: None,
        },
    ] = def_args.as_slice()
    else {
        return def.clone();
    };
    let new_opts = opts
        .iter()
        .map(|entry| {
            if let Term::Tuple(pair) = entry
                && let [Term::Atom(key), body] = pair.as_slice()
                && key == "do"
            {
                Term::Tuple(vec![
                    Term::Atom(key.clone()),
                    strip_ignored_project_keys(body),
                ])
            } else {
                entry.clone()
            }
        })
        .collect();
    Term::Tuple(vec![
        def_kw.clone(),
        meta.clone(),
        Term::List {
            items: vec![
                head.clone(),
                Term::List {
                    items: new_opts,
                    tail: None,
                },
            ],
            tail: None,
        },
    ])
}

fn def_name(def: &Term) -> Option<&str> {
    let [head, _] = call(def, "def").or_else(|| call(def, "defp"))? else {
        return None;
    };
    let head = match call(head, "when") {
        Some([inner, _]) => inner,
        _ => head,
    };
    let (name, _, _) = triple(head)?;
    atom(name)
}

fn collect_called_names(term: &Term, out: &mut BTreeSet<String>) {
    match term {
        Term::Tuple(items) => {
            if let [Term::Atom(name), _, args] = items.as_slice() {
                out.insert(name.clone());
                collect_called_names(args, out);
                return;
            }
            for item in items {
                collect_called_names(item, out);
            }
        }
        Term::List { items, tail } => {
            for item in items {
                collect_called_names(item, out);
            }
            if let Some(tail) = tail {
                collect_called_names(tail, out);
            }
        }
        Term::Map(entries) => {
            for (k, v) in entries {
                collect_called_names(k, out);
                collect_called_names(v, out);
            }
        }
        Term::Atom(_)
        | Term::Integer(_)
        | Term::Float(_)
        | Term::Binary(_)
        | Term::BitBinary { .. } => {}
    }
}

fn attr_name(def: &Term) -> Option<&str> {
    let [attr] = call(def, "@")? else {
        return None;
    };
    let (name, _, args) = triple(attr)?;
    matches!(super::list(args), Some([_])).then(|| atom(name))?
}

fn collect_used_attrs(term: &Term, out: &mut BTreeSet<String>) {
    if let Some([inner]) = call(term, "@")
        && let Some((name, _, args)) = triple(inner)
        && atom(args) == Some("nil")
        && let Some(attr) = atom(name)
    {
        out.insert(attr.to_owned());
        return;
    }
    match term {
        Term::Tuple(items) => {
            for item in items {
                collect_used_attrs(item, out);
            }
        }
        Term::List { items, tail } => {
            for item in items {
                collect_used_attrs(item, out);
            }
            if let Some(tail) = tail {
                collect_used_attrs(tail, out);
            }
        }
        Term::Map(entries) => {
            for (k, v) in entries {
                collect_used_attrs(k, out);
                collect_used_attrs(v, out);
            }
        }
        Term::Atom(_)
        | Term::Integer(_)
        | Term::Float(_)
        | Term::Binary(_)
        | Term::BitBinary { .. } => {}
    }
}

// The build consumes project and application, but an attribute in lib/
// can also call a public helper on the project's module. Keep its original
// definitions, private callees and constants out of the application itself.
pub(super) fn helpers(name: &Term, defs: &[Term]) -> Option<Term> {
    let public: BTreeSet<_> = defs
        .iter()
        .filter(|def| call(def, "def").is_some())
        .filter_map(def_name)
        .filter(|name| !matches!(*name, "project" | "application"))
        .map(str::to_owned)
        .collect();
    if public.is_empty() {
        return None;
    }
    let body = form("__block__", prune_defs(defs.to_vec(), public));
    Some(form(
        "defmodule",
        vec![name.clone(), Term::keywords(vec![("do", body)])],
    ))
}

fn prune_defs(rewritten: Vec<Term>, mut needed: BTreeSet<String>) -> Vec<Term> {
    for def in &rewritten {
        if def_name(def).is_none() && attr_name(def).is_none() {
            collect_called_names(def, &mut needed);
        }
    }
    loop {
        let before = needed.len();
        for def in &rewritten {
            if let Some(name) = def_name(def)
                && needed.contains(name)
            {
                collect_called_names(def, &mut needed);
            }
        }
        if needed.len() == before {
            break;
        }
    }
    let mut used_attrs = BTreeSet::new();
    for def in &rewritten {
        if def_name(def).is_some_and(|name| needed.contains(name))
            || (def_name(def).is_none() && attr_name(def).is_none())
        {
            collect_used_attrs(def, &mut used_attrs);
        }
    }
    loop {
        let before = used_attrs.len();
        for def in &rewritten {
            if let Some(name) = attr_name(def)
                && used_attrs.contains(name)
            {
                collect_used_attrs(def, &mut used_attrs);
                collect_called_names(def, &mut needed);
            }
        }
        if used_attrs.len() == before {
            break;
        }
    }
    rewritten
        .into_iter()
        .filter(|def| {
            if let Some(name) = def_name(def) {
                needed.contains(name)
            } else if let Some(name) = attr_name(def) {
                used_attrs.contains(name)
            } else {
                true
            }
        })
        .collect()
}

fn project_options_to_term(value: &Value) -> Option<Term> {
    let Value::List { items, tail: None } = value else {
        return None;
    };
    let mut converted = Vec::with_capacity(items.len());
    for item in items {
        let Value::Tuple(pair) = item else {
            return None;
        };
        let [Value::Atom(key), val] = pair.as_slice() else {
            return None;
        };
        let term = if PROJECT_BOOL_METADATA_KEYS.contains(&key.as_str()) {
            Term::Atom(if val.as_boolean()? { "true" } else { "false" }.to_owned())
        } else if PROJECT_IGNORED_KEYS.contains(&key.as_str()) {
            Term::Atom("nil".to_owned())
        } else {
            val.to_term()?
        };
        converted.push(Term::Tuple(vec![Term::Atom(key.clone()), term]));
    }
    Some(Term::List {
        items: converted,
        tail: None,
    })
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
        } else if !allowed_declaration(def) {
            return Err("unexpected declaration".into());
        }
    }
    if !project {
        return Err("missing project/0".into());
    }
    let callbacks = BTreeSet::from(["project".to_owned(), "application".to_owned()]);
    let rewritten = defs.iter().map(rewrite_project_def).collect();
    let body = form("__block__", prune_defs(rewritten, callbacks));
    let module = form(
        "defmodule",
        vec![name.clone(), Term::keywords(vec![("do", body)])],
    );
    let expansion = expand_file_with_host(&module, file, Rc::new(profile.clone()))
        .map_err(|reason| stopped(file, reason))?;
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
    if !warnings.checker.is_empty() || modules.len() != 1 {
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
    let project_value = program
        .call(&module.name, "project", Vec::new(), false)
        .map_err(|err| format!("project/0: {err:?}"))?;
    let options = project_options_to_term(&project_value)
        .ok_or_else(|| "unsupported project options".to_owned())?;
    let application = if app {
        let value = program
            .call(&module.name, "application", Vec::new(), false)
            .map_err(|err| format!("application/0: {err:?}"))?
            .to_term()
            .ok_or_else(|| "application/0 did not return data".to_owned())?;
        application(&value).ok_or("unsupported application options")?
    } else {
        Application::default()
    };
    validate(&options, application, profile).ok_or_else(|| "unsupported project options".into())
}

#[test]
fn manifest_constants_require_one_value_and_an_ordinary_name() {
    let accepts = |source| constant(&super::parse("mix.exs", source).unwrap().0);
    assert!(accepts("@project_name :native_project"));
    assert!(accepts("@roots [\"src\", \"lib\"]"));
    for source in [
        "@project_name",
        "@roots \"src\", \"lib\"",
        "@before_compile Hook",
        "@compile :debug_info",
        "@external_resource \"VERSION\"",
        "@behaviour Other",
        "@protocol true",
        "@impl true",
        "@on_load :init",
        "@doc false",
        "IO.puts(:unexpected)",
    ] {
        assert!(!accepts(source), "{source}");
    }
}

#[test]
fn phoenix_style_manifest_declarations_and_deps_are_accepted() {
    let source = r#"
defmodule SamplePhoenix.MixProject do
  use Mix.Project

  @version "0.1.0"
  @source_url "https://example.com/sample"
  @xref_exclude [Plug.Cowboy, :ssl]

  def project do
    [
      app: :sample_phoenix,
      version: @version,
      elixir: "~> 1.17",
      source_url: @source_url,
      elixirc_options: [no_warn_undefined: @xref_exclude],
      start_permanent: Mix.env() == :prod,
      compilers: [:phoenix_live_view] ++ Mix.compilers(),
      listeners: [Phoenix.CodeReloader],
      aliases: [setup: ["deps.get"], "compile.custom": &custom_compiler/1],
      docs: [groups_for_extras: groups_for_extras()],
      deps: deps()
    ]
  end

  def cli do
    [preferred_envs: [precommit: :test]]
  end

  defp groups_for_extras do
    [Guides: ~r/guides\/[^\/]+\.md/]
  end

  defp custom_compiler(_args) do
    require Logger
    Logger.info("unused during manifest evaluation")
  end

  defp deps do
    [
      {:phoenix, "1.8.17"},
      {:phoenix_live_reload, "~> 1.2", only: :dev},
      {:heroicons, github: "tailwindlabs/heroicons", tag: "v2.2.0", app: false, compile: false}
    ]
  end
end
"#;
    let (forms, _) = super::parse("mix.exs", source).unwrap();
    let (name, defs) = super::declarations(&forms).unwrap();
    let lib = exnative_expander::library::Library::bootstrap();
    let profile = Profile {
        environment: "prod".into(),
        target: "host".into(),
        library: lib,
    };
    let mut warnings = Vec::new();
    let manifest = evaluate("mix.exs", name, defs, &profile, &mut warnings).unwrap();
    assert_eq!(manifest.app, "sample_phoenix");
    assert_eq!(manifest.deps.len(), 2);
    assert_eq!(manifest.deps[0].app, "phoenix");
    assert!(
        manifest.deps[0].compile && manifest.deps[0].runtime && manifest.deps[0].path.is_none()
    );
    assert_eq!(manifest.deps[1].app, "heroicons");
    assert!(!manifest.deps[1].compile && !manifest.deps[1].runtime);

    let bad = source.replace("version: @version,", "version: @version, custom: true,");
    let (bad_forms, _) = super::parse("mix.exs", &bad).unwrap();
    let (bad_name, bad_defs) = super::declarations(&bad_forms).unwrap();
    assert!(evaluate("mix.exs", bad_name, bad_defs, &profile, &mut warnings).is_err());
}
