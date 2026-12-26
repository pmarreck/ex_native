//! Which imports stay although nothing mentions their names.

use super::{Items, LIBRARIES, Role};
use std::collections::HashSet;

/// Types of libraries that runtime files import. A name that is missing
/// here could be a trait, whose methods need the import without naming it.
const LIBRARY_TYPES: [&str; 25] = [
    "AbortHandle",
    "Arc",
    "AtomicBool",
    "AtomicU64",
    "BTreeMap",
    "BTreeSet",
    "Cell",
    "Context",
    "Cow",
    "Duration",
    "ErrorKind",
    "File",
    "HashMap",
    "Instant",
    "Interest",
    "Mutex",
    "MutexGuard",
    "OnceLock",
    "Ordering",
    "Pin",
    "Poll",
    "RandomState",
    "Range",
    "RefCell",
    "VecDeque",
];

pub(super) struct Import<'a> {
    pub item: usize,
    /// The first name of the path.
    pub root: &'a str,
    /// The last name of the path, and the name that the import gives it.
    pub target: &'a str,
    pub name: &'a str,
}

/// A private import stays only when something mentions its name. That of a
/// trait can be used through the methods alone. All modules and traits of the
/// program are known only after the whole source, and those of a library are
/// not: there a name in lower case is a function or module. O(items + imports).
pub(super) fn settle<'a>(found: &mut Items<'a>, imports: &[Import<'a>]) {
    let modules: HashSet<_> = found.modules.iter().copied().collect();
    let (mut traits, mut others) = (HashSet::new(), HashSet::new());
    for item in &found.items {
        if let Role::Definition { names, .. } = &item.role {
            let kind = if names.len() > 1 {
                &mut traits
            } else {
                &mut others
            };
            kind.insert(names[0]);
        }
    }
    for import in imports {
        let (root, target) = (import.root, import.target);
        let relative = matches!(root, "crate" | "self" | "super");
        let library_item = LIBRARY_TYPES.contains(&target)
            || target.starts_with(|first: char| first.is_ascii_lowercase());
        // The module above can have the name from a library itself.
        let known = modules.contains(root)
            || relative && others.contains(target)
            || (relative || LIBRARIES.contains(&root)) && library_item;
        if known && !traits.contains(target) && import.name != "_" {
            found.items[import.item].role = Role::Definition {
                names: vec![import.name],
                layout: false,
            };
        }
    }
}
