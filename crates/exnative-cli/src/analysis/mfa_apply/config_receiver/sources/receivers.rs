//! Convert the projections reaching a dispatch into concrete configuration paths.
use super::{BTreeSet, Key, Path, Paths, Position, Selection, Source};
impl Source {
    pub(super) fn direct_receivers(&self, paths: &Paths) -> BTreeSet<(usize, Path)> {
        let (index, keys) = match self {
            Self::Via(directory) => return directory.direct_receivers(paths),
            Self::Cell(index, _, keys, _) => (index, keys.as_slice()),
            Self::Entry(index, name, keys, _) => match keys.split_first() {
                Some((
                    Selection {
                        key: Key::Literal(key),
                        ..
                    },
                    rest,
                )) if key == name => (index, rest),
                Some((
                    Selection {
                        key: Key::Any,
                        removed,
                    },
                    rest,
                )) if !removed.contains(&Key::Literal(name.clone())) => (index, rest),
                _ => return BTreeSet::new(),
            },
            _ => return BTreeSet::new(),
        };
        let mut start = Path::default();
        if let Self::Cell(_, position, _, _) = self {
            match position {
                Some(Position::Row(i)) => start.position = Some(*i),
                Some(Position::Collected) => start.collected = true,
                #[cfg(feature = "independent")]
                Some(Position::Every) => (),
                None => (),
            }
        }
        let mut current = BTreeSet::from([start]);
        for key in keys {
            let mut next = BTreeSet::new();
            for prefix in current {
                match &key.key {
                    Key::Literal(name) => {
                        next.extend(paths.append(prefix, std::slice::from_ref(name)))
                    }
                    Key::Any => paths.children(*index, prefix, &mut next),
                    // The callee has no concrete receiver until the
                    // caller resolves this parameter.
                    Key::Parameter(_) => return BTreeSet::new(),
                }
            }
            if !key.removed.is_empty() {
                next.retain(|path| {
                    paths
                        .keys(*path)
                        .last()
                        .is_none_or(|name| !key.removed.contains(&Key::Literal(name.clone())))
                });
            }
            current = next;
        }
        current
            .into_iter()
            .map(|path| {
                #[cfg(feature = "independent")]
                if let Self::Cell(_, None | Some(Position::Collected), _, Some(site)) = self
                    && let Some(row) = paths.saved_pair(*index, site.addr(), path)
                {
                    let mut selected = path;
                    selected.position = Some(row);
                    return (*index, selected);
                }
                (*index, path)
            })
            .collect()
    }
}
