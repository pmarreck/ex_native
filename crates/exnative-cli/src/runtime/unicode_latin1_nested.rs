impl<T: Clone, E: UnicodeEnd> UnicodeCursor<'_, T, E> {
    fn latin1_chunks(
        &self,
        chunks: &List<Binary>,
        binary_leaf: &impl Fn(Binary) -> T,
        improper_leaf: &impl Fn(List<RecursiveItem<T>>, E) -> T,
    ) -> UnicodeRemainder<T, E> {
        let ancestors = self.frames.len() - 1;
        let frame = &self.frames[ancestors];
        let chunks = chunks
            .iter()
            .map(|bytes| RecursiveItem::Leaf(binary_leaf(bytes.clone())))
            .collect::<Vec<_>>();
        let (rest, tail) = if matches!(frame.tail, UnicodeTail::Current(_)) {
            (List::from_values(chunks.into_iter()), None)
        } else {
            (
                frame.rest(frame.visited).prepend(chunks.into_iter()),
                frame.remaining_tail(),
            )
        };
        self.wrap_remainder(rest, tail, ancestors, improper_leaf)
    }

    fn latin1_integer(
        &self,
        pending: Option<Binary>,
        binary_leaf: &impl Fn(Binary) -> T,
        improper_leaf: &impl Fn(List<RecursiveItem<T>>, E) -> T,
    ) -> UnicodeRemainder<T, E> {
        let ancestors = self.frames.len() - 1;
        let frame = &self.frames[ancestors];
        let original = frame.rest(frame.visited - 1);
        let rest = if let Some(pending) = pending {
            original.prepend(std::iter::once(RecursiveItem::Leaf(binary_leaf(pending))))
        } else {
            let point = original
                .iter().next()
                .expect("cursor is on an integer")
                .clone();
            let wrapped = RecursiveItem::Branch(List::from_array([point]));
            frame.rest(frame.visited).prepend(std::iter::once(wrapped))
        };
        self.wrap_remainder(rest, frame.remaining_tail(), ancestors, improper_leaf)
    }
}

type Latin1NestedResult<T, E = Binary> = (Binary, Option<(&'static str, UnicodeRemainder<T, E>)>);

fn unicode_nested_to_latin1<T: Clone, E: UnicodeEnd>(
    source: &List<RecursiveItem<T>>,
    tail: Option<&E>,
    latin1_input: bool,
    fragment: impl for<'a> Fn(&'a T) -> UnicodeInput<'a, T, E>,
    binary_leaf: impl Fn(Binary) -> T,
    improper_leaf: impl Fn(List<RecursiveItem<T>>, E) -> T,
) -> Result<Latin1NestedResult<T, E>, RuntimeError> {
    let mut cursor = UnicodeCursor::new(source, tail);
    let mut output = Latin1Output::default();
    while let Some(part) = cursor.next(&fragment) {
        let failure = match part {
            UnicodeFragment::Binary(binary) if latin1_input => {
                output.bytes.extend_from_slice(binary.as_bytes());
                None
            }
            UnicodeFragment::Binary(binary) => output.append_utf8(binary).map(|rest| match rest {
                Latin1BinaryRemainder::Binary(bytes) => {
                    cursor.remainder(Some(bytes), &binary_leaf, &improper_leaf)
                }
                Latin1BinaryRemainder::Chunks(chunks) => {
                    cursor.latin1_chunks(&chunks, &binary_leaf, &improper_leaf)
                }
            }),
            UnicodeFragment::Integer { point, negative } => {
                if let Some(pending) = output.take_pending() {
                    Some(cursor.latin1_integer(Some(pending), &binary_leaf, &improper_leaf))
                } else if negative {
                    return Err(INVALID_UNICODE_CHARDATA);
                } else if let Some(byte) = point.and_then(|point| u8::try_from(point).ok()) {
                    output.bytes.push(byte);
                    None
                } else {
                    Some(cursor.latin1_integer(None, &binary_leaf, &improper_leaf))
                }
            }
            UnicodeFragment::Invalid => return Err(INVALID_UNICODE_CHARDATA),
        };
        if let Some(rest) = failure {
            return Ok((Binary::from_buffer(output.bytes), Some(("error", rest))));
        }
    }
    let remainder = output
        .take_pending()
        .map(|pending| ("incomplete", UnicodeRemainder::Binary(pending)));
    Ok((Binary::from_buffer(output.bytes), remainder))
}
