//! A runtime map literal replaces the entire build-time map. A
//! conditional or opaque replacement cannot prove field presence.
use crate::analysis::{Analyzer, EnvKey};
use crate::direct::{BootValue, BootWrite};
use crate::wire::Project;

pub(in super::super) struct RuntimeMap<'a>(&'a [BootWrite], bool);

impl RuntimeMap<'_> {
    pub(in super::super) fn get(&self, key: &str) -> Option<&BootValue> {
        self.0
            .iter()
            .rev()
            .find_map(|w| {
                matches!(w.path.as_slice(), [_, _, field] if field == key).then_some(&w.value)
            })
            .or_else(|| self.1.then_some(&BootValue::Dynamic))
    }
}

impl Project {
    pub(in super::super) fn startup_map(&self, name: &EnvKey) -> Option<RuntimeMap<'_>> {
        let EnvKey::Application(app, setting) = name else {
            return None;
        };
        let i = self
            .runtime_writes
            .iter()
            .rposition(|w| matches!(w.path.as_slice(), [a,k] if a == app && k == setting))?;
        let (root, rest) = self.runtime_writes[i..].split_first()?;
        if root.optional || !matches!(root.value, BootValue::Map | BootValue::OpenMap) {
            return None;
        }
        let fields = rest
            .iter()
            .take_while(|w| w.path.starts_with(&root.path))
            .count();
        Some(RuntimeMap(
            &rest[..fields],
            matches!(root.value, BootValue::OpenMap),
        ))
    }
}

impl Analyzer<'_> {
    pub(in super::super) fn runtime_map(&self, cell: usize) -> Option<RuntimeMap<'_>> {
        let name = &self.env.cells[cell].name;
        let EnvKey::Application(app, _) = name else {
            return None;
        };
        if self.in_loader() || self.env_lifecycle.contains(app) || self.env.lifecycle.contains(app)
        {
            return None;
        }
        self.project.startup_map(name)
    }

    pub(in super::super) fn callback_has_field(&self, cell: usize, key: &str) -> Option<bool> {
        if let Some(map) = self.runtime_map(cell) {
            return Some(map.get(key).is_some());
        }
        Some(self.initial_map(cell)?.contains_key(key))
    }
}

impl Analyzer<'_> {
    // Map.put retains the other keys of the map read by the caller.
    // Start with the same map as the corresponding callback lookup.
    pub(in super::super) fn startup_names(
        &self,
        cell: usize,
    ) -> Option<std::collections::BTreeMap<String, crate::wire::KeywordNames>> {
        use crate::wire::KeywordNames;
        if let Some(map) = self.runtime_map(cell) {
            let mut fields = std::collections::BTreeMap::new();
            for w in map.0 {
                let [_, _, key] = w.path.as_slice() else {
                    continue;
                };
                let names = match &w.value {
                    BootValue::Choices(items) => KeywordNames {
                        atoms: items.iter().map(|(name, _)| name.clone()).collect(),
                        unknown: false,
                    },
                    BootValue::Dynamic => KeywordNames {
                        unknown: true,
                        atoms: Default::default(),
                    },
                    BootValue::Partial { .. }
                    | BootValue::NonAtom
                    | BootValue::Map
                    | BootValue::OpenMap
                    | BootValue::Keyword => {
                        fields.remove(key);
                        continue;
                    }
                };
                fields.insert(key.clone(), names);
            }
            return Some(fields);
        }
        Some(
            self.initial_map(cell)?
                .iter()
                .filter_map(|(key, ty)| {
                    let atoms = self.shapes.exact_atoms(*ty)?.clone();
                    Some((
                        key.clone(),
                        KeywordNames {
                            unknown: false,
                            atoms,
                        },
                    ))
                })
                .collect(),
        )
    }
}
