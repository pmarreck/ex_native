// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted from the List.myers_difference/2 search and edit compaction in
// Elixir v1.20.5. The frontier uses an arena of borrowed grapheme ranges.

#[derive(Clone, Copy, PartialEq, Eq)]
enum DiffKind {
    Equal,
    Delete,
    Insert,
}

impl DiffKind {
    fn atom(self) -> &'static str {
        match self {
            Self::Equal => "eq",
            Self::Delete => "del",
            Self::Insert => "ins",
        }
    }
}

type BinaryDiff = List<crate::ExnShared<(&'static str, Binary)>>;

// Keep the frontier and indices into an edit arena. Shared histories can be
// discarded together without recursive drops or copying a script per path.
#[derive(Clone, Copy, Default)]
struct DiffPath {
    diagonal_reach: usize,
    left: usize,
    right: usize,
    previous: Option<usize>,
}

struct DiffEdit {
    previous: Option<usize>,
    kind: DiffKind,
    range: std::ops::Range<usize>,
}

impl DiffPath {
    fn record(&mut self, edits: &mut Vec<DiffEdit>, kind: DiffKind, range: std::ops::Range<usize>) {
        if !range.is_empty() {
            let previous = self.previous.replace(edits.len());
            edits.push(DiffEdit {
                previous,
                kind,
                range,
            });
        }
    }

    fn advance(
        &mut self,
        insertion: bool,
        left_len: usize,
        right_len: usize,
        edits: &mut Vec<DiffEdit>,
    ) {
        if insertion {
            let start = self.right;
            self.right += usize::from(self.right < right_len);
            self.record(edits, DiffKind::Insert, start..self.right);
        } else {
            // Empty deletion moves still affect the pinned tie breaker.
            self.diagonal_reach += 1;
            let start = self.left;
            self.left += usize::from(self.left < left_len);
            self.record(edits, DiffKind::Delete, start..self.left);
        }
    }

    fn equal_run(&mut self, left: &[&[u8]], right: &[&[u8]], edits: &mut Vec<DiffEdit>) -> bool {
        let start = self.left;
        while self.left < left.len()
            && self.right < right.len()
            && left[self.left] == right[self.right]
        {
            self.left += 1;
            self.right += 1;
        }
        self.diagonal_reach += self.left - start;
        self.record(edits, DiffKind::Equal, start..self.left);
        self.left == left.len() && self.right == right.len()
    }
}

fn string_myers_difference(left: Binary, right: Binary) -> BinaryDiff {
    match (left.as_bytes().is_empty(), right.as_bytes().is_empty()) {
        (true, true) => return List::from_array([]),
        (true, false) => {
            return List::from_values(std::iter::once(crate::ExnShared::new(("ins", right))));
        }
        (false, true) => {
            return List::from_values(std::iter::once(crate::ExnShared::new(("del", left))));
        }
        (false, false) => {}
    }

    let left: Vec<_> = graphemes(left.as_bytes()).collect();
    let right: Vec<_> = graphemes(right.as_bytes()).collect();
    let mut edits = Vec::new();
    let mut start = DiffPath::default();
    if start.equal_run(&left, &right, &mut edits) {
        return compact_myers_edits(&left, &right, &edits, start.previous);
    }
    let mut frontier = vec![start];
    let mut next = Vec::new();
    for depth in 1..=left.len() + right.len() {
        for diagonal in 0..=depth {
            // Elixir chooses a deletion when the two paths have equal reach.
            let insertion = diagonal > 0
                && (diagonal == depth
                    || frontier[diagonal - 1].diagonal_reach > frontier[diagonal].diagonal_reach);
            let mut path = frontier[diagonal - usize::from(insertion)];
            path.advance(insertion, left.len(), right.len(), &mut edits);
            if path.equal_run(&left, &right, &mut edits) {
                return compact_myers_edits(&left, &right, &edits, path.previous);
            }
            next.push(path);
        }
        std::mem::swap(&mut frontier, &mut next);
        next.clear();
    }
    unreachable!("deleting the first string and inserting the second is an edit script")
}

fn compact_myers_edits(
    left: &[&[u8]],
    right: &[&[u8]],
    edits: &[DiffEdit],
    mut previous: Option<usize>,
) -> BinaryDiff {
    let mut groups: Vec<(DiffKind, Vec<&[u8]>)> = Vec::new();
    while let Some(index) = previous {
        let edit = &edits[index];
        let source = if edit.kind == DiffKind::Insert {
            right
        } else {
            left
        };
        if groups.last().is_some_and(|(kind, _)| *kind != edit.kind)
            && matches!(groups.as_slice(), [.., (DiffKind::Equal, _), (DiffKind::Insert, insertion), (DiffKind::Equal, equal)] if insertion == equal)
        {
            // Follow the pinned reverse compaction rule for a repeated insertion.
            let (_, equal) = groups.pop().expect("equal run");
            let previous_equal = groups.len() - 2;
            groups[previous_equal].1.extend(equal);
        }
        if groups.last().is_none_or(|(kind, _)| *kind != edit.kind) {
            groups.push((edit.kind, Vec::new()));
        }
        groups
            .last_mut()
            .expect("current diff group")
            .1
            .extend(source[edit.range.clone()].iter().rev().copied());
        previous = edit.previous;
    }

    List::from_values(groups.into_iter().rev().map(|(kind, reversed)| {
        let mut bytes = Vec::with_capacity(reversed.iter().map(|token| token.len()).sum());
        for token in reversed.into_iter().rev() {
            bytes.extend_from_slice(token);
        }
        crate::ExnShared::new((kind.atom(), Binary::from_buffer(bytes)))
    }))
}
