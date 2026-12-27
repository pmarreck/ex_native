//! Leaves out the functions, types and constants that a generated program
//! never refers to. Runtime files come as a whole, and most programs need
//! only a part of them.
//!
//! Names decide, without scopes: an item stays if a kept item mentions its
//! name in a way that can refer to it. `Type::name` and `value.name` never
//! mean a free function, a plain `name` never a type's own function, and
//! a path of a library neither. A field that is read is no function, and
//! `self.name()` is that of the type itself if it has one.
//! So the pass can keep too much, but what it leaves out has no mention,
//! and rustc rejects the program if that was wrong.

use super::Mapping;
use items::{Item, Items, Role, Way};
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};
use std::ops::Range;
use tokens::Tokens;

mod contents;
mod items;
mod tokens;

/// Removes the unused items, and moves the lines of the source map.
pub(super) fn apply(rust: &mut String, mappings: &mut Vec<Mapping<'_>>) {
    let mut read = tokens::read(rust);
    let removed = unused(rust, &mut read);
    let lines = new_lines(rust, &removed);
    mappings.retain_mut(|mapping| match lines[mapping.generated_line] {
        Some(line) => {
            mapping.generated_line = line;
            true
        }
        None => false,
    });
    let mut gone = removed.iter().peekable();
    read.tokens.retain(|token| {
        while gone
            .next_if(|range| range.end <= token.range.start)
            .is_some()
        {}
        gone.peek()
            .is_none_or(|range| token.range.start < range.start)
    });
    let mut edits = contents::unread(rust, &read);
    edits.extend(removed.into_iter().map(|range| (range, "")));
    edits.sort_unstable_by_key(|(range, _)| range.start);
    *rust = edited(rust, &edits);
}

/// The source with new text for some parts of its lines.
fn edited(source: &str, edits: &[(Range<usize>, &str)]) -> String {
    let mut result = String::with_capacity(source.len());
    let mut at = 0;
    for (part, text) in edits {
        result.push_str(&source[at..part.start]);
        result.push_str(text);
        at = part.end;
    }
    result.push_str(&source[at..]);
    result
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

/// What a path begins with.
enum Root {
    /// A struct, enum, union or trait of the program.
    Type,
    Module,
    /// `Self`, an alias, a type in brackets, or a renamed import unless it
    /// is from a library.
    Unknown,
    /// A name that the program does not define, or a type parameter. Only
    /// the traits of the program give these a function.
    Library,
}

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
            let names = match &item.role {
                Role::Definition { names, .. } => names,
                Role::Variables(names) => {
                    for name in names {
                        found.free.entry(name).or_default().push(index);
                    }
                    continue;
                }
                _ => continue,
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

    /// Takes the items that the mention can refer to. `root` tells what the
    /// name before a `::` is.
    fn take(&mut self, way: Way<'a>, name: &'a str, root: impl Fn(&str) -> Root) -> Vec<usize> {
        let (free, own, kind) = match way {
            Way::Plain => (true, false, None),
            Way::Member | Way::OnSelf => (false, true, None),
            Way::Path(path) => match root(path) {
                Root::Type => (false, true, Some(path)),
                Root::Module => (true, false, None),
                Root::Unknown => (true, true, None),
                Root::Library => (false, false, None),
            },
        };
        let mut taken = Vec::new();
        if free {
            taken.extend(self.free.remove(name).unwrap_or_default());
        }
        if !matches!(way, Way::Plain) {
            taken.extend(self.traits.remove(name).unwrap_or_default());
        }
        match kind.and_then(|kind| self.of_type.get_mut(&(kind, name))) {
            Some(functions) => taken.append(functions),
            None if own => taken.extend(self.own.remove(name).unwrap_or_default()),
            None => {}
        }
        taken
    }
}

/// The parts of the source to leave out, in order. Every item is visited
/// once and every mention looked up once: O(source) with hashing.
fn unused(source: &str, read: &mut Tokens) -> Vec<Range<usize>> {
    let Items {
        items,
        modules,
        aliases: stand_ins,
        variants,
    } = items::split(source, read);
    // Code names a variant after its enum, or imports it from there.
    for variant in variants {
        read.tokens[variant].kind = tokens::Kind::Other;
    }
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
    // A trait with members has their names as well.
    let structs: HashSet<_> = items
        .iter()
        .filter_map(|item| match &item.role {
            Role::Definition {
                names,
                layout: true,
            } if names.len() == 1 => Some(names[0]),
            _ => None,
        })
        .collect();
    let mut definitions = Definitions::read(&items, &layouts);
    let aliases: HashSet<_> = stand_ins.iter().map(|(name, _)| *name).collect();
    let root = |name: &str| {
        let module = matches!(name, "crate" | "self" | "super") || modules.contains(name);
        match (module, layouts.contains(name)) {
            _ if matches!(name, "" | "Self") || aliases.contains(name) => Root::Unknown,
            (true, true) => Root::Unknown,
            (true, false) => Root::Module,
            (false, true) => Root::Type,
            (false, false) => Root::Library,
        }
    };

    let stands_for = structs_of_aliases(&stand_ins, &structs);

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
            Role::Root | Role::Definition { .. } | Role::Variables(_) | Role::Test => {}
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
        let block = items[index].parent.unwrap_or(index);
        let own_type = match &items[block].role {
            Role::Impl { header } => implementing(header, &structs),
            _ => None,
        };
        let mentions = items[index].mentions.clone();
        items::mentions(source, &read.tokens, mentions, |way, name| {
            let way = match (way, own_type) {
                (Way::Path("Self") | Way::OnSelf, Some(own_type)) => Way::Path(own_type),
                (Way::Path(path), _) => Way::Path(stands_for.get(path).copied().unwrap_or(path)),
                _ => way,
            };
            for user in definitions.take(way, name, root) {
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

/// The struct or enum behind each alias of one. Two aliases of the same
/// name, or a type with the name of an alias, leave it open which is meant.
fn structs_of_aliases<'a>(
    aliases: &[(&'a str, Option<&'a str>)],
    structs: &HashSet<&'a str>,
) -> Names<'a, &'a str> {
    let mut found = HashMap::new();
    let mut unclear = HashSet::new();
    for &(name, target) in aliases {
        if structs.contains(name) || found.insert(name, target).is_some() {
            unclear.insert(name);
        }
    }
    found
        .into_iter()
        .filter_map(|(name, target)| Some((name, target?)))
        .filter(|(name, target)| structs.contains(target) && !unclear.contains(name))
        .collect()
}

/// The type that `Self` is in an impl, if its header names a single one of
/// the program. Traits are not types here.
fn implementing<'a>(header: &[(&'a str, &'a str)], structs: &HashSet<&'a str>) -> Option<&'a str> {
    let mut found = header.iter().map(|(_, name)| *name);
    let first = found.by_ref().find(|name| structs.contains(name))?;
    found
        .all(|name| name == first || !structs.contains(name))
        .then_some(first)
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
