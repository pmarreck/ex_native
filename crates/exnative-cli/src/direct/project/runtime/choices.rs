//! Collect possible module names independently for each configured leaf.
//! The generated loader still evaluates the original expression exactly
//! once. A dynamic alternative cannot be justified by a literal sibling.
use super::{BootValue, BootWrite, Term, atom, get, list, literal, triple, tuple};
use exnative_syntax::aliases::table::Table;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

mod map;
mod pattern;
pub(super) use pattern::bind;

#[derive(Clone, Default)]
pub(super) struct Locals {
    aliases: Rc<BTreeMap<(usize, usize), String>>,
    bindings: BTreeMap<String, Vec<BootWrite>>,
    build_settings: bool,
}
impl Locals {
    // Configuration expressions retain their original alias syntax for
    // expansion. Use the same source table as the reachability report to
    // identify each value, including names shadowed inside a branch.
    pub(super) fn from_source(table: &Table) -> Self {
        let mut aliases = BTreeMap::new();
        for (module, facts) in &table.modules {
            for fact in facts {
                if !fact.assumed && !fact.typespec && !fact.template {
                    aliases.insert((fact.line, fact.column), module.clone());
                }
            }
        }
        Self {
            aliases: Rc::new(aliases),
            ..Default::default()
        }
    }

    pub(super) fn literal(&self, term: &Term) -> Option<String> {
        if let Some((op, meta, _)) = triple(term)
            && atom(op) == Some("__aliases__")
            && let Some(site) = crate::direct::receivers::position(meta)
            && let Some(module) = self.aliases.get(&site)
        {
            return Some(module.clone());
        }
        literal(term)
    }
}

pub(super) fn variable(term: &Term) -> Option<&str> {
    let (name, _, context) = triple(term)?;
    (atom(context) == Some("nil")).then_some(atom(name)?)
}

// Keep the values at assignment time. Rebinding a variable later cannot
// change the contents of a keyword list built from an earlier version.
pub(super) fn assign(locals: &mut Locals, pattern: &Term, value: &Term) {
    let mut result = Vec::new();
    if let Some((op, _, args)) = triple(value)
        && atom(op) == Some("=")
        && let Some([inner, right]) = list(args)
    {
        assign(locals, inner, right);
        record(locals, &mut result, Vec::new(), inner);
    } else {
        invalidate(locals, value);
        record(locals, &mut result, Vec::new(), value);
    }
    if let Some(name) = variable(pattern) {
        locals.bindings.insert(name.to_owned(), result);
    } else {
        locals.bindings.clear();
    }
}

// Unknown nested assignments may rebind a captured value. Forget the
// affected name instead of validating a later use against a stale value.
pub(super) fn invalidate(locals: &mut Locals, value: &Term) {
    // Writes in clause bodies cannot rebind an outer variable. Only
    // evaluation of the subject can affect subsequent expressions.
    if let Some((op, _, args)) = triple(value) {
        match (atom(op), list(args)) {
            (Some("case" | "if" | "unless"), Some([subject, _])) => {
                invalidate(locals, subject);
                return;
            }
            (Some("cond"), Some([_])) => return,
            _ => {}
        }
    }
    if locals.bindings.is_empty() {
        return;
    }
    if let Some((op, _, args)) = triple(value)
        && atom(op) == Some("=")
        && let Some([pattern, _]) = list(args)
    {
        match variable(pattern) {
            Some(key) => {
                locals.bindings.remove(key);
            }
            None => locals.bindings.clear(),
        }
    }
    if let Term::Tuple(items) | Term::List { items, .. } = value {
        for item in items {
            invalidate(locals, item);
        }
    }
}

pub(super) fn keys(locals: &Locals, key: &Term) -> Option<BTreeSet<String>> {
    let mut writes = Vec::new();
    record(locals, &mut writes, Vec::new(), key);
    let [
        BootWrite {
            path,
            value: BootValue::Choices(choices),
            optional: false,
            ..
        },
    ] = writes.as_slice()
    else {
        return None;
    };
    (path.is_empty() && !choices.is_empty())
        .then(|| choices.iter().map(|(key, _)| key.clone()).collect())
}

