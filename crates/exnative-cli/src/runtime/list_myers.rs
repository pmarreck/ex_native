// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the search and edit compaction of
// List.myers_difference/2,3 in Elixir's lib/elixir/lib/list.ex.

#[derive(Clone, Copy, PartialEq, Eq)]
enum ListEdit {
    Equal,
    Insert,
    Delete,
}

impl ListEdit {
    fn name(self) -> &'static str {
        match self {
            Self::Equal => "eq",
            Self::Insert => "ins",
            Self::Delete => "del",
        }
    }
}

#[derive(Clone, Copy, Default)]
struct EditCursor {
    left: usize,
    right: usize,
    history: Option<usize>,
}

struct EditStep {
    action: ListEdit,
    index: usize,
    previous: Option<usize>,
}

impl EditCursor {
    fn advance(&mut self, action: ListEdit, arena: &mut Vec<EditStep>) {
        let index = match action {
            ListEdit::Equal | ListEdit::Delete => self.left,
            ListEdit::Insert => self.right,
        };
        arena.push(EditStep {
            action,
            index,
            previous: self.history,
        });
        self.history = Some(arena.len() - 1);
        self.left += usize::from(action != ListEdit::Insert);
        self.right += usize::from(action != ListEdit::Delete);
    }

    fn extend<T>(
        &mut self,
        left: &[T],
        right: &[T],
        same: &impl Fn(&T, &T) -> bool,
        arena: &mut Vec<EditStep>,
    ) -> bool {
        while self.left < left.len()
            && self.right < right.len()
            && same(&left[self.left], &right[self.right])
        {
            self.advance(ListEdit::Equal, arena);
        }
        self.left == left.len() && self.right == right.len()
    }
}

fn list_edit_path<T>(
    left: &[T],
    right: &[T],
    same: &impl Fn(&T, &T) -> bool,
) -> (Vec<EditStep>, Option<usize>) {
    let mut arena = Vec::new();
    let mut initial = EditCursor::default();
    if initial.extend(left, right, same, &mut arena) {
        return (arena, initial.history);
    }

    // Each row contains only diagonals reachable by this many edits. Index
    // i represents diagonal (2 * i - distance).
    let mut frontier = vec![Some(initial)];
    for distance in 1..=left.len() + right.len() {
        let mut next = Vec::with_capacity(distance + 1);
        for index in 0..=distance {
            let insertion = frontier
                .get(index)
                .and_then(|cursor| *cursor)
                .filter(|cursor| cursor.right < right.len());
            let deletion = index
                .checked_sub(1)
                .and_then(|index| frontier[index])
                .filter(|cursor| cursor.left < left.len());

            let (mut cursor, action) = match (insertion, deletion) {
                (Some(insert), Some(delete)) if insert.left > delete.left => {
                    (insert, ListEdit::Insert)
                }
                (_, Some(delete)) => (delete, ListEdit::Delete),
                (Some(insert), None) => (insert, ListEdit::Insert),
                (None, None) => {
                    next.push(None);
                    continue;
                }
            };
            cursor.advance(action, &mut arena);
            if cursor.extend(left, right, same, &mut arena) {
                return (arena, cursor.history);
            }
            next.push(Some(cursor));
        }
        frontier = next;
    }
    unreachable!("deleting the left side and inserting the right always works")
}

struct EditChunk<'a, T> {
    action: ListEdit,
    items: Vec<&'a T>,
}

fn list_edit_chunks<'a, T>(
    left: &'a [T],
    right: &'a [T],
    same: &impl Fn(&T, &T) -> bool,
) -> Vec<EditChunk<'a, T>> {
    let (arena, mut history) = list_edit_path(left, right, same);
    let mut chunks: Vec<EditChunk<'_, T>> = Vec::new();
    while let Some(index) = history {
        let step = &arena[index];
        let item = match step.action {
            ListEdit::Insert => &right[step.index],
            ListEdit::Equal | ListEdit::Delete => &left[step.index],
        };
        match chunks.last_mut() {
            Some(chunk) if chunk.action == step.action => chunk.items.push(item),
            _ => chunks.push(EditChunk {
                action: step.action,
                items: vec![item],
            }),
        }
        history = step.previous;
    }
    chunks.reverse();
    chunks
}

fn list_myers<T: Clone>(
    left: &[T],
    right: &[T],
    same: impl Fn(&T, &T) -> bool,
) -> Vec<(&'static str, Vec<T>)> {
    if left.is_empty() {
        return if right.is_empty() { Vec::new() } else { vec![("ins", right.to_vec())] };
    }
    if right.is_empty() {
        return vec![("del", left.to_vec())];
    }
    let mut remaining = list_edit_chunks(left, right, &same);
    let mut output: Vec<EditChunk<'_, T>> = Vec::new();
    while let Some(mut chunk) = remaining.pop() {
        let rotates = chunk.action == ListEdit::Insert
            && remaining.len() >= 2
            && remaining.last().is_some_and(|equal| {
                equal.action == ListEdit::Equal
                    && equal.items.len() == chunk.items.len()
                    && equal.items.iter().zip(&chunk.items).all(|(a, b)| same(a, b))
            })
            && output.last().is_some_and(|next| next.action == ListEdit::Equal);
        if rotates {
            let equal = remaining.pop().expect("preceding equal chunk");
            output.last_mut().expect("following equal chunk").items.extend(equal.items);
            let previous = remaining.last_mut().expect("earlier edit");
            if previous.action == ListEdit::Insert {
                chunk.items.append(&mut previous.items);
                *previous = chunk;
                continue;
            }
        }
        output.push(chunk);
    }
    output
        .into_iter()
        .rev()
        .map(|chunk| {
            (chunk.action.name(), chunk.items.into_iter().rev().cloned().collect())
        })
        .collect()
}
