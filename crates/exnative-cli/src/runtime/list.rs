struct List<T> {
    head: Option<ListRef<T>>,
    len: usize,
}

impl<T> List<T> {
    fn from_array<const N: usize>(items: [T; N]) -> Self {
        Self::from_values(items.into_iter())
    }

    fn from_values(items: impl ExactSizeIterator<Item = T> + DoubleEndedIterator) -> Self {
        Self { head: None, len: 0 }.prepend(items)
    }

    fn reversed(items: impl Iterator<Item = T>) -> Self {
        items.fold(Self::from_array([]), |list, item| {
            list.prepend(std::iter::once(item))
        })
    }

    fn prepend(mut self, items: impl ExactSizeIterator<Item = T> + DoubleEndedIterator) -> Self {
        self.len += items.len();
        for value in items.rev() {
            self.head = Some(ListRef::new(value, self.head.take()));
        }
        self
    }

    fn first_item(&self) -> Option<&T> {
        self.head.as_ref().map(|node| &node.cell().value)
    }

    fn iter(&self) -> ListIter<'_, T> {
        ListIter {
            node: self.head.as_ref().map(ListRef::cell),
            remaining: self.len,
        }
    }

    #[allow(dead_code, reason = "kept by calls of a library method with its name")]
    fn len(&self) -> usize {
        self.len
    }

    #[allow(dead_code, reason = "kept by calls of a library method with its name")]
    fn drop_prefix(&self, count: usize) -> Option<Self> {
        let len = self.len.checked_sub(count)?;
        let mut next = self.head.as_ref();
        for _ in 0..count {
            next = next.expect("checked prefix length").cell().next.as_ref();
        }
        Some(Self {
            head: next.cloned(),
            len,
        })
    }

    #[allow(dead_code, reason = "kept by calls of a library method with its name")]
    fn match_prefix<const N: usize>(&self, exact: bool) -> Option<([&T; N], Self)> {
        if self.len < N || (exact && self.len != N) {
            return None;
        }
        let mut next = self.head.as_ref();
        let prefix = std::array::from_fn(|_| {
            let node = next.expect("checked prefix length");
            next = node.cell().next.as_ref();
            &node.cell().value
        });
        let tail = Self {
            head: next.cloned(),
            len: self.len - N,
        };
        Some((prefix, tail))
    }
}

struct ListIter<'a, T> {
    node: Option<&'a ListCell<T>>,
    remaining: usize,
}

impl<'a, T> Iterator for ListIter<'a, T> {
    type Item = &'a T;

    #[inline]
    fn next(&mut self) -> Option<&'a T> {
        let node = self.node?;
        self.node = node.next.as_ref().map(ListRef::cell);
        self.remaining -= 1;
        Some(&node.value)
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.remaining, Some(self.remaining))
    }
}

impl<T> ExactSizeIterator for ListIter<'_, T> {}

impl<T> Clone for List<T> {
    fn clone(&self) -> Self {
        Self {
            head: self.head.clone(),
            len: self.len,
        }
    }
}

impl<T: PartialEq> PartialEq for List<T> {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len && self.iter().eq(other.iter())
    }
}

impl<T: Eq> Eq for List<T> {}

impl<T: std::hash::Hash> std::hash::Hash for List<T> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&self.len, state);
        for item in self.iter() {
            std::hash::Hash::hash(item, state);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::List;

    #[test]
    fn drops_long_lists_iteratively_and_leaves_shared_tails_intact() {
        let check_drop = || {
            let tail = List::from_values(0..100_000);
            let prefix = tail.clone().prepend([-1].into_iter());
            let suffix = prefix.head.as_ref().unwrap().cell().next.as_ref().unwrap();
            assert!(suffix.ptr_eq(tail.head.as_ref().unwrap()));
            let small = List::from_array([1, 2]);
            assert_eq!(small.first_item(), Some(&1));
            assert!(small.iter().eq([&1, &2]));
            assert!(small.match_prefix::<1>(true).is_none());
            let (head, shared) = small.match_prefix::<1>(false).unwrap();
            assert_eq!(head, [&1]);
            drop(small);
            assert_eq!(shared.first_item(), Some(&2));
            assert_eq!(prefix.clone().first_item(), Some(&-1));
            drop(prefix);
            assert_eq!(tail.first_item(), Some(&0));
            drop(tail);
        };
        #[cfg(target_os = "wasi")]
        check_drop(); // Wasmtime sets the test runner's guest stack limit.
        #[cfg(not(target_os = "wasi"))]
        std::thread::Builder::new()
            .stack_size(64 * 1024)
            .spawn(check_drop)
            .unwrap()
            .join()
            .unwrap();
    }
}