fn append(out: &mut Vec<BootWrite>, prefix: &[String], writes: &[BootWrite]) {
    for write in writes {
        let mut next = prefix.to_vec();
        next.extend_from_slice(&write.path);
        out.push(BootWrite {
            path: next,
            value: write.value.clone(),
            optional: write.optional,
            element_sites: write.element_sites.clone(),
        });
    }
}

fn literal_non_atom(term: &Term) -> bool {
    if matches!(
        term,
        Term::Integer(_) | Term::Float(_) | Term::Binary(_) | Term::BitBinary { .. }
    ) {
        return true;
    }
    // A signed literal has a unary operator in the quoted source.
    triple(term).is_some_and(|(op, _, args)| {
        matches!(atom(op), Some("-" | "+"))
            && matches!(list(args), Some([Term::Integer(_) | Term::Float(_)]))
    })
}

pub(super) fn record(locals: &Locals, out: &mut Vec<BootWrite>, path: Vec<String>, term: &Term) {
    // Only the last expression supplies the result. Earlier assignments
    // can supply its value, but their bindings stay within this block.
    if let Some((op, _, args)) = triple(term)
        && atom(op) == Some("__block__")
        && let Some((result, preceding)) = list(args).and_then(|items| items.split_last())
    {
        let mut scoped = locals.clone();
        for expr in preceding {
            if let Some((head, _, args)) = triple(expr)
                && atom(head) == Some("=")
                && let Some([pattern, value]) = list(args)
            {
                assign(&mut scoped, pattern, value);
            } else {
                invalidate(&mut scoped, expr);
            }
        }
        invalidate(&mut scoped, result);
        record(&scoped, out, path, result);
        return;
    }
    if let Some((op, _, args)) = triple(term)
        && atom(op) == Some("=")
        && let Some([_, value]) = list(args)
    {
        record(locals, out, path, value);
        return;
    }
    if let Some((op, _, args)) = triple(term)
        && let Some(name @ ("case" | "cond")) = atom(op)
        && let Some(args) = list(args)
        && let Some(options) = args.last()
        && let Some(arms) = super::branches::clauses(options)
    {
        let results = arms.iter().map(|arm| {
            let scoped = arm.scope(locals, (name == "case").then(|| &args[0]));
            let mut writes = Vec::new();
            record(&scoped, &mut writes, path.clone(), arm.body);
            writes
        });
        if let Some(writes) = results.reduce(join) {
            out.extend(writes);
            return;
        }
    }
    if let Some(name) = variable(term)
        && let Some(writes) = locals.bindings.get(name)
    {
        append(out, &path, writes);
        return;
    }
    if let Some((op, _, args)) = triple(term)
        && matches!(atom(op), Some("if" | "unless"))
        && let Some([_, branches]) = list(args)
        && let Some(yes) = get(branches, "do")
    {
        let mut left = Vec::new();
        let mut right = Vec::new();
        record(locals, &mut left, path.clone(), yes);
        if let Some(no) = get(branches, "else") {
            record(locals, &mut right, path, no);
        }
        out.extend(join(left, right));
        return;
    }
    // Each possible key replaces its entire subtree. Keep the original
    // sites for all siblings, and join alternatives for the proof only.
    if let Some((target, _, args)) = triple(term)
        && let Some((dot, _, receiver)) = triple(target)
        && atom(dot) == Some(".")
        && let Some([module, function]) = list(receiver)
        && atom(function) == Some("put")
        && locals.literal(module).as_deref() == Some("Elixir.Keyword")
        && let Some([options, key, value]) = list(args)
        && let Some(keys) = keys(locals, key)
    {
        let mut prior = Vec::new();
        record(locals, &mut prior, path.clone(), options);
        let mut replacement = Vec::new();
        record(locals, &mut replacement, Vec::new(), value);
        let writes = keys.into_iter().map(|key| {
            let mut field = path.clone();
            field.push(key);
            let mut result: Vec<_> = prior
                .iter()
                .filter(|w| !w.path.starts_with(&field))
                .cloned()
                .collect();
            append(&mut result, &field, &replacement);
            result
        });
        out.extend(writes.reduce(join).expect("at least one key"));
        return;
    }
    // A computed key may overwrite any earlier field. A literal
    // appearing after the last computed key still wins unconditionally.
    if let Some((op, _, args)) = triple(term)
        && atom(op) == Some("%{}")
        && let Some(fields) = list(args)
        && (locals.build_settings || fields.iter().all(|pair| tuple(pair).len() == 2))
    {
        let start = if locals.build_settings {
            0
        } else {
            fields
                .iter()
                .rposition(|pair| !matches!(tuple(pair), [Term::Atom(_), _]))
                .map_or(0, |i| i + 1)
        };
        out.push(BootWrite {
            path: path.clone(),
            value: if locals.build_settings {
                BootValue::Dynamic
            } else if start > 0 {
                BootValue::OpenMap
            } else {
                BootValue::Map
            },
            element_sites: BTreeMap::new(),
            optional: false,
        });
        for pair in &fields[start..] {
            if let [Term::Atom(key), value] = tuple(pair) {
                let mut child = path.clone();
                child.push(key.clone());
                if !locals.build_settings && literal_non_atom(value) {
                    out.push(BootWrite {
                        path: child,
                        value: BootValue::NonAtom,
                        element_sites: BTreeMap::new(),
                        optional: false,
                    });
                } else {
                    record(locals, out, child, value);
                }
            }
        }
        return;
    }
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
            element_sites: element_sites(locals, term),
            optional: false,
        });
        for (key, value) in fields {
            let mut child = path.clone();
            child.push(key.clone());
            record(locals, out, child, value);
        }
        return;
    }
    let value = if let Some(name) = locals.literal(term) {
        let site = triple(term).and_then(|(_, meta, _)| crate::direct::receivers::position(meta));
        BootValue::Choices(vec![(name, site)])
    } else {
        BootValue::Dynamic
    };
    out.push(BootWrite {
        path,
        value,
        optional: false,
        element_sites: element_sites(locals, term),
    });
}

