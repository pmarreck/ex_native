//! Sets of possible runtime values. Membership never proves that the
//! source used a module reference. That requires separate source evidence.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub(super) const LIMIT: usize = 64;

/// Zero is the top element. The next slot describes the closed set of
/// compiled module names. Remaining slots name nonempty exact sets.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct AtomSet(u32);

impl AtomSet {
    pub const ANY: Self = Self(0);
    const MODULES: Self = Self(1);
    const FIRST: u32 = 2;
}

type Names = BTreeSet<String>;

#[derive(Default)]
pub(super) struct AtomSets {
    modules: Names,
    ids: BTreeMap<Arc<Names>, AtomSet>,
    names: Vec<Arc<Names>>,
}

impl AtomSets {
    pub(super) fn has_facts(&self) -> bool {
        !self.names.is_empty()
    }

    pub(super) fn compiled<'a>(modules: impl Iterator<Item = &'a str>) -> Self {
        let mut names = Names::new();
        for module in modules {
            if !names.contains(module) {
                names.insert(module.to_owned());
            }
        }
        Self {
            modules: names,
            ..Self::default()
        }
    }

    pub(super) fn intersects(&self, a: AtomSet, b: AtomSet) -> bool {
        a == b
            || a == AtomSet::ANY
            || b == AtomSet::ANY
            || !self.names(a).is_disjoint(self.names(b))
    }

    fn names(&self, set: AtomSet) -> &Names {
        match set {
            AtomSet::ANY => unreachable!("any atom has no finite enumeration"),
            AtomSet::MODULES => &self.modules,
            AtomSet(id) => &self.names[(id - AtomSet::FIRST) as usize],
        }
    }

    fn intern(&mut self, names: Names) -> AtomSet {
        assert!(!names.is_empty());
        if names.len() > LIMIT {
            return if names.is_subset(&self.modules) {
                AtomSet::MODULES
            } else {
                AtomSet::ANY
            };
        }
        if let Some(id) = self.ids.get(&names) {
            return *id;
        }
        let index = self.names.len() + AtomSet::FIRST as usize;
        let id = AtomSet(u32::try_from(index).expect("atom set index overflow"));
        let names = Arc::new(names);
        self.ids.insert(names.clone(), id);
        self.names.push(names);
        id
    }

    pub(super) fn join(&mut self, a: AtomSet, b: AtomSet) -> AtomSet {
        if a == b {
            return a;
        }
        match (a, b) {
            (AtomSet::ANY, _) | (_, AtomSet::ANY) => AtomSet::ANY,
            (AtomSet::MODULES, other) | (other, AtomSet::MODULES) => {
                if self.names(other).is_subset(&self.modules) {
                    AtomSet::MODULES
                } else {
                    AtomSet::ANY
                }
            }
            _ => self.intern(self.names(a).union(self.names(b)).cloned().collect()),
        }
    }
}

impl super::Shapes {
    // Only exact sets can drive exhaustive runtime dispatch. The compiled
    // module inventory also contains unreachable modules after widening.
    pub(crate) fn exact_atoms(&self, ty: super::Type) -> Option<&BTreeSet<String>> {
        match ty {
            super::Type::Atom(set) if set.0 >= AtomSet::FIRST => Some(self.atoms.names(set)),
            _ => None,
        }
    }

    pub(crate) fn singleton_atom(&self, ty: super::Type) -> Option<&str> {
        if let super::Type::Atom(set) = ty
            && set != AtomSet::ANY
        {
            let names = self.atoms.names(set);
            if names.len() == 1 {
                return names.first().map(String::as_str);
            }
        }
        None
    }
    pub(crate) fn can_be_atom(&self, ty: super::Type, name: &str) -> bool {
        match ty {
            super::Type::Atom(set) if set != AtomSet::ANY => self.atoms.names(set).contains(name),
            _ => true,
        }
    }

    pub(crate) fn atom(&mut self, name: &str) -> super::Type {
        super::Type::Atom(self.atoms.intern(Names::from([name.to_owned()])))
    }
}

#[cfg(test)]
mod tests;
