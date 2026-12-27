//! The places that a value can be read from, such as `x.1`, and their types.

use super::super::tokens::Kind;
use super::{Reader, Taken, is_number};
use std::ops::Range;

/// The types whose values are only copied, and have no `Drop`.
const COPIED: [&str; 5] = ["&'static str", "i64", "u64", "bool", "Float"];

impl Reader<'_> {
    pub(super) fn is_copied(&self, ty: &Range<usize>) -> bool {
        !ty.is_empty() && COPIED.contains(&self.between(ty.start, ty.end - 1))
    }

    pub(super) fn same(&self, one: Range<usize>, other: Range<usize>) -> bool {
        one.map(|at| self.text(at))
            .eq(other.map(|at| self.text(at)))
    }

    /// The type of a place in a value of the type `ty`: `fields` are tokens
    /// such as `.1.0`. `None` unless each is a field of a tuple, or of one
    /// that is shared.
    pub(super) fn field(&self, mut ty: Range<usize>, fields: Range<usize>) -> Option<Range<usize>> {
        for field in fields.skip(1).step_by(2) {
            let mut index: usize = self.text(field).parse().ok()?;
            // An alias has the tokens `= ...`. Each step leads to an earlier
            // name, or ends at the limit.
            for _ in 0..8 {
                let alias = (ty.len() == 1).then(|| self.layouts.get(self.text(ty.start)));
                let Some(layout) = alias else { break };
                let layout = layout.filter(|layout| self.text(layout.start) == "=")?;
                ty = layout.start + 1..layout.end;
            }
            let shared = ["crate", ":", ":", "ExnShared", "<"];
            if (ty.start..ty.end)
                .take(5)
                .map(|at| self.text(at))
                .eq(shared)
                && self.text(ty.end - 1) == ">"
            {
                ty = ty.start + 5..ty.end - 1;
            }
            if ty.is_empty() || self.text(ty.start) != "(" || self.partner[ty.start] + 1 != ty.end {
                return None;
            }
            let (mut at, end) = (ty.start + 1, ty.end - 1);
            let mut depth = 0;
            let mut start = at;
            loop {
                if at >= end {
                    return None;
                }
                match self.text(at) {
                    "(" | "[" | "{" => {
                        at = self.partner[at] + 1;
                        continue;
                    }
                    "<" => depth += 1,
                    ">" => depth -= 1,
                    "," if depth == 0 => {
                        if index == 0 {
                            break;
                        }
                        index -= 1;
                        start = at + 1;
                    }
                    _ => {}
                }
                at += 1;
            }
            ty = start..at;
        }
        Some(ty)
    }

    /// The place in `x.1.clone()`, `(*x).clone()` or, for a copied value,
    /// `x.1`, if that is all between the brackets of a variant.
    pub(super) fn place(&self, open: usize, copied: bool) -> Option<Taken> {
        let close = self.partner[open];
        let mut place = open + 1..close;
        let clone = close.saturating_sub(4);
        let calls = [".", "clone", "(", ")"];
        if clone > open + 1 && (clone..close).map(|at| self.text(at)).eq(calls) {
            place.end = clone;
            if self.text(place.start) == "(" && self.partner[place.start] + 1 == place.end {
                place = place.start + 1..place.end - 1;
                if self.text(place.start) == "*" {
                    place.start += 1;
                }
                if place.len() != 1 {
                    return None;
                }
            }
        } else if !copied {
            return None;
        }
        let local = place.start;
        let fields = local + 1..place.end;
        let plain = fields.len() % 2 == 0
            && fields.clone().step_by(2).all(|dot| self.text(dot) == ".")
            && fields
                .clone()
                .skip(1)
                .step_by(2)
                .all(|field| is_number(self.text(field)));
        (plain && self.is_local(local)).then_some(Taken { local, fields })
    }

    /// Whether a name can only be that of a local. It is not if anything in the
    /// program declares a constant or the like with it, or if it is in
    /// capitals, as those of the libraries are.
    pub(super) fn is_local(&self, at: usize) -> bool {
        let name = self.text(at);
        let first = name.trim_start_matches('_').bytes().next();
        self.read.tokens.get(at).map(|token| token.kind) == Some(Kind::Name)
            && first.is_some_and(|first| first.is_ascii_lowercase())
            && !self.constants.contains(name)
            && !matches!(
                name,
                "true" | "false" | "self" | "crate" | "super" | "mut" | "ref" | "box" | "const"
            )
    }
}