/// A field omitted on one side of a keyword merge inherits its old
/// value. Only infer this below a proven keyword container. An opaque
/// replacement may change any field.
pub(super) fn join(left: Vec<BootWrite>, right: Vec<BootWrite>) -> Vec<BootWrite> {
    use BootValue::{Choices, Dynamic, Keyword};
    let mut paths = BTreeMap::<_, [Option<(BootValue, bool)>; 2]>::new();
    for (index, writes) in [left, right].into_iter().enumerate() {
        for BootWrite {
            path,
            value,
            optional,
            ..
        } in writes
        {
            let entry = &mut paths.entry(path).or_default()[index];
            *entry = Some(if entry.is_none() {
                (value, optional)
            } else {
                (Dynamic, optional)
            });
        }
    }
    // The ordered traversal visits each parent before its children.
    let mut containers = BTreeSet::<Vec<String>>::new();
    let mut maps = BTreeSet::<Vec<String>>::new();
    paths
        .into_iter()
        .map(|(path, pair)| {
            let mut optional = pair.iter().flatten().any(|(_, optional)| *optional);
            let value = match pair.map(|v| v.map(|(value, _)| value)) {
                [Some(Choices(mut a)), Some(Choices(b))] => {
                    a.extend(b);
                    Choices(a)
                }
                [Some(Keyword), Some(Keyword)] => Keyword,
                [Some(BootValue::Map), Some(BootValue::Map)] => {
                    maps.insert(path.clone());
                    BootValue::Map
                }
                [Some(BootValue::NonAtom), Some(BootValue::NonAtom)] => BootValue::NonAtom,
                alternatives
                    if path
                        .split_last()
                        .is_some_and(|(_, parent)| maps.contains(parent)) =>
                {
                    map::join_field(alternatives)
                }
                [Some(value), None] | [None, Some(value)]
                    if path
                        .split_last()
                        .is_some_and(|(_, parent)| containers.contains(parent)) =>
                {
                    optional = true;
                    value
                }
                _ => Dynamic,
            };
            if matches!(value, Keyword) {
                containers.insert(path.clone());
            }
            BootWrite {
                path,
                value,
                optional,
                element_sites: BTreeMap::new(),
            }
        })
        .collect()
}

