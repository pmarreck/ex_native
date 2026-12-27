//! Whether a type of the program owns nothing but memory, so that a clone of
//! its value has no effect that anything could notice.

use super::super::Names;
use super::super::tokens::Kind;
use super::{Reader, is_number};
use std::collections::HashSet;
use std::ops::Range;

/// The names in the declared types that own nothing but memory, besides the
/// layouts of the program, which are looked up. Their clones and drops count
/// a reference, copy memory or release it.
const MEMORY: [&str; 14] = [
    "Binary",
    "BinaryList",
    "Bitstring",
    "EncodedKeyMap",
    "ExnShared",
    "Float",
    "Integer",
    "List",
    "NativeMap",
    "bool",
    "crate",
    "i64",
    "str",
    "u64",
];

impl<'a> Reader<'a> {
    /// The tokens of the type of each layout. It is empty for one that is
    /// declared twice, or has a clone or drop of its own.
    pub(super) fn layouts(&self, shapes: &[usize]) -> Names<'a, Range<usize>> {
        let mut layouts = Names::default();
        for &at in shapes.iter().filter(|&&at| at > 1) {
            let name = self.text(at);
            let layout = match self.text(at - 1) {
                "enum" | "struct" if matches!(self.text(at + 1), "{" | "(") => {
                    at + 1..self.partner[at + 1]
                }
                "type" => {
                    let end = (at..self.read.tokens.len()).find(|&end| self.text(end) == ";");
                    at + 1..end.expect("the end of a type alias")
                }
                "for" if matches!(self.text(at - 2), "Clone" | "Drop") => 0..0,
                _ => continue,
            };
            if layouts.insert(name, layout).is_some() {
                layouts.insert(name, 0..0);
            }
        }
        layouts
    }

    /// Whether a value of the type between these tokens owns nothing but
    /// memory. A type can hold itself, so all that it reaches is visited
    /// before any of that is known to be such.
    pub(super) fn owns_memory(&self, ty: Range<usize>, known: &mut Names<'a, bool>) -> bool {
        let mut reached = HashSet::new();
        let mut pending = vec![(None, ty)];
        while let Some((owner, tokens)) = pending.pop() {
            let mut owns = !tokens.is_empty();
            for at in tokens {
                let name = self.text(at);
                let is_variant = || name.strip_prefix('V').is_some_and(is_number);
                owns &= match self.read.tokens[at].kind {
                    // The lifetime of a text, or the variant of a union.
                    Kind::Other => name == "'static" || is_variant(),
                    Kind::Text => false,
                    Kind::Mark(mark) => b"()<>[]{},:=&".contains(&mark),
                    Kind::Name if MEMORY.contains(&name) || is_variant() => true,
                    Kind::Name => match (known.get(name), self.layouts.get(name)) {
                        (Some(&known), _) => known,
                        (None, Some(layout)) => {
                            if reached.insert(name) {
                                pending.push((Some(name), layout.clone()));
                            }
                            true
                        }
                        (None, None) => false,
                    },
                };
            }
            if !owns {
                // The rest of a cycle is looked at again.
                if let Some(owner) = owner {
                    known.insert(owner, false);
                }
                return false;
            }
        }
        known.extend(reached.into_iter().map(|name| (name, true)));
        true
    }
}
