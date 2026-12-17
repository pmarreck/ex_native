//! Compile runtime configuration as an ordinary module in the project.
//! Stage the values in source order, merge the settings for each key and
//! hydrate the applications only after the script has run successfully.
use super::super::{atom, get, list, triple, tuple};
use super::{
    Compilation, Diagnostic, Failure, Graph, References, Term, Unit, config_references, env, fs,
    parse, utf8,
};
use std::collections::{BTreeMap, BTreeSet};

const MODULE: &str = "ExNative.RuntimeConfig";
const SKELETON: &str = r#"
defmodule ExNative.RuntimeConfig do
  def load, do: :__runtime_body__

  defp combine(_, [], later), do: later
  defp combine(_, first, []), do: first
  defp combine(key, [first], [later]), do: [merge(key, first, later)]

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

// Represent each staged write by a singleton list. An empty list
// means no write. This keeps both nil and [] available as values and
// gives an absent branch no influence on the inferred element type.
#[derive(Default)]
struct Script {
    locals: choices::Locals,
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

// Config's environment and target name the build. Resolve calls before
// staging values, without rewriting quoted data or qualified calls.
fn resolve_selectors(term: &mut Term) {
    if let Some(value) = selector(term) {
        *term = value;
        return;
    }
    if matches!(triple(term), Some((op, _, _)) if atom(op) == Some("quote")) {
        return;
    }
    match term {
        Term::Tuple(items) => {
            for item in items {
                resolve_selectors(item);
            }
        }
        Term::List { items, tail } => {
            for item in items {
                resolve_selectors(item);
            }
            if let Some(item) = tail {
                resolve_selectors(item);
            }
        }
        _ => (),
    }
}

impl Script {
    fn statement(&mut self, term: &Term) -> Result<(), String> {
        if matches!(atom(term), Some("ok" | "nil")) {
            return Ok(());
        }
        let mut resolved;
        let term = if self.imported
            && matches!(triple(term), Some((op, _, _)) if matches!(atom(op), Some("=" | "config")))
        {
            resolved = term.clone();
            resolve_selectors(&mut resolved);
            &resolved
        } else {
            term
        };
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
            ("=", [variable, value]) => {
                choices::assign(&mut self.locals, variable, value);
                self.steps.push(term.clone());
            }
            ("if" | "unless", [condition, branches]) if self.imported => {
                if let Some(selected) = selected(condition) {
                    let branch = if selected == (op == "if") {
                        "do"
                    } else {
                        "else"
                    };
                    if let Some(body) = get(branches, branch) {
                        self.statement(body)?
                    }
                } else {
                    let mut condition = condition.clone();
                    resolve_selectors(&mut condition);
                    self.conditional(op, meta, &condition, branches)?
                }
            }
            ("config", [Term::Atom(app), rest @ ..]) if self.imported => {
                let mut pairs = Vec::new();
                match rest {
                    [key, value] if literal(key).is_none() => {
                        return self.selected_write(app, key, value, meta);
                    }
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
                    choices::invalidate(&mut self.locals, &value);
                    record(
                        &self.locals,
                        &mut self.boot,
                        vec![app.clone(), key.clone()],
                        &value,
                    );
                    bindings.push(self.bind((app.clone(), key), meta));
                    inputs.push(Term::list(vec![value]));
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

    /// Evaluate the computed key and value once, even when several
    /// destination settings can be selected at startup.
    fn selected_write(
        &mut self,
        app: &str,
        key: &Term,
        value: &Term,
        meta: &Term,
    ) -> Result<(), String> {
        let keys = choices::keys(&self.locals, key)
            .ok_or("configuration key is not literal or a finite choice of atoms")?;
        choices::invalidate(&mut self.locals, key);
        choices::invalidate(&mut self.locals, value);
        let selected = self.fresh(meta);
        let input = self.fresh(meta);
        self.steps.push(call(
            "=",
            vec![
                call("{}", vec![selected.clone(), input.clone()]),
                call("{}", vec![key.clone(), value.clone()]),
            ],
        ));
        let optional = keys.len() > 1;
        for name in keys {
            let mut writes = Vec::new();
            record(
                &self.locals,
                &mut writes,
                vec![app.into(), name.clone()],
                value,
            );
            for mut write in writes {
                write.optional |= optional;
                self.boot.push(write);
            }
            let condition = call("==", vec![selected.clone(), Term::atom(&name)]);
            let branch = Term::keywords(vec![
                ("do", Term::list(vec![input.clone()])),
                ("else", Term::list(vec![])),
            ]);
            let local = self.bind((app.into(), name), meta);
            self.steps
                .push(call("=", vec![local, call("if", vec![condition, branch])]));
        }
        Ok(())
    }

    /// Run one branch at boot. Both branches return their staged values
    /// in the same key order, while the statements inside each branch
    /// keep their original order and local bindings. The condition and
    /// every assignment are evaluated once.
    fn conditional(
        &mut self,
        op: &str,
        meta: &Term,
        condition: &Term,
        branches: &Term,
    ) -> Result<(), String> {
        choices::invalidate(&mut self.locals, condition);
        let branch = |label| -> Result<Self, String> {
            let mut nested = Self {
                imported: self.imported,
                locals: self.locals.clone(),
                next: self.next,
                ..Default::default()
            };
            if let Some(body) = get(branches, label) {
                nested.statement(body)?;
            } else if label == "do" {
                return Err("runtime configuration needs a do branch".into());
            }
            Ok(nested)
        };
        let yes = branch("do")?;
        let no = branch("else")?;
        self.next = yes.next.max(no.next);
        let keys = yes
            .values
            .keys()
            .chain(no.values.keys())
            .cloned()
            .collect::<BTreeSet<_>>();
        let bindings = keys
            .iter()
            .map(|key| self.bind(key.clone(), meta))
            .collect();
        let branch_result = |mut branch: Self| {
            let values = call(
                "{}",
                keys.iter()
                    .map(|key| {
                        branch
                            .values
                            .remove(key)
                            .unwrap_or_else(|| Term::list(vec![]))
                    })
                    .collect(),
            );
            branch.steps.push(values);
            (call("__block__", branch.steps), branch.boot)
        };
        let (yes, left) = branch_result(yes);
        let (no, right) = branch_result(no);
        self.boot.extend(choices::statements(left, right));
        let options = Term::keywords(vec![("do", yes), ("else", no)]);
        let value = Term::call(
            Term::atom(op),
            meta.clone(),
            Term::list(vec![condition.clone(), options]),
        );
        self.steps.push(Term::call(
            Term::atom("="),
            meta.clone(),
            Term::list(vec![call("{}", bindings), value]),
        ));
        Ok(())
    }

    fn fresh(&mut self, meta: &Term) -> Term {
        // Macro context keeps these bindings separate from the script.
        let local = Term::call(
            Term::atom(&format!("runtime_value_{}", self.next)),
            meta.clone(),
            Term::atom("Elixir.ExNative.RuntimeConfig"),
        );
        self.next += 1;
        local
    }

    fn bind(&mut self, entry: (String, String), meta: &Term) -> Term {
        let local = self.fresh(meta);
        let merged = match self.values.remove(&entry) {
            Some(old) => call("combine", vec![Term::atom(&entry.1), old, local.clone()]),
            None => local.clone(),
        };
        self.values.insert(entry, merged);
        local
    }

    fn body(mut self, graph: &Graph) -> Term {
        for ((app, key), value) in std::mem::take(&mut self.values) {
            if !graph.paths.contains_key(&app) && app != "elixir" {
                continue;
            }
            let staged = self.fresh(&Term::list(vec![]));
            self.steps.push(call("=", vec![staged.clone(), value]));
            let app = Term::atom(&app);
            let key = Term::atom(&key);
            let old = application("get_env", vec![app.clone(), key.clone()]);
            let merged = call(
                "combine",
                vec![key.clone(), Term::list(vec![old]), staged.clone()],
            );
            let write = application(
                "put_env",
                vec![
                    app,
                    key,
                    call("hd", vec![merged]),
                    Term::keywords(vec![("persistent", Term::atom("true"))]),
                ],
            );
            self.steps.push(call(
                "if",
                vec![
                    call("!=", vec![staged, Term::list(vec![])]),
                    Term::keywords(vec![("do", write), ("else", Term::atom("ok"))]),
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

pub(super) fn prepare(graph: &mut Graph, root: &str, out: &mut Compilation) -> Result<(), Failure> {
    let path = graph.paths[root].join("config/runtime.exs");
    if !path.try_exists().map_err(|e| e.to_string())? {
        return Ok(());
    }
    let file = utf8(&path)?;
    let text = fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
    let (forms, warnings) = super::super::parse_source(file, &text)?;
    crate::explicit_else::check_source(file, &forms)?;
    out.warnings.extend(warnings);
    let mut script = Script::default();
    script
        .statement(&forms)
        .map_err(|e| Failure(Diagnostic::error("EXN-UNSUPPORTED", format!("{file}: {e}"))))?;
    let mut refs = References {
        boot: std::mem::take(&mut script.boot),
        ..Default::default()
    };
    refs.source.files.push(file.into());
    refs.source.add(0, config_references(&forms));
    out.references.push(refs);
    let (mut module, _) = parse(file, SKELETON)?;
    out.project.runtime_settings = Some(script.values.keys().cloned().collect());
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

#[derive(Clone)]
pub(crate) enum BootValue {
    Choices(Vec<Choice>),
    Keyword,
    Dynamic,
}

#[derive(Clone)]
pub(crate) struct BootWrite {
    pub(crate) pair_sites: BTreeMap<(usize, usize), (usize, usize)>,
    pub(crate) path: Vec<String>,
    pub(crate) value: BootValue,
    pub(crate) optional: bool,
}

impl BootWrite {
    pub(crate) fn replaces(&self, leaf: &[String], at: &[String]) -> bool {
        leaf == at || (leaf.starts_with(at) && !matches!(self.value, BootValue::Keyword))
    }
}

mod choices;
use choices::record;
pub(super) use choices::setting_sites;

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
                if std::ptr::eq(file, source)
                    && matches!(&write.value, BootValue::Choices(names) if names.iter().any(|(_, pos)| *pos == Some(site)))
                {
                    return true;
                }
                if !write.optional {
                    return false;
                }
            }
        }
    }
    if !file.boot.is_empty() {
        return false;
    }
    for write in file.settings.iter().rev() {
        if write.replaces(path, &write.path) {
            if let BootValue::Choices(names) = &write.value {
                return names.iter().any(|(_, pos)| *pos == Some(site));
            }
            return false;
        }
    }
    true
}
