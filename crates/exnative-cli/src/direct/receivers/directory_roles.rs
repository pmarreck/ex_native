//! Resolve the provider from the result of a branch, never from the
//! condition, a pattern, or a key carrying the same module atom.
use super::{
    BTreeMap, BTreeSet, Parameter, Position, References, Term, atom, get, list, position, triple,
    tuple, variable,
};

struct DirectoryUse {
    file: usize,
    callee: Option<Parameter>,
    sites: Vec<Position>,
    values: BTreeSet<String>,
}

#[derive(Default)]
pub(super) struct Roles {
    results: BTreeMap<Position, Vec<Position>>,
    uses: Vec<DirectoryUse>,
}

pub(super) fn result_aliases(result: &Term) -> Vec<Position> {
    let mut aliases = Vec::new();
    return_values(result, &mut |value| {
        if let Some((op, meta, _)) = triple(value)
            && atom(op) == Some("__aliases__")
            && let Some(alias) = position(meta)
        {
            aliases.push(alias);
        }
    });
    aliases
}

pub(super) fn record(report: &mut References, sites: &[Position], name: &str) {
    if sites.is_empty() {
        return;
    }
    let Some(facts) = report.source.modules.get(name) else {
        return;
    };
    for fact in facts {
        if !fact.assumed
            && !fact.typespec
            && fact.role == exnative_syntax::aliases::Role::Value
            && sites.contains(&(fact.line, fact.column))
        {
            report
                .receivers
                .insert((fact.line, fact.column, name.to_owned()));
        }
    }
}

impl Roles {
    pub(super) fn reset(&mut self) {
        self.results.clear();
    }

    pub(super) fn index(&mut self, site: Position, name: &str, args: &[Term]) {
        if let ("=" | "<-", [pattern, right]) = (name, args) {
            bindings(pattern, right, &mut |_, meta, value| {
                if let Some(at) = position(meta)
                    && !super::is_true(meta, "generated")
                {
                    let sites = result_aliases(value);
                    if !sites.is_empty() {
                        self.results.insert(at, sites);
                    }
                }
            });
        }
        let result = match (name, args) {
            ("=", [_, result]) => result,
            ("{}", [tag, result, _]) if atom(tag) == Some("via") => result,
            _ => return,
        };
        let aliases = result_aliases(result);
        if !aliases.is_empty() {
            self.results.insert(site, aliases);
        }
    }

