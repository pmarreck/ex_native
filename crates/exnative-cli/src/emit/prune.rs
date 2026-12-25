//! Leaves out the functions, types and constants that a generated program
//! never refers to. Runtime files come as a whole, and most programs need
//! only a part of them.
//!
//! Names decide, without scopes: an item stays if a kept item mentions its
//! name in a way that can refer to it. `Type::name` and `value.name` never
//! mean a free function, and a plain `name` never a type's own function.
//! So the pass can keep too much, but what it leaves out has no mention,
//! and rustc rejects the program if that was wrong.

use super::Mapping;
use items::{Item, Items, Role, Way};
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};
use std::ops::Range;

mod items;
mod tokens;

/// Removes the unused items, and moves the lines of the source map.
pub(super) fn apply(rust: &mut String, mappings: &mut Vec<Mapping<'_>>) {
    let removed = unused(rust);
    let lines = new_lines(rust, &removed);
    mappings.retain_mut(|mapping| match lines[mapping.generated_line] {
        Some(line) => {
            mapping.generated_line = line;
            true
        }
        None => false,
    });
    let mut kept = String::with_capacity(rust.len());
    let mut at = 0;
    for range in removed {
        kept.push_str(&rust[at..range.start]);
        at = range.end;
    }
    kept.push_str(&rust[at..]);
    *rust = kept;
}

/// A hash for names of the program itself. The default one resists chosen
/// keys, which costs more here than all of the reading.
#[derive(Default)]
struct NameHasher(u64);

impl Hasher for NameHasher {
    fn write(&mut self, bytes: &[u8]) {
        for part in bytes.chunks(8) {
            let mut word = [0; 8];
            word[..part.len()].copy_from_slice(part);
            self.0 = (self.0.rotate_left(5) ^ u64::from_le_bytes(word))
                .wrapping_mul(0x517c_c1b7_2722_0a95);
        }
    }

    fn finish(&self) -> u64 {
        // The table takes its position from the low bits.
        self.0 ^ (self.0 >> 32)
    }
}

type Names<'a, T> = HashMap<&'a str, T, BuildHasherDefault<NameHasher>>;

/// The items that a mention can refer to. Each list is taken by the first
/// mention that reaches it, so all lookups together are O(mentions + items).
#[derive(Default)]
struct Definitions<'a> {
    /// Everything outside of an impl.
    free: Names<'a, Vec<usize>>,
    /// Traits by the names of their members.
    traits: Names<'a, Vec<usize>>,
    /// The functions and constants of all types.
    own: Names<'a, Vec<usize>>,
    /// The same by type. A taken list stays, empty, to tell that the type
    /// has such a function.
    of_type: HashMap<(&'a str, &'a str), Vec<usize>, BuildHasherDefault<NameHasher>>,
}

