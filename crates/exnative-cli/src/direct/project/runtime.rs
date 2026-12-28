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
const COMBINE: &str = r#"
  defp combine(_, [], later), do: later
  defp combine(_, first, []), do: first
  defp combine(key, [first], [later]), do: [merge(key, first, later)]

"#;
const MERGE: &str = r#"
  defp merge(_key, original, replacement) do
    if Keyword.keyword?(original) and Keyword.keyword?(replacement) do
      Keyword.merge(original, replacement, &merge/3)
    else
      replacement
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
    combines: bool,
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
            && matches!(triple(term), Some((op, _, _)) if matches!(atom(op), Some("=" | "config" | "case" | "cond")))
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
                if self.locals.literal(name).as_deref() == Some("Elixir.Config")
                    && matches!(list(opts), Some([pair]) if matches!(tuple(pair), [key, flag] if atom(key) == Some("warn") && matches!(atom(flag),Some("true" | "false")))) =>
            {
                self.imported = true
            }
            ("import", [name]) if self.locals.literal(name).as_deref() == Some("Elixir.Config") => {
                self.imported = true
            }
            ("alias", _) => self.steps.push(term.clone()),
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
                        self.selected_branch(meta, body)?
                    }
                } else {
                    let mut condition = condition.clone();
                    resolve_selectors(&mut condition);
                    self.conditional(op, meta, &[condition], branches)?
                }
            }
            ("case", [_, options]) | ("cond", [options]) if self.imported => {
                self.conditional(op, meta, &args[..args.len() - 1], options)?
            }
            ("config", [app, rest @ ..]) if self.imported => self.config(app, rest, meta)?,
            _ => return Err(format!("unsupported configuration statement {op}")),
        }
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
        self.merge_write(entry, local.clone());
        local
    }

    fn merge_write(&mut self, entry: (String, String), local: Term) {
        let merged = match self.values.remove(&entry) {
            Some(old) => {
                self.combines = true;
                call("combine", vec![Term::atom(&entry.1), old, local])
            }
            None => local,
        };
        self.values.insert(entry, merged);
    }

    fn body(mut self) -> Term {
        for ((app, key), value) in std::mem::take(&mut self.values) {
            let staged = self.fresh(&Term::list(vec![]));
            self.steps.push(call("=", vec![staged.clone(), value]));
            let app = Term::atom(&app);
            let key = Term::atom(&key);
            let old = application("get_env", vec![app.clone(), key.clone()]);
            // The write runs only for a nonempty staged singleton. Calling
            // combine here would introduce its empty-update branch into
            // the inferred result, including nil for a new setting.
            let merged = call(
                "merge",
                vec![key.clone(), old, call("hd", vec![staged.clone()])],
            );
            let write = application(
                "put_env",
                vec![
                    app,
                    key,
                    merged,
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
    let directory = &graph.paths[root];
    let path = directory
        .join(&graph.config_path)
        .with_file_name("runtime.exs");
    if !path.try_exists().map_err(|e| e.to_string())? {
        return Ok(());
    }
    let path = path
        .canonicalize()
        .map_err(|err| format!("{}: {err}", path.display()))?;
    let relative = path.strip_prefix(directory).map_err(|_| {
        format!(
            "{}: runtime configuration outside application",
            path.display()
        )
    })?;
    let file = utf8(&path)?;
    let text = fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
    let (forms, warnings) = super::super::parse_source(file, &text)?;
    crate::explicit_else::check_source(file, &forms)?;
    out.warnings.extend(warnings);
    let mut refs = References::default();
    refs.source.files.push(file.into());
    refs.source.add(0, config_references(&forms));
    let mut script = Script {
        locals: choices::Locals::from_source(&refs.source),
        ..Default::default()
    };
    script
        .statement(&forms)
        .map_err(|e| Failure(Diagnostic::error("EXN-UNSUPPORTED", format!("{file}: {e}"))))?;
    refs.boot = std::mem::take(&mut script.boot).into();
    out.project.runtime_writes = refs.boot.clone();
    out.references.push(refs);
    out.project.runtime_settings = Some(script.values.keys().cloned().collect());
    // Bundled resources have application specifications but no Mix
    // project path. Their runtime writes use the same loader as the root.
    script.values.retain(|(app, _), _| {
        matches!(app.as_str(), "kernel" | "stdlib" | "elixir")
            || graph.specs.iter().any(|spec| &spec.app == app)
    });
    // Only emit private helpers used by this script. A single write
    // per setting never has two pending updates to combine.
    let combine = if script.combines { COMBINE } else { "" };
    let merge = if script.combines || !script.values.is_empty() {
        MERGE
    } else {
        ""
    };
    let skeleton =
        format!("defmodule {MODULE} do\n  def load, do: :__runtime_body__\n{combine}{merge}end\n");
    let (mut module, _) = parse(file, &skeleton)?;
    let mut body = Some(script.body());
    insert(&mut module, &mut body);
    assert!(body.is_none(), "missing loader body");
    graph.units.push(Unit {
        app: root.into(),
        file: file.into(),
        relative: utf8(relative)?.into(),
        forms: module.into(),
        attributes: None,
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
    // Unlike an optional keyword update, a field of a replacement
    // map cannot inherit the prior value when a branch omits it.
    Partial {
        atoms: Vec<Choice>,
        absent: bool,
        non_atom: bool,
    },
    Keyword,
    Map,
    OpenMap,
    NonAtom,
    Dynamic,
}

#[derive(Clone)]
pub(crate) struct BootWrite {
    pub(crate) element_sites: BTreeMap<(usize, usize), (usize, Option<usize>)>,
    pub(crate) path: Vec<String>,
    pub(crate) value: BootValue,
    pub(crate) optional: bool,
}

impl BootValue {
    pub(crate) fn source_atoms(&self) -> Option<&[Choice]> {
        match self {
            Self::Choices(atoms) | Self::Partial { atoms, .. } => Some(atoms),
            Self::Dynamic | Self::Keyword | Self::Map | Self::OpenMap | Self::NonAtom => None,
        }
    }
}

impl BootWrite {
    pub(crate) fn replaces(&self, leaf: &[String], at: &[String]) -> bool {
        leaf == at || (leaf.starts_with(at) && !matches!(self.value, BootValue::Keyword))
    }
}

mod branches;
mod choices;
mod writes;
pub(super) use choices::SettingSites;

pub(in crate::direct) fn last_setting<'a>(
    files: &'a [References],
    path: &[String],
) -> Option<(&'a References, &'a BootWrite)> {
    files
        .iter()
        .flat_map(|file| {
            file.settings
                .iter()
                .rev()
                .find(|(_, w)| w.replaces(path, &w.path))
                .map(|(index, write)| (*index, file, write))
        })
        .max_by_key(|(index, _, _)| *index)
        .map(|(_, file, write)| (file, write))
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
                if std::ptr::eq(file, source)
                    && write
                        .value
                        .source_atoms()
                        .is_some_and(|names| names.iter().any(|(_, pos)| *pos == Some(site)))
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
    let Some((source, write)) = last_setting(files, path) else {
        return true;
    };
    std::ptr::eq(file, source)
        && matches!(&write.value, BootValue::Choices(names) if names.iter().any(|(_, pos)| *pos == Some(site)))
}

// Walk back from the last assignment to this particular field, stopping
// at its enclosing list. Unrelated keys from prior config calls can shift
// absolute row numbers in the merged setting.
pub(in crate::direct) fn keyword_active(
    files: &[References],
    file: &References,
    path: &[String],
    site: (usize, usize),
    rows: &std::collections::BTreeSet<(Option<bool>, usize)>,
) -> bool {
    let across_calls = rows.iter().any(|(source, _)| *source == Some(true));
    let selected = |runtime: bool, rank: usize, write: &BootWrite| {
        (rows.contains(&(None, rank)) || rows.contains(&(Some(runtime), rank)))
            && matches!(&write.value, BootValue::Choices(names) if names.iter().any(|(_, at)| *at == Some(site)))
    };
    for source in files.iter().rev() {
        if let Some(end) = source.boot.iter().rposition(|w| w.replaces(path, &w.path)) {
            if std::ptr::eq(source, file)
                && source.boot[..=end]
                    .iter()
                    .rev()
                    // Optional orders identify a field by its reverse
                    // position across the whole runtime configuration.
                    .take_while(|w| across_calls || w.path.len() >= path.len())
                    .filter(|w| w.path == path)
                    .enumerate()
                    .any(|(rank, w)| selected(true, rank, w))
            {
                return true;
            }
            if !source.boot[end].optional {
                return false;
            }
        }
    }
    // A map's children follow its parent in source order. Count
    // duplicate parents, including rows with no matching child. A
    // merged configuration may have unrelated keys before this list.
    if path.len() > 3
        && let Some((source, parent)) = last_setting(files, &path[..3])
        && matches!(parent.value, BootValue::Dynamic)
    {
        if !std::ptr::eq(source, file) {
            return false;
        }
        let mut rank = 0;
        let mut field = None;
        // Later merges can append unrelated keys. Start at the
        // winning parent and include its children in the reverse scan.
        let Some(end) = file
            .settings
            .iter()
            .rposition(|(_, write)| std::ptr::eq(write, parent))
        else {
            return false;
        };
        let limit = end
            + 1
            + file.settings[end + 1..]
                .iter()
                .take_while(|(_, write)| write.path.len() > 3)
                .count();
        for (_, write) in file.settings[..limit].iter().rev() {
            if write.path.len() < 3 {
                break;
            }
            if write.path == path && field.is_none() {
                field = Some(write);
            }
            if write.path.len() == 3 {
                if write.path == path[..3] {
                    if field.is_some_and(|w| selected(false, rank, w)) {
                        return true;
                    }
                    rank += 1;
                }
                field = None;
            }
        }
        return false;
    }
    let Some((source, winner)) = last_setting(files, path) else {
        return false;
    };
    if !std::ptr::eq(source, file) {
        return false;
    }
    file.settings
        .iter()
        .rev()
        .skip_while(|(_, w)| !std::ptr::eq(w, winner))
        .take_while(|(_, w)| w.path.len() >= path.len())
        .filter(|(_, w)| w.path == path)
        .enumerate()
        .any(|(row, (_, w))| selected(false, row, w))
}