// Keep duplicates inside each config call. A later unconditional
// keyword merge in this same branch replaces just the named fields
// before the enclosing condition makes its writes optional.
fn live_keyword_calls(mut writes: Vec<BootWrite>) -> Vec<BootWrite> {
    let mut replaced = BTreeSet::new();
    let mut keep = vec![true; writes.len()];
    let mut end = writes.len();
    for call in writes.chunk_by(|_, next| next.path.len() != 2).rev() {
        let start = end - call.len();
        let [parent, fields @ ..] = call else {
            unreachable!()
        };
        if parent.path.len() != 2
            || !matches!(parent.value, BootValue::Keyword)
            || fields.is_empty()
            || !fields
                .iter()
                .all(|field| field.path.len() == 3 && matches!(field.value, BootValue::Choices(_)))
        {
            return writes;
        }
        // Compare the whole call before recording its assignments so
        // equal keys within one call do not hide each other.
        for (slot, field) in keep[start + 1..end].iter_mut().zip(fields) {
            *slot = !replaced.contains(&field.path[2]);
        }
        keep[start] = keep[start + 1..end].iter().any(|&live| live);
        if !parent.optional {
            replaced.extend(
                fields
                    .iter()
                    .filter(|w| !w.optional)
                    .map(|w| w.path[2].clone()),
            );
        }
        end = start;
    }
    let mut keep = keep.into_iter();
    writes.retain(|_| keep.next().expect("one flag per write"));
    writes
}

// When a whole setting is absent in one branch the other branch's
// writes may run or be skipped. Do not invent a write of nil, or
// discard the prior module if skipping the write leaves it active.
pub(super) fn statements(left: Vec<BootWrite>, right: Vec<BootWrite>) -> Vec<BootWrite> {
    let mut groups = BTreeMap::<_, [Vec<BootWrite>; 2]>::new();
    for (index, writes) in [left, right].into_iter().enumerate() {
        for write in writes {
            groups.entry(write.path[..2].to_vec()).or_default()[index].push(write);
        }
    }
    groups
        .into_values()
        .flat_map(|[left, right]| {
            if left.is_empty() || right.is_empty() {
                let mut writes = live_keyword_calls(if left.is_empty() { right } else { left });
                for write in &mut writes {
                    write.optional = true;
                }
                writes
            } else {
                join(left, right)
            }
        })
        .collect()
}

/// Build-time settings have concrete destinations. Follow only executed
/// statements, keeping the current bindings suspended across each import.
#[derive(Default)]
pub(in crate::direct::project) struct SettingSites {
    locals: Locals,
    parents: Vec<Locals>,
}

impl SettingSites {
    pub(in crate::direct::project) fn new(table: &Table) -> Self {
        let mut locals = Locals::from_source(table);
        locals.build_settings = true;
        Self {
            locals,
            parents: Vec::new(),
        }
    }

    pub(in crate::direct::project) fn observe(
        &mut self,
        step: exnative_expander::settings::ConfigStep<'_>,
        writes: &mut Vec<BootWrite>,
    ) {
        use exnative_expander::settings::ConfigStep;
        match step {
            ConfigStep::Bind(pattern, value) => assign(&mut self.locals, pattern, value),
            ConfigStep::Pattern(head, source) => bind(&mut self.locals, head, source),
            ConfigStep::Expression(value) => invalidate(&mut self.locals, value),
            ConfigStep::Enter => self.parents.push(self.locals.clone()),
            ConfigStep::Leave => {
                self.locals = self.parents.pop().expect("balanced configuration scopes")
            }
            ConfigStep::Write { app, key, value } => {
                let mut path = vec![app.to_owned()];
                if let Some(key) = key {
                    path.push(key.to_owned());
                }
                invalidate(&mut self.locals, value);
                record(&self.locals, writes, path, value);
            }
        }
    }
}

// A row may be an alias itself or a pair containing one. The
// evaluated atoms alone cannot distinguish two occurrences of one name.
fn element_sites(
    locals: &Locals,
    value: &Term,
) -> BTreeMap<(usize, usize), (usize, Option<usize>)> {
    let mut sites = BTreeMap::new();
    if locals.build_settings
        && let Some(items) = list(value)
    {
        for (row, pair) in items.iter().enumerate() {
            if let Some((op, meta, _)) = triple(pair)
                && atom(op) == Some("__aliases__")
                && let Some(site) = crate::direct::receivers::position(meta)
            {
                sites.insert(site, (row, None));
                continue;
            }
            let [left, right] = tuple(pair) else { continue };
            for (column, term) in [left, right].into_iter().enumerate() {
                if let Some((op, meta, _)) = triple(term)
                    && atom(op) == Some("__aliases__")
                    && let Some(site) = crate::direct::receivers::position(meta)
                {
                    sites.insert(site, (row, Some(column)));
                }
            }
        }
    }
    sites
}
