struct List<T> {
    head: Option<std::rc::Rc<ListNode<T>>>,
    len: usize,
}

struct ListNode<T> {
    value: T,
    next: Option<std::rc::Rc<ListNode<T>>>,
}

impl<T> List<T> {
    fn from_array<const N: usize>(items: [T; N]) -> Self {
        let mut head = None;
        for value in items.into_iter().rev() {
            head = Some(std::rc::Rc::new(ListNode { value, next: head }));
        }
        Self { head, len: N }
    }

    fn first(&self) -> Option<&T> {
        self.head.as_deref().map(|node| &node.value)
    }

    fn iter(&self) -> impl Iterator<Item = &T> {
        std::iter::successors(self.head.as_deref(), |node| node.next.as_deref())
            .map(|node| &node.value)
    }

    fn len(&self) -> usize {
        self.len
    }
}

impl<T> Clone for List<T> {
    fn clone(&self) -> Self {
        Self {
            head: self.head.clone(),
            len: self.len,
        }
    }
}

impl<T> Drop for List<T> {
    fn drop(&mut self) {
        let mut head = self.head.take();
        while let Some(node) = head {
            // A shared suffix belongs to another list and can be left intact.
            match std::rc::Rc::try_unwrap(node) {
                Ok(node) => head = node.next,
                Err(_) => break,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{List, ListNode};
    use std::rc::Rc;

    #[test]
    fn drops_long_lists_iteratively_and_leaves_shared_tails_intact() {
        std::thread::Builder::new()
            .stack_size(64 * 1024)
            .spawn(|| {
                let mut head = None;
                for value in (0..100_000).rev() {
                    head = Some(Rc::new(ListNode { value, next: head }));
                }
                let tail = List { head, len: 100_000 };
                let prefix = List {
                    head: Some(Rc::new(ListNode {
                        value: -1,
                        next: tail.head.clone(),
                    })),
                    len: tail.len() + 1,
                };
                let small = List::from_array([1, 2]);
                assert_eq!(small.first(), Some(&1));
                assert!(small.iter().eq([&1, &2]));
                assert_eq!(prefix.clone().first(), Some(&-1));
                drop(prefix);
                assert_eq!(tail.first(), Some(&0));
                drop(tail);
            })
            .unwrap()
            .join()
            .unwrap();
    }
}