    pub(super) fn sites(&self, meta: &Term) -> &[Position] {
        if super::is_true(meta, "generated") {
            return &[];
        }
        position(meta)
            .and_then(|p| self.results.get(&p))
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    pub(super) fn observe(
        &mut self,
        file: usize,
        callee: Option<&Parameter>,
        meta: &Term,
        field: &Term,
        specs: &BTreeMap<u32, (&Term, &Term)>,
    ) {
        let (site, expression) = variable(field)
            .and_then(|v| specs.get(&v))
            .copied()
            .unwrap_or((meta, field));
        let aliases = self.sites(site);
        if aliases.is_empty() {
            return;
        }
        let mut values = BTreeSet::new();
        return_values(expression, &mut |term| {
            if let Some(value) = atom(term) {
                values.insert(value.to_owned());
            }
        });
        if !values.is_empty() {
            self.uses.push(DirectoryUse {
                file,
                callee: callee.cloned(),
                sites: aliases.to_vec(),
                values,
            });
        }
    }

    pub(super) fn apply(self, registrations: &BTreeSet<Parameter>, refs: &mut [References]) {
        for DirectoryUse {
            file,
            callee,
            sites,
            values,
        } in self.uses
        {
            if callee.is_some_and(|p| !registrations.contains(&p)) {
                continue;
            }
            let report = &mut refs[file];
            for name in values {
                record(report, &sites, &name);
            }
        }
    }
}

// Project only literal containers with the same structure. In quoted
// Elixir, pairs are direct tuples but other tuples use a {} node.
fn fields(term: &Term) -> Option<&[Term]> {
    match tuple(term) {
        pair @ [_, _] => Some(pair),
        [op, _, args] if atom(op) == Some("{}") => list(args),
        _ => None,
    }
}

fn map_entries(term: &Term) -> Option<&[Term]> {
    let (op, _, entries) = triple(term)?;
    if atom(op) != Some("%{}") {
        return None;
    }
    list(entries)
}

// Use the same variable position before and after expansion. A key or
// sibling with an identical atom must not inherit the receiver role.
fn bindings<'a>(
    pattern: &'a Term,
    right: &'a Term,
    visit: &mut impl FnMut(&'a Term, &'a Term, &'a Term),
) {
    if let Some((op, meta, context)) = triple(pattern) {
        if atom(op) == Some("when")
            && let Some([left, _]) = list(context)
        {
            return bindings(left, right, visit);
        }
        if atom(context).is_some() && atom(op).is_some_and(|s| s != "_") {
            return visit(pattern, meta, right);
        }
    }
    if let Some(patterns) = map_entries(pattern) {
        let Some(entries) = map_entries(right) else {
            return;
        };
        // Select the last value of each literal key. An unknown key might
        // overwrite it, so don't infer an origin from such a map.
        let mut values = BTreeMap::new();
        for entry in entries {
            let [Term::Atom(key), value] = tuple(entry) else {
                return;
            };
            values.insert(key, value);
        }
        for pattern in patterns {
            if let [Term::Atom(key), part] = tuple(pattern)
                && let Some(value) = values.get(key)
            {
                bindings(part, value, visit);
            }
        }
        return;
    }
    let parts = fields(pattern)
        .zip(fields(right))
        .or_else(|| list(pattern).zip(list(right)));
    if let Some((lhs, rhs)) = parts
        && lhs.len() == rhs.len()
    {
        for (part, value) in lhs.iter().zip(rhs) {
            bindings(part, value, visit);
        }
    }
}

pub(super) fn record_bindings<'a>(
    name: &str,
    args: &'a [Term],
    specs: &mut BTreeMap<u32, (&'a Term, &'a Term)>,
) {
    let mut bind = |left, meta, value| {
        if let Some(version) = variable(left) {
            specs.insert(version, (meta, value));
        }
    };
    match (name, args) {
        ("=", [left, right]) if variable(left).is_none() => bindings(left, right, &mut bind),
        // Comprehensions also use <- but bind individual elements.
        ("with", [steps @ .., _]) => {
            for step in steps {
                if let Some((op, _, args)) = triple(step)
                    && atom(op) == Some("<-")
                    && let Some([left, right]) = list(args)
                {
                    bindings(left, right, &mut bind);
                }
            }
        }
        _ => (),
    }
}

fn clause_results<'a>(clauses: &'a Term, visit: &mut impl FnMut(&'a Term)) {
    for clause in list(clauses).unwrap_or_default() {
        if let Some((op, _, args)) = triple(clause)
            && atom(op) == Some("->")
            && let Some([_, body]) = list(args)
        {
            return_values(body, visit);
        }
    }
}

pub(super) fn return_values<'a>(term: &'a Term, visit: &mut impl FnMut(&'a Term)) {
    if let Some((op, _, args)) = triple(term)
        && let Some(args) = list(args)
    {
        match (atom(op), args) {
            (Some("if" | "unless"), [_, options]) => {
                for key in ["do", "else"] {
                    if let Some(value) = get(options, key) {
                        return_values(value, visit);
                    }
                }
                return;
            }
            (Some("case"), [_, options]) | (Some("cond"), [options]) => {
                if let Some(clauses) = get(options, "do") {
                    clause_results(clauses, visit);
                }
                return;
            }
            (Some("with"), [.., options]) => {
                // A failed generator reaches an else pattern as data. Only
                // the result of that clause can supply the directory.
                if let Some(body) = get(options, "do") {
                    return_values(body, visit);
                }
                if let Some(clauses) = get(options, "else") {
                    clause_results(clauses, visit);
                }
                return;
            }
            (Some("__block__"), [.., last]) => return return_values(last, visit),
            _ => (),
        }
    }
    visit(term);
}
