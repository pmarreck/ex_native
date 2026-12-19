use super::{Flow, Parameter, Term, atom, is_true, list, position, triple, tuple};
// The two-element tuple in a child list carries no source metadata of
// its own. Join it to the original alias by call site and list position.
// In maps only start selects a module. The ID and arguments are data.
pub(super) fn child_modules(
    children: &Term,
) -> impl Iterator<Item = (usize, &Term, Option<&Term>)> {
    let children = list(children).unwrap_or_default();
    children.iter().enumerate().map(|(index, child)| {
        if let Some((op, _, entries)) = triple(child)
            && atom(op) == Some("%{}")
            && let Some((module, function)) =
                list(entries).and_then(|entries| entries.iter().find_map(start_target))
        {
            return (index, module, Some(function));
        }
        let module = match tuple(child) {
            [module, _] => module,
            _ => child,
        };
        (index, module, None)
    })
}

fn start_target(entry: &Term) -> Option<(&Term, &Term)> {
    let [key, start] = tuple(entry) else {
        return None;
    };
    if atom(key) != Some("start") {
        return None;
    }
    let (op, _, args) = triple(start)?;
    let [module, fun, _] = list(args)? else {
        return None;
    };
    (atom(op) == Some("{}")).then_some((module, fun))
}

fn child_target(child: &Term) -> &Term {
    match tuple(child) {
        [module, _] => module,
        _ => child,
    }
}

impl Flow {
    pub(super) fn child_alias(&mut self, meta: &Term, value: &Term) {
        if let Some((op, at, _)) = triple(child_target(value))
            && atom(op) == Some("__aliases__")
            && let (Some(site), Some(alias)) = (position(meta), position(at))
        {
            self.spec_aliases.insert(site, alias);
        }
    }

    pub(super) fn child_receiver(
        &mut self,
        meta: &Term,
        value: &Term,
        param: &impl Fn(&Term) -> Option<Parameter>,
    ) {
        let module = child_target(value);
        if let Some(receiver) = param(module) {
            self.receivers.insert(receiver);
        } else if let Some(value) = atom(module)
            && !is_true(meta, "generated")
            && let Some(site) = position(meta)
            && let Some(&alias) = self.spec_aliases.get(&site)
        {
            self.dispatch_sites.push((self.file, alias, value.into()));
        }
    }
}
