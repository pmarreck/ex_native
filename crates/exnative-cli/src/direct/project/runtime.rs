//! Compile runtime configuration as an ordinary module in the project.
//! Stage the values in source order, merge the settings for each key and
//! hydrate the applications only after the script has run successfully.
use super::super::{atom, get, list, triple, tuple};
use super::{Compilation, Graph, References, Term, Unit, config_references, env, fs, parse, utf8};
use std::collections::{BTreeMap, BTreeSet};

const MODULE: &str = "ExNative.RuntimeConfig";
const SKELETON: &str = r#"
defmodule ExNative.RuntimeConfig do
  def load, do: :__runtime_body__

  defp merge(_key, original, replacement) do
    if Keyword.keyword?(original) and Keyword.keyword?(replacement) do
      Keyword.merge(original, replacement, &merge/3)
    else
      replacement
    end
  end
end
"#;

fn call(name: &str, args: Vec<Term>) -> Term {
    Term::call(Term::atom(name), Term::list(vec![]), Term::list(args))
}

fn application(name: &str, args: Vec<Term>) -> Term {
    Term::call(
        call(
            ".",
            vec![Term::atom("Elixir.Application"), Term::atom(name)],
        ),
        Term::list(vec![]),
        Term::list(args),
    )
}

fn literal(term: &Term) -> Option<String> {
    if let Some(name) = atom(term) {
        return Some(name.to_owned());
    }
    let (op, _, parts) = triple(term)?;
    if atom(op)? != "__aliases__" {
        return None;
    }
    let parts = list(parts)?.iter().map(atom).collect::<Option<Vec<_>>>()?;
    if parts.first() == Some(&"Elixir") {
        Some(parts.join("."))
    } else {
        Some(format!("Elixir.{}", parts.join(".")))
    }
}

#[derive(Default)]
struct Script {
    boot: Vec<BootWrite>,
    imported: bool,
    values: BTreeMap<(String, String), Term>,
    steps: Vec<Term>,
    next: usize,
}

fn selector(term: &Term) -> Option<Term> {
    let (op, _, args) = triple(term)?;
    let [] = list(args)? else { return None };
    let (var, default) = match atom(op)? {
        "config_env" => ("MIX_ENV", "dev"),
        "config_target" => ("MIX_TARGET", "host"),
        _ => return None,
    };
    Some(Term::atom(
        &env::var(var).unwrap_or_else(|_| default.to_owned()),
    ))
}

impl Script {
    fn statement(&mut self, term: &Term) -> Result<(), String> {
        let Some((Term::Atom(op), meta, args)) = triple(term) else {
            return Err("expected a configuration statement".into());
        };
        let args = list(args).ok_or("invalid configuration statement")?;
        match (op.as_str(), args) {
            ("__block__", items) => {
                for item in items {
                    self.statement(item)?
                }
            }
            ("import", [name, opts])
                if literal(name).as_deref() == Some("Elixir.Config")
                    && matches!(list(opts), Some([pair]) if matches!(tuple(pair), [key, flag] if atom(key) == Some("warn") && matches!(atom(flag),Some("true" | "false")))) =>
            {
                self.imported = true
            }
            ("import", [name]) if literal(name).as_deref() == Some("Elixir.Config") => {
                self.imported = true
            }
            ("=", [_, _]) => self.steps.push(term.clone()),
            ("if" | "unless", [condition, branches]) if self.imported => {
                let selected =
                    selected(condition).ok_or("unsupported runtime configuration condition")?;
                let branch = if selected == (op == "if") {
                    "do"
                } else {
                    "else"
                };
                if let Some(body) = get(branches, branch) {
                    self.statement(body)?
                }
            }
            ("config", [Term::Atom(app), rest @ ..]) if self.imported => {
                let mut pairs = Vec::new();
                match rest {
                    [key, value] => pairs.push((
                        literal(key).ok_or("configuration key is not literal")?,
                        value.clone(),
                    )),
                    [opts] => {
                        for pair in list(opts).ok_or("expected literal keyword options")? {
                            let [Term::Atom(key), value] = tuple(pair) else {
                                return Err("expected a keyword pair".into());
                            };
                            pairs.push((key.clone(), value.clone()));
                        }
                    }
                    _ => return Err("invalid config arity".into()),
                }
                let mut keys = BTreeSet::new();
                let mut bindings = Vec::new();
                let mut inputs = Vec::new();
                for (key, value) in pairs {
                    if !keys.insert(key.clone()) {
                        return Err(format!("repeated configuration key {key}"));
                    }
                    // Macro context keeps these bindings separate from the script.
                    let local = Term::call(
                        Term::atom(&format!("runtime_value_{}", self.next)),
                        meta.clone(),
                        Term::atom("Elixir.ExNative.RuntimeConfig"),
                    );
                    self.next += 1;
                    record(&mut self.boot, vec![app.clone(), key.clone()], &value);
                    let entry = (app.clone(), key.clone());
                    let merged = if let Some(old) = self.values.remove(&entry) {
                        call("merge", vec![Term::atom(&key), old, local.clone()])
                    } else {
                        local.clone()
                    };
                    self.values.insert(entry, merged);
                    bindings.push(local);
                    inputs.push(value);
                }
                if !inputs.is_empty() {
                    self.steps.push(Term::call(
                        Term::atom("="),
                        meta.clone(),
                        Term::list(vec![call("{}", bindings), call("{}", inputs)]),
                    ));
                }
            }
            ("config", _) if self.imported => {
                return Err("configuration application is not a literal atom".into());
            }
            _ => return Err(format!("unsupported configuration statement {op}")),
        }
        Ok(())
    }

