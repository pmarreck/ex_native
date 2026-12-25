#[allow(dead_code, reason = "only a conversion from Latin-1 asks whether an integer is negative")]
enum UnicodeFragment<'a> {
    Binary(&'a Binary),
    Integer { point: Option<u32>, negative: bool },
    Invalid,
}

#[allow(dead_code, reason = "only programs with improper chardata build that form")]
enum UnicodeInput<'a, T, E = Binary> {
    Fragment(UnicodeFragment<'a>),
    Improper(&'a List<RecursiveItem<T>>, &'a E),
}

#[allow(dead_code, reason = "each conversion returns only some kinds of remainder")]
enum UnicodeRemainder<T, E = Binary> {
    Binary(Binary),
    List(List<RecursiveItem<T>>),
    Improper {
        head: List<RecursiveItem<T>>,
        tail: E,
        pending: Option<Binary>,
    },
}

type UnicodeNestedResult<T, E = Binary> = (String, Option<(&'static str, UnicodeRemainder<T, E>)>);

const INVALID_UNICODE_CHARDATA: RuntimeError =
    RuntimeError::BifArgument("  * 1st argument: not valid character data (an iodata term)\n");

struct UnicodeFrame<'a, T, E> {
    list: &'a List<RecursiveItem<T>>,
    items: ListIter<'a, RecursiveItem<T>>,
    visited: usize,
    tail: UnicodeTail<'a, E>,
}

impl<'a, T, E: UnicodeEnd> UnicodeFrame<'a, T, E> {
    fn new(list: &'a List<RecursiveItem<T>>, tail: Option<&'a E>) -> Self {
        Self {
            list,
            items: list.iter(),
            visited: 0,
            tail: tail.map_or(UnicodeTail::Absent, UnicodeTail::Remaining),
        }
    }

    fn rest(&self, skip: usize) -> List<RecursiveItem<T>> {
        self.list
            .drop_prefix(skip)
            .expect("visited Unicode list prefix")
    }

    fn remaining_tail(&self) -> Option<E> {
        match self.tail {
            UnicodeTail::Absent => None,
            UnicodeTail::Remaining(tail) => Some(tail.clone()),
            UnicodeTail::Current(_) => unreachable!("ancestor list is still visiting a head item"),
        }
    }
}

struct UnicodeCursor<'a, T, E = Binary> {
    frames: Vec<UnicodeFrame<'a, T, E>>,
}

enum UnicodeTail<'a, E> {
    Absent,
    Remaining(&'a E),
    Current(&'a E),
}

impl<'a, T, E: UnicodeEnd> UnicodeCursor<'a, T, E> {
    fn new(source: &'a List<RecursiveItem<T>>, tail: Option<&'a E>) -> Self {
        Self {
            frames: vec![UnicodeFrame::new(source, tail)],
        }
    }

    fn next(
        &mut self,
        fragment: &impl for<'b> Fn(&'b T) -> UnicodeInput<'b, T, E>,
    ) -> Option<UnicodeFragment<'a>> {
        while let Some(frame) = self.frames.last_mut() {
            match frame.items.next() {
                Some(RecursiveItem::Leaf(value)) => {
                    frame.visited += 1;
                    match fragment(value) {
                        UnicodeInput::Fragment(value) => return Some(value),
                        UnicodeInput::Improper(head, tail) => {
                            self.frames.push(UnicodeFrame::new(head, Some(tail)));
                        }
                    }
                }
                Some(RecursiveItem::Branch(branch)) => {
                    frame.visited += 1;
                    self.frames.push(UnicodeFrame::new(branch, None));
                }
                None => {
                    if let UnicodeTail::Remaining(tail) = frame.tail {
                        frame.tail = UnicodeTail::Current(tail);
                        // An invalid terminal raises badarg when the walk reaches it.
                        return Some(match tail.end_binary() {
                            Some(bytes) => UnicodeFragment::Binary(bytes),
                            None => UnicodeFragment::Invalid,
                        });
                    }
                    self.frames.pop();
                }
            }
        }
        None
    }

    fn remainder(
        &self,
        replace: Option<Binary>,
        binary_leaf: &impl Fn(Binary) -> T,
        improper_leaf: &impl Fn(List<RecursiveItem<T>>, E) -> T,
    ) -> UnicodeRemainder<T, E> {
        let mut frames = self.frames.iter().rev();
        let frame = frames
            .next()
            .expect("the cursor is on the first unconverted leaf");
        let (rest, tail) = if let UnicodeTail::Current(tail) = frame.tail {
            // A walk stopped on an invalid terminal raised badarg instead, so the
            // current terminal here holds a binary.
            let bytes = replace.unwrap_or_else(|| {
                tail.end_binary()
                    .expect("conversion stops on a binary terminal")
                    .clone()
            });
            let Some(parent) = frames.next() else {
                return UnicodeRemainder::Binary(bytes);
            };
            // A nested list's terminal binary becomes an item of its parent.
            (
                parent
                    .rest(parent.visited)
                    .prepend(std::iter::once(RecursiveItem::Leaf(binary_leaf(bytes)))),
                parent.remaining_tail(),
            )
        } else {
            let rest = if let Some(bytes) = replace {
                frame
                    .rest(frame.visited)
                    .prepend(std::iter::once(RecursiveItem::Leaf(binary_leaf(bytes))))
            } else {
                frame.rest(frame.visited - 1)
            };
            (rest, frame.remaining_tail())
        };
        self.wrap_remainder(rest, tail, frames.len(), improper_leaf)
    }

    fn wrap_remainder(
        &self,
        mut rest: List<RecursiveItem<T>>,
        mut tail: Option<E>,
        ancestors: usize,
        improper_leaf: &impl Fn(List<RecursiveItem<T>>, E) -> T,
    ) -> UnicodeRemainder<T, E> {
        for parent in self.frames[..ancestors].iter().rev() {
            let item = if let Some(tail) = tail {
                RecursiveItem::Leaf(improper_leaf(rest, tail))
            } else {
                RecursiveItem::Branch(rest)
            };
            rest = parent.rest(parent.visited).prepend(std::iter::once(item));
            tail = parent.remaining_tail();
        }
        if let Some(tail) = tail {
            UnicodeRemainder::Improper {
                head: rest,
                tail,
                pending: None,
            }
        } else {
            UnicodeRemainder::List(rest)
        }
    }
}

