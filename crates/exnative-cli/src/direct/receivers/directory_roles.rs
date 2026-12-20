//! Resolve the provider from the result of a branch, never from the
//! condition, a pattern, or a key carrying the same module atom.
use super::{
    BTreeMap, BTreeSet, Parameter, Position, References, Term, atom, get, list, position, triple,
    variable,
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
                for clause in get(options, "do").and_then(list).unwrap_or_default() {
                    if let Some((op, _, args)) = triple(clause)
                        && atom(op) == Some("->")
                        && let Some([_, body]) = list(args)
                    {
                        return_values(body, visit);
                    }
                }
                return;
            }
            (Some("__block__"), [.., last]) => return return_values(last, visit),
            _ => (),
        }
    }
    visit(term);
}
