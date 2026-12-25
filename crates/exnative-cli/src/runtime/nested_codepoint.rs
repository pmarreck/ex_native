enum NestedPointInput<'a> {
    Integer { valid: bool },
    Binary(&'a Binary),
    Invalid,
}

enum ChardataFault<R> {
    Encoding(R),
    Integer { continuation: bool },
    BadArgument,
}

type ChardataRead<R> = Result<Option<(u32, R)>, ChardataFault<R>>;

enum NestedPoint<T> {
    Proper(List<RecursiveItem<T>>),
    Improper(List<T>, Binary),
    InvalidList(List<RecursiveItem<T>>),
    InvalidBinary(Binary),
    InvalidInteger { continuation: bool },
}

struct CodepointCursor<T> {
    current: List<RecursiveItem<T>>,
    pending: List<RecursiveItem<T>>,
}

impl<T: Clone> CodepointCursor<T> {
    fn tail(&self) -> List<RecursiveItem<T>> {
        self.current.drop_prefix(1).expect("observed chardata head")
    }

    fn after_head(&self) -> List<RecursiveItem<T>> {
        let tail = self.tail();
        if self.pending.len() == 0 {
            tail
        } else if tail.len() == 0 {
            self.pending.clone()
        } else {
            self.pending
                .clone()
                .prepend(std::iter::once(RecursiveItem::Branch(tail)))
        }
    }

    fn descend(&mut self, branch: List<RecursiveItem<T>>) {
        self.pending = self.after_head();
        self.current = branch;
    }

    fn resume(&mut self) {
        self.current = std::mem::replace(&mut self.pending, List::from_array([]));
    }
}

fn nested_codepoint<T: Clone>(
    input: List<RecursiveItem<T>>,
    classify: impl for<'a> Fn(&'a T) -> NestedPointInput<'a>,
    integer: impl Fn(u32) -> T,
    binary: impl Fn(Binary) -> T,
) -> NestedPoint<T> {
    let mut cursor = CodepointCursor {
        current: input,
        pending: List::from_array([]),
    };
    loop {
        match cursor.current.iter().next().cloned() {
            None if cursor.pending.len() == 0 => return NestedPoint::Proper(cursor.current),
            None => cursor.resume(),
            Some(RecursiveItem::Branch(branch)) => cursor.descend(branch),
            Some(RecursiveItem::Leaf(leaf)) => match classify(&leaf) {
                NestedPointInput::Integer { valid: false } | NestedPointInput::Invalid => {
                    return NestedPoint::InvalidInteger {
                        continuation: cursor.pending.len() != 0 || cursor.current.len() > 1,
                    };
                }
                NestedPointInput::Integer { valid: true } if cursor.pending.len() == 0 => {
                    return NestedPoint::Proper(cursor.current);
                }
                NestedPointInput::Integer { valid: true } => {
                    return collect_codepoint_prefix(cursor, classify);
                }
                NestedPointInput::Binary(value) => {
                    let tail = cursor.after_head();
                    let bytes = value.as_bytes();
                    if let Some((point, width)) = first_utf8_codepoint(bytes) {
                        let remaining = value.byte_slice(width, bytes.len() - width);
                        return if tail.len() == 0 {
                            NestedPoint::Improper(List::from_array([integer(point)]), remaining)
                        } else {
                            NestedPoint::Proper(
                                tail.prepend(
                                    [
                                        RecursiveItem::Leaf(integer(point)),
                                        RecursiveItem::Leaf(binary(remaining)),
                                    ]
                                    .into_iter(),
                                ),
                            )
                        };
                    }
                    if !bytes.is_empty() {
                        return if tail.len() == 0 {
                            NestedPoint::InvalidBinary(value.clone())
                        } else {
                            NestedPoint::InvalidList(
                                tail.prepend(std::iter::once(RecursiveItem::Leaf(leaf))),
                            )
                        };
                    }
                    cursor.current = tail;
                    cursor.pending = List::from_array([]);
                }
            },
        }
    }
}

fn collect_codepoint_prefix<T: Clone>(
    mut cursor: CodepointCursor<T>,
    classify: impl for<'a> Fn(&'a T) -> NestedPointInput<'a>,
) -> NestedPoint<T> {
    // A nested integer head may expose three further integer list heads.
    // Keep the remaining sublists intact after that bounded prefix.
    let mut prefix = Vec::with_capacity(4);
    let suffix = loop {
        match cursor.current.iter().next().cloned() {
            None if cursor.pending.len() == 0 => break cursor.current,
            None => cursor.resume(),
            Some(RecursiveItem::Branch(branch)) => cursor.descend(branch),
            Some(RecursiveItem::Leaf(leaf)) => match classify(&leaf) {
                NestedPointInput::Integer { .. } => {
                    if prefix.len() == 3 && cursor.pending.len() == 0 {
                        break cursor.current;
                    }
                    prefix.push(leaf);
                    if prefix.len() == 4 {
                        break cursor.after_head();
                    }
                    cursor.current = cursor.tail();
                }
                NestedPointInput::Binary(value) => {
                    if cursor.pending.len() == 0 {
                        if cursor.current.len() == 1 {
                            return NestedPoint::Improper(
                                List::from_values(prefix.into_iter()),
                                value.clone(),
                            );
                        }
                        break cursor.current;
                    }
                    break cursor
                        .after_head()
                        .prepend(std::iter::once(RecursiveItem::Leaf(leaf)));
                }
                NestedPointInput::Invalid => {
                    break cursor
                        .after_head()
                        .prepend(std::iter::once(RecursiveItem::Leaf(leaf)));
                }
            },
        }
    };
    NestedPoint::Proper(suffix.prepend(prefix.into_iter().map(RecursiveItem::Leaf)))
}