fn unicode_nested<T, E: UnicodeEnd>(
    source: &List<RecursiveItem<T>>,
    tail: Option<&E>,
    latin1: bool,
    check_leaves: bool,
    fragment: impl for<'a> Fn(&'a T) -> UnicodeInput<'a, T, E>,
    binary_leaf: impl Fn(Binary) -> T,
    improper_leaf: impl Fn(List<RecursiveItem<T>>, E) -> T,
) -> Result<UnicodeNestedResult<T, E>, RuntimeError> {
    if check_leaves {
        // OTP rejects an invalid list structure before converting code points,
        // even if an earlier byte sequence would stop conversion.
        let mut scan = UnicodeCursor::new(source, tail);
        while let Some(part) = scan.next(&fragment) {
            if matches!(part, UnicodeFragment::Invalid) {
                return Err(INVALID_UNICODE_CHARDATA);
            }
        }
    }
    let mut cursor = UnicodeCursor::new(source, tail);
    let mut encoded = String::new();
    let mut pending = Vec::new();
    while let Some(part) = cursor.next(&fragment) {
        match part {
            UnicodeFragment::Invalid => return Err(INVALID_UNICODE_CHARDATA),
            UnicodeFragment::Binary(binary) if latin1 => {
                encoded.extend(binary.as_bytes().iter().map(|&byte| char::from(byte)));
            }
            UnicodeFragment::Binary(binary) => {
                let bytes = binary.as_bytes();
                let start = if pending.is_empty() {
                    0
                } else {
                    let needed = utf8_sequence_width(pending[0]) - pending.len();
                    if bytes.len() < needed {
                        pending.extend_from_slice(bytes);
                        continue;
                    }
                    let prior = pending.len();
                    pending.extend_from_slice(&bytes[..needed]);
                    let Ok(text) = std::str::from_utf8(&pending) else {
                        pending.truncate(prior);
                        let rest = unicode_pending_remainder(
                            pending,
                            cursor.remainder(None, &binary_leaf, &improper_leaf),
                            binary_leaf,
                        );
                        return Ok((encoded, Some(("error", rest))));
                    };
                    encoded.push_str(text);
                    pending.clear();
                    needed
                };
                let bytes = &bytes[start..];
                match utf8_prefix(bytes) {
                    Ok(text) => encoded.push_str(text),
                    Err(failure) => {
                        let prefix = std::str::from_utf8(&bytes[..failure.offset])
                            .expect("validated UTF-8 prefix");
                        encoded.push_str(prefix);
                        if failure.incomplete {
                            pending.extend_from_slice(&bytes[failure.offset..]);
                        } else {
                            let offset = start + failure.offset;
                            let rest = binary.byte_slice(offset, binary.byte_length() - offset);
                            let rest = cursor.remainder(Some(rest), &binary_leaf, &improper_leaf);
                            return Ok((encoded, Some(("error", rest))));
                        }
                    }
                }
            }
            UnicodeFragment::Integer { .. } if !pending.is_empty() => {
                let rest = unicode_pending_remainder(
                    pending,
                    cursor.remainder(None, &binary_leaf, &improper_leaf),
                    binary_leaf,
                );
                return Ok((encoded, Some(("error", rest))));
            }
            UnicodeFragment::Integer { point, .. } => {
                let max = if latin1 { 0xff } else { 0x10ffff };
                let character = point.filter(|&point| point <= max).and_then(char::from_u32);
                let Some(character) = character else {
                    let rest = cursor.remainder(None, &binary_leaf, &improper_leaf);
                    return Ok((encoded, Some(("error", rest))));
                };
                encoded.push(character);
            }
        }
    }
    let remainder = utf8_prefix(&pending).err().map(|failure| {
        (
            failure.tag(),
            UnicodeRemainder::Binary(Binary::from_buffer(pending)),
        )
    });
    Ok((encoded, remainder))
}

fn unicode_pending_remainder<T, E>(
    pending: Vec<u8>,
    remainder: UnicodeRemainder<T, E>,
    binary_leaf: impl Fn(Binary) -> T,
) -> UnicodeRemainder<T, E> {
    let pending = Binary::from_buffer(pending);
    match remainder {
        UnicodeRemainder::Binary(rest) => UnicodeRemainder::List(List::from_array([
            RecursiveItem::Leaf(binary_leaf(pending)),
            RecursiveItem::Leaf(binary_leaf(rest)),
        ])),
        UnicodeRemainder::List(rest) => UnicodeRemainder::List(List::from_array([
            RecursiveItem::Leaf(binary_leaf(pending)),
            RecursiveItem::Branch(rest),
        ])),
        UnicodeRemainder::Improper { head, tail, .. } => UnicodeRemainder::Improper {
            head,
            tail,
            pending: Some(pending),
        },
    }
}
