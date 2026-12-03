enum UnicodeFragment<'a> {
    Binary(&'a Binary),
    Integer(Option<u32>),
    Invalid,
}

enum UnicodeRemainder<T> {
    Binary(Binary),
    List(List<RecursiveItem<T>>),
}

type UnicodeNestedResult<T> = (String, Option<(&'static str, UnicodeRemainder<T>)>);

const INVALID_UNICODE_CHARDATA: RuntimeError =
    RuntimeError::BifArgument("  * 1st argument: not valid character data (an iodata term)\n");

struct UnicodeFrame<'a, T> {
    list: &'a List<RecursiveItem<T>>,
    items: ListIter<'a, RecursiveItem<T>>,
    visited: usize,
}

impl<'a, T> UnicodeFrame<'a, T> {
    fn new(list: &'a List<RecursiveItem<T>>) -> Self {
        Self {
            list,
            items: list.iter(),
            visited: 0,
        }
    }

    fn rest(&self, skip: usize) -> List<RecursiveItem<T>> {
        self.list.drop_prefix(skip).expect("visited Unicode list prefix")
    }
}

struct UnicodeCursor<'a, T> {
    frames: Vec<UnicodeFrame<'a, T>>,
}

impl<'a, T> UnicodeCursor<'a, T> {
    fn next(&mut self) -> Option<&'a T> {
        while let Some(frame) = self.frames.last_mut() {
            match frame.items.next() {
                Some(RecursiveItem::Leaf(value)) => {
                    frame.visited += 1;
                    return Some(value);
                }
                Some(RecursiveItem::Branch(branch)) => {
                    frame.visited += 1;
                    self.frames.push(UnicodeFrame::new(branch));
                }
                None => {
                    self.frames.pop();
                }
            }
        }
        None
    }

    fn remainder(&self, replace: Option<T>) -> List<RecursiveItem<T>> {
        let mut frames = self.frames.iter().rev();
        let frame = frames.next().expect("the cursor is on the first unconverted leaf");
        let mut rest = match replace {
            Some(leaf) => frame.rest(frame.visited).prepend(std::iter::once(RecursiveItem::Leaf(leaf))),
            None => frame.rest(frame.visited - 1),
        };
        for parent in frames {
            rest = parent.rest(parent.visited).prepend(std::iter::once(RecursiveItem::Branch(rest)));
        }
        rest
    }
}

fn unicode_nested<T>(
    source: &List<RecursiveItem<T>>,
    latin1: bool,
    check_leaves: bool,
    fragment: impl for<'a> Fn(&'a T) -> UnicodeFragment<'a>,
    binary_leaf: impl Fn(Binary) -> T,
) -> Result<UnicodeNestedResult<T>, RuntimeError> {
    if check_leaves {
        // OTP rejects an invalid list structure before converting code points,
        // even if an earlier byte sequence would stop conversion.
        let mut scan = UnicodeCursor {
            frames: vec![UnicodeFrame::new(source)],
        };
        while let Some(leaf) = scan.next() {
            if matches!(fragment(leaf), UnicodeFragment::Invalid) {
                return Err(INVALID_UNICODE_CHARDATA);
            }
        }
    }
    let mut cursor = UnicodeCursor {
        frames: vec![UnicodeFrame::new(source)],
    };
    let mut encoded = String::new();
    let mut pending = Vec::new();
    while let Some(leaf) = cursor.next() {
        match fragment(leaf) {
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
                        let rest = unicode_pending_remainder(pending, cursor.remainder(None), binary_leaf);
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
                            let rest = cursor.remainder(Some(binary_leaf(rest)));
                            return Ok((encoded, Some(("error", UnicodeRemainder::List(rest)))));
                        }
                    }
                }
            }
            UnicodeFragment::Integer(_) if !pending.is_empty() => {
                let rest = unicode_pending_remainder(pending, cursor.remainder(None), binary_leaf);
                return Ok((encoded, Some(("error", rest))));
            }
            UnicodeFragment::Integer(point) => {
                let max = if latin1 { 0xff } else { 0x10ffff };
                let character = point.filter(|&point| point <= max).and_then(char::from_u32);
                let Some(character) = character else {
                    let rest = cursor.remainder(None);
                    return Ok((encoded, Some(("error", UnicodeRemainder::List(rest)))));
                };
                encoded.push(character);
            }
        }
    }
    let remainder = utf8_prefix(&pending)
        .err()
        .map(|failure| (failure.tag(), UnicodeRemainder::Binary(Binary::from_buffer(pending))));
    Ok((encoded, remainder))
}

fn unicode_pending_remainder<T>(
    pending: Vec<u8>,
    remainder: List<RecursiveItem<T>>,
    binary_leaf: impl Fn(Binary) -> T,
) -> UnicodeRemainder<T> {
    let pending = RecursiveItem::Leaf(binary_leaf(Binary::from_buffer(pending)));
    // Preserve the remaining input as the second element of the error term.
    UnicodeRemainder::List(List::from_array([pending, RecursiveItem::Branch(remainder)]))
}