impl<'a> Definitions<'a> {
    fn read(items: &[Item<'a>], layouts: &HashSet<&'a str>) -> Self {
        let mut found = Self::default();
        for (index, item) in items.iter().enumerate() {
            let Role::Definition { names, .. } = &item.role else {
                continue;
            };
            let name = names[0];
            let Some(parent) = item.parent else {
                found.free.entry(name).or_default().push(index);
                for member in &names[1..] {
                    found.traits.entry(member).or_default().push(index);
                }
                continue;
            };
            found.own.entry(name).or_default().push(index);
            if let Role::Impl { header } = &items[parent].role {
                for (_, layout) in header.iter().filter(|(_, name)| layouts.contains(name)) {
                    let functions = found.of_type.entry((layout, name)).or_default();
                    functions.push(index);
                }
            }
        }
        found
    }

    /// Takes the items that the mention can refer to. `is_type` tells
    /// whether a path begins with a type or trait of the program. An alias,
    /// a module, `Self` or a type parameter can lead anywhere.
    fn take(&mut self, way: Way<'a>, name: &'a str, is_type: impl Fn(&str) -> bool) -> Vec<usize> {
        let (free, root) = match way {
            Way::Plain => return self.free.remove(name).unwrap_or_default(),
            Way::Member => (false, None),
            Way::Path(root) if is_type(root) => (false, Some(root)),
            Way::Path(_) => (true, None),
        };
        let mut taken = self.traits.remove(name).unwrap_or_default();
        if free {
            taken.extend(self.free.remove(name).unwrap_or_default());
        }
        match root.and_then(|root| self.of_type.get_mut(&(root, name))) {
            Some(functions) => taken.append(functions),
            None => taken.extend(self.own.remove(name).unwrap_or_default()),
        }
        taken
    }
}

/// The parts of the source to leave out, in order. Every item is visited
/// once and every mention looked up once: O(source) with hashing.
fn unused(source: &str) -> Vec<Range<usize>> {
    let read = tokens::read(source);
    let Items { items, modules } = items::split(source, &read);
    let modules: HashSet<_> = modules.into_iter().collect();
    let layouts: HashSet<_> = items
        .iter()
        .filter_map(|item| match &item.role {
            Role::Definition {
                names,
                layout: true,
            } => Some(names[0]),
            _ => None,
        })
        .collect();
    let mut definitions = Definitions::read(&items, &layouts);
    let is_type = |root: &str| layouts.contains(root) && !modules.contains(root);

    // An impl waits for each type and trait of the program in its header.
    let mut waiting = HashMap::<&str, Vec<usize>>::new();
    let mut missing = vec![0_usize; items.len()];
    let mut kept = vec![false; items.len()];
    let mut mentioned = vec![false; items.len()];
    let mut pending = Vec::new();
    for (index, item) in items.iter().enumerate() {
        match &item.role {
            Role::Root if item.parent.is_none() => pending.push(index),
            Role::Impl { header } => {
                let own = |root: &str, name: &str| {
                    root == name
                        || matches!(root, "crate" | "self" | "super")
                        || modules.contains(root)
                };
                let needs: HashSet<_> = header
                    .iter()
                    .filter(|(root, name)| own(root, name) && layouts.contains(name))
                    .map(|(_, name)| *name)
                    .collect();
                missing[index] = needs.len();
                if needs.is_empty() {
                    pending.push(index);
                }
                for name in needs {
                    waiting.entry(name).or_default().push(index);
                }
            }
            Role::Root | Role::Definition { .. } | Role::Test => {}
        }
    }
    while let Some(index) = pending.pop() {
        if std::mem::replace(&mut kept[index], true) {
            continue;
        }
        if let Role::Definition {
            names,
            layout: true,
        } = &items[index].role
        {
            for user in waiting.remove(names[0]).unwrap_or_default() {
                missing[user] -= 1;
                if missing[user] == 0 {
                    pending.push(user);
                }
            }
        }
        let functions = items[index + 1..]
            .iter()
            .take_while(|item| item.parent == Some(index));
        pending.extend((index + 1..).zip(functions).filter_map(|(function, item)| {
            (mentioned[function] || matches!(item.role, Role::Root)).then_some(function)
        }));
        let mentions = items[index].mentions.clone();
        items::mentions(source, &read.tokens, mentions, |way, name| {
            for user in definitions.take(way, name, is_type) {
                mentioned[user] = true;
                if items[user].parent.is_none_or(|parent| kept[parent]) {
                    pending.push(user);
                }
            }
        });
    }
    items
        .iter()
        .zip(&kept)
        .filter(|(item, own)| !**own && item.parent.is_none_or(|parent| kept[parent]))
        .map(|(item, _)| whole_lines(source, item.range.clone()))
        .collect()
}

/// Extends a range that fills its lines over their indentation, the last
/// line break, and one empty line after it.
fn whole_lines(source: &str, range: Range<usize>) -> Range<usize> {
    let before = source[..range.start].trim_end_matches(' ');
    let after = &source[range.end..];
    if !(before.is_empty() || before.ends_with('\n')) || !after.starts_with('\n') {
        return range;
    }
    let breaks = if after.starts_with("\n\n") { 2 } else { 1 };
    before.len()..range.end + breaks
}

/// The new number of each line, counted from one, or `None` for a line
/// whose start is left out.
fn new_lines(source: &str, removed: &[Range<usize>]) -> Vec<Option<usize>> {
    let mut lines = vec![None];
    let mut removed = removed.iter().peekable();
    let (mut start, mut line) = (0, 1);
    for text in source.split_inclusive('\n') {
        while removed.next_if(|range| range.end <= start).is_some() {}
        let gone = removed.peek().is_some_and(|range| range.contains(&start));
        lines.push((!gone).then_some(line));
        // The break ends a kept line unless a range covers it.
        let last = start + text.len() - 1;
        start += text.len();
        while removed.next_if(|range| range.end <= last).is_some() {}
        if !removed.peek().is_some_and(|range| range.contains(&last)) {
            line += 1;
        }
    }
    lines
}

#[cfg(test)]
mod tests;
