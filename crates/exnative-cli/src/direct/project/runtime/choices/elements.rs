//! Locate aliases within a build-time list before its item layouts join.
use super::{BTreeMap, Locals, Term, atom, list, triple, tuple};

type Sites = BTreeMap<(usize, usize), (usize, Option<usize>)>;

fn record(sites: &mut Sites, row: usize, column: Option<usize>, term: &Term) {
    let Some((op, meta, args)) = triple(term) else {
        return;
    };
    match atom(op) {
        Some("__aliases__") => {
            if let Some(site) = crate::direct::receivers::position(meta) {
                sites.insert(site, (row, column));
            }
        }
        Some("%{}") if column.is_none() => {
            for field in list(args).into_iter().flatten() {
                if let [Term::Atom(_), value] = tuple(field) {
                    record(sites, row, column, value);
                }
            }
        }
        _ => (),
    }
}

pub(super) fn element_sites(locals: &Locals, value: &Term) -> Sites {
    let mut sites = Sites::new();
    if locals.build_settings
        && let Some(items) = list(value)
    {
        for (row, item) in items.iter().enumerate() {
            if let [left, right] = tuple(item) {
                record(&mut sites, row, Some(0), left);
                record(&mut sites, row, Some(1), right);
            } else {
                record(&mut sites, row, None, item);
            }
        }
    }
    sites
}