    fn body(mut self, graph: &Graph) -> Term {
        for ((app, key), value) in self.values {
            if !graph.paths.contains_key(&app) && app != "elixir" {
                continue;
            }
            let app = Term::atom(&app);
            let key = Term::atom(&key);
            let old = application("get_env", vec![app.clone(), key.clone()]);
            let merged = call("merge", vec![key.clone(), old, value]);
            self.steps.push(application(
                "put_env",
                vec![
                    app,
                    key,
                    merged,
                    Term::keywords(vec![("persistent", Term::atom("true"))]),
                ],
            ));
        }
        self.steps.push(Term::atom("ok"));
        call("__block__", self.steps)
    }
}

fn selected(condition: &Term) -> Option<bool> {
    let (op, _, args) = triple(condition)?;
    let [left, right] = list(args)? else {
        return None;
    };
    let equal = selector(left)? == Term::atom(atom(right)?);
    match atom(op)? {
        "==" | "===" => Some(equal),
        "!=" | "!==" => Some(!equal),
        _ => None,
    }
}

fn insert(node: &mut Term, body: &mut Option<Term>) {
    if atom(node) == Some("__runtime_body__") {
        *node = body.take().expect("one loader body");
    } else if let Term::Tuple(items) | Term::List { items, .. } = node {
        for item in items {
            insert(item, body)
        }
    }
}

pub(super) fn prepare(graph: &mut Graph, root: &str, out: &mut Compilation) -> Result<(), String> {
    let path = graph.paths[root].join("config/runtime.exs");
    if !path.try_exists().map_err(|e| e.to_string())? {
        return Ok(());
    }
    let file = utf8(&path)?;
    let text = fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
    let (forms, warnings) = parse(file, &text)?;
    crate::explicit_else::check_source(file, &forms)?;
    out.warnings.extend(warnings);
    let mut script = Script::default();
    script
        .statement(&forms)
        .map_err(|e| format!("{file}: {e}"))?;
    let mut refs = References {
        boot: std::mem::take(&mut script.boot),
        ..Default::default()
    };
    refs.source.files.push(file.into());
    refs.source.add(0, config_references(&forms));
    out.references.push(refs);
    let (mut module, _) = parse(file, SKELETON)?;
    let mut body = Some(script.body(graph));
    insert(&mut module, &mut body);
    assert!(body.is_none(), "missing loader body");
    graph.units.push(Unit {
        app: root.into(),
        file: file.into(),
        relative: "config/runtime.exs".into(),
        forms: module,
    });
    out.project.runtime_loader = Some(MODULE.into());
    Ok(())
}

// Only unconditional literals in the selected branch can establish a
// receiver at compile time. Unknown values still supersede earlier ones.
type Choice = (String, Option<(usize, usize)>);

pub(crate) enum BootValue {
    Choices(Vec<Choice>),
    Keyword,
    Dynamic,
}

pub(crate) struct BootWrite {
    pub(crate) path: Vec<String>,
    pub(crate) value: BootValue,
}

impl BootWrite {
    pub(crate) fn replaces(&self, leaf: &[String], at: &[String]) -> bool {
        leaf == at || (leaf.starts_with(at) && !matches!(self.value, BootValue::Keyword))
    }
}

fn record(out: &mut Vec<BootWrite>, path: Vec<String>, term: &Term) {
    if let Some(items) = list(term)
        && let Some(fields) = items
            .iter()
            .map(|pair| {
                let [Term::Atom(key), value] = tuple(pair) else {
                    return None;
                };
                Some((key, value))
            })
            .collect::<Option<Vec<_>>>()
    {
        out.push(BootWrite {
            path: path.clone(),
            value: BootValue::Keyword,
        });
        for (key, value) in fields {
            let mut child = path.clone();
            child.push(key.clone());
            record(out, child, value);
        }
        return;
    }
    let mut names = Vec::new();
    let value = if choices(term, &mut names).is_some() {
        BootValue::Choices(names)
    } else {
        BootValue::Dynamic
    };
    out.push(BootWrite { path, value });
}

// Both arms can execute at startup. If even one choice escapes the
// compiled set, reject the whole receiver instead of a partial bound.
fn choices(term: &Term, out: &mut Vec<Choice>) -> Option<()> {
    if let Some(name) = literal(term) {
        let site = triple(term).and_then(|(_, meta, _)| super::super::receivers::position(meta));
        out.push((name, site));
        return Some(());
    }
    let (op, _, args) = triple(term)?;
    if !matches!(atom(op)?, "if" | "unless") {
        return None;
    }
    let [_, branches] = list(args)? else {
        return None;
    };
    choices(get(branches, "do")?, out)?;
    choices(get(branches, "else")?, out)
}

// Match the winning assignment by location even when another branch,
// sibling or build-time default uses the very same atom.
pub(in crate::direct) fn active(
    files: &[References],
    file: &References,
    path: &[String],
    site: (usize, usize),
) -> bool {
    for source in files.iter().rev() {
        for write in source.boot.iter().rev() {
            if write.replaces(path, &write.path) {
                return std::ptr::eq(file, source)
                    && matches!(&write.value, BootValue::Choices(names) if names.iter().any(|(_, pos)| *pos == Some(site)));
            }
        }
    }
    file.boot.is_empty()
}
