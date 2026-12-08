// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the search and edit compaction of
// List.myers_difference/2,3 in Elixir's lib/elixir/lib/list.ex.

mod nested_list_myers {
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub(super) enum Kind {
        Equal,
        Insert,
        Delete,
    }

    impl Kind {
        pub(super) fn name(self) -> &'static str {
            match self {
                Self::Equal => "eq",
                Self::Insert => "ins",
                Self::Delete => "del",
            }
        }
    }

    enum Action<D> {
        Item(Kind, usize),
        Difference(D),
    }

    struct Step<D> {
        action: Action<D>,
        previous: Option<usize>,
    }

    #[derive(Clone, Copy, Default)]
    struct Cursor {
        left: usize,
        right: usize,
        vertical: usize,
        latest: Option<usize>,
    }

    impl Cursor {
        fn record<D>(&mut self, action: Action<D>, history: &mut Vec<Step<D>>) {
            let previous = self.latest.replace(history.len());
            history.push(Step { action, previous });
        }
    }

    fn extend_equal<T, D>(
        cursor: &mut Cursor,
        left: &[T],
        right: &[T],
        same: &impl Fn(&T, &T) -> bool,
        history: &mut Vec<Step<D>>,
    ) -> bool {
        while let (Some(first), Some(second)) = (left.get(cursor.left), right.get(cursor.right)) {
            if !same(first, second) {
                break;
            }
            cursor.record(Action::Item(Kind::Equal, cursor.left), history);
            cursor.left += 1;
            cursor.right += 1;
            cursor.vertical += 1;
        }
        cursor.left == left.len() && cursor.right == right.len()
    }

    fn extend_edit<T, D, E>(
        cursor: &mut Cursor,
        insert: bool,
        left: &[T],
        right: &[T],
        diff: &mut impl FnMut(&T, &T) -> Result<Option<D>, E>,
        history: &mut Vec<Step<D>>,
    ) -> Result<(), E> {
        if let (Some(first), Some(second)) = (left.get(cursor.left), right.get(cursor.right)) {
            if let Some(script) = diff(first, second)? {
                cursor.record(Action::Difference(script), history);
                cursor.left += 1;
                cursor.right += 1;
                cursor.vertical += 1;
                return Ok(());
            }
        }
        if insert {
            if cursor.right < right.len() {
                cursor.record(Action::Item(Kind::Insert, cursor.right), history);
                cursor.right += 1;
            }
        } else {
            if cursor.left < left.len() {
                cursor.record(Action::Item(Kind::Delete, cursor.left), history);
                cursor.left += 1;
            }
            cursor.vertical += 1;
        }
        Ok(())
    }

    pub(super) enum Chunk<'a, T, D> {
        Items(Kind, Vec<&'a T>),
        Difference(D),
    }

    fn search<T, D, E>(
        left: &[T],
        right: &[T],
        same: &impl Fn(&T, &T) -> bool,
        mut diff: impl FnMut(&T, &T) -> Result<Option<D>, E>,
    ) -> Result<(Vec<Step<D>>, Option<usize>), E> {
        let mut history = Vec::new();
        let mut start = Cursor::default();
        if extend_equal(&mut start, left, right, same, &mut history) {
            return Ok((history, start.latest));
        }
        let mut frontier = vec![start];
        for distance in 1..=left.len() + right.len() {
            let mut next = Vec::with_capacity(distance + 1);
            for index in 0..=distance {
                let insert = index == distance
                    || (index != 0 && frontier[index - 1].vertical > frontier[index].vertical);
                let mut cursor = frontier[index - usize::from(insert)];
                extend_edit(&mut cursor, insert, left, right, &mut diff, &mut history)?;
                if extend_equal(&mut cursor, left, right, same, &mut history) {
                    return Ok((history, cursor.latest));
                }
                next.push(cursor);
            }
            frontier = next;
        }
        unreachable!("a row of insertions and deletions can always finish")
    }

    pub(super) fn nested_edits<'a, T, D: Clone, E>(
        left: &'a [T],
        right: &'a [T],
        same: impl Fn(&T, &T) -> bool,
        diff: impl FnMut(&T, &T) -> Result<Option<D>, E>,
    ) -> Result<Vec<Chunk<'a, T, D>>, E> {
        let (history, mut latest) = search(left, right, &same, diff)?;
        let mut chunks = Vec::new();
        while let Some(step) = latest {
            let Step { action, previous } = &history[step];
            match action {
                Action::Difference(script) => chunks.push(Chunk::Difference(script.clone())),
                Action::Item(kind, index) => {
                    let value = match kind {
                        Kind::Equal | Kind::Delete => &left[*index],
                        Kind::Insert => &right[*index],
                    };
                    if let Some(Chunk::Items(previous_kind, items)) = chunks.last_mut()
                        && previous_kind == kind
                    {
                        items.push(value);
                    } else if rotate_equal_insert(&mut chunks, &same) {
                        continue;
                    } else {
                        chunks.push(Chunk::Items(*kind, vec![value]));
                    }
                }
            }
            latest = *previous;
        }
        chunks.reverse();
        for chunk in &mut chunks {
            if let Chunk::Items(_, items) = chunk {
                items.reverse();
            }
        }
        Ok(chunks)
    }

    fn rotate_equal_insert<T, D>(
        chunks: &mut Vec<Chunk<'_, T, D>>,
        same: &impl Fn(&T, &T) -> bool,
    ) -> bool {
        let [
            ..,
            Chunk::Items(Kind::Equal, _),
            Chunk::Items(Kind::Insert, inserted),
            Chunk::Items(Kind::Equal, earlier),
        ] = chunks.as_slice()
        else {
            return false;
        };
        if inserted.len() != earlier.len() || !inserted.iter().zip(earlier).all(|(a, b)| same(a, b))
        {
            return false;
        }
        let Some(Chunk::Items(Kind::Equal, earlier)) = chunks.pop() else {
            unreachable!()
        };
        let inserted = chunks.pop().expect("adjacent insertion");
        let Some(Chunk::Items(Kind::Equal, later)) = chunks.last_mut() else {
            unreachable!()
        };
        later.extend(earlier);
        chunks.push(inserted);
        true
    }
}
