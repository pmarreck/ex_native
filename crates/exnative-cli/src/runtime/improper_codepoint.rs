type ChardataItem<T> = RecursiveItem<DeepUnicodeItem<T>>;

#[derive(Clone)]
enum ChardataTail<T> {
    Binary(Binary),
    List(List<ChardataItem<T>>, Option<Binary>),
}

enum ChardataFocus<T> {
    Empty,
    Binary(Binary, Option<ChardataTail<T>>),
    Integer {
        value: T,
        valid: bool,
        tail: ChardataTail<T>,
        pending: Option<ChardataTail<T>>,
    },
    Invalid {
        continuation: bool,
    },
}

impl<T: Clone> ChardataTail<T> {
    fn list(items: List<ChardataItem<T>>, terminal: Option<Binary>) -> Self {
        match terminal {
            Some(tail) if items.len() == 0 => Self::Binary(tail),
            tail => Self::List(items, tail),
        }
    }

    fn empty() -> Self {
        Self::List(List::from_array([]), None)
    }

    fn is_nil(&self) -> bool {
        matches!(self, Self::List(items, None) if items.len() == 0)
    }

    fn prepend(
        self,
        items: impl ExactSizeIterator<Item = ChardataItem<T>> + DoubleEndedIterator,
    ) -> Self {
        match self {
            Self::Binary(tail) => Self::list(List::from_values(items), Some(tail)),
            Self::List(tail, terminal) => Self::List(tail.prepend(items), terminal),
        }
    }

    fn item(self, binary: &impl Fn(Binary) -> T) -> ChardataItem<T> {
        match self {
            Self::Binary(tail) => RecursiveItem::Leaf(DeepUnicodeItem::Scalar(binary(tail))),
            Self::List(tail, None) => RecursiveItem::Branch(tail),
            Self::List(head, Some(tail)) => RecursiveItem::Leaf(DeepUnicodeItem::Improper(
                crate::ExnShared::new((head, tail)),
            )),
        }
    }

    fn attach(self, pending: Option<Self>, binary: &impl Fn(Binary) -> T) -> Self {
        match pending {
            None => self,
            Some(pending) if self.is_nil() => pending,
            Some(pending) => pending.prepend(std::iter::once(self.item(binary))),
        }
    }

    fn focus(
        mut self,
        mut pending: Option<Self>,
        classify: &impl for<'a> Fn(&'a T) -> NestedPointInput<'a>,
        binary: &impl Fn(Binary) -> T,
    ) -> ChardataFocus<T> {
        loop {
            let (items, terminal) = match self {
                Self::List(items, terminal) => (items, terminal),
                Self::Binary(bytes) => return ChardataFocus::Binary(bytes, pending),
            };
            let Some(item) = items.first() else {
                let Some(next) = pending.take() else {
                    return ChardataFocus::Empty;
                };
                self = next;
                continue;
            };
            let tail = Self::list(
                items.drop_prefix(1).expect("observed chardata head"),
                terminal,
            );
            self = match item {
                RecursiveItem::Leaf(DeepUnicodeItem::Scalar(value)) => match classify(value) {
                    NestedPointInput::Integer { valid } => {
                        return ChardataFocus::Integer {
                            value: value.clone(),
                            valid,
                            tail,
                            pending,
                        };
                    }
                    NestedPointInput::Binary(bytes) => Self::Binary(bytes.clone()),
                },
                RecursiveItem::Branch(branch) => Self::List(branch.clone(), None),
                RecursiveItem::Leaf(DeepUnicodeItem::Improper(list)) => {
                    Self::list(list.0.clone(), Some(list.1.clone()))
                }
                RecursiveItem::Leaf(DeepUnicodeItem::Invalid) => {
                    return ChardataFocus::Invalid {
                        continuation: pending.is_some() || !tail.is_nil(),
                    };
                }
            };
            // A nonempty inner suffix is a single item in the outer continuation.
            pending = if tail.is_nil() {
                pending
            } else {
                Some(tail.attach(pending, binary))
            };
        }
    }

    fn integer_suffix(
        mut self,
        mut pending: Option<Self>,
        classify: &impl for<'a> Fn(&'a T) -> NestedPointInput<'a>,
        binary: &impl Fn(Binary) -> T,
    ) -> Self {
        // The integer lookahead exposes up to three more heads. Keeping the
        // remaining suffix as an item preserves the shape of a later error.
        let mut prefix = Vec::with_capacity(3);
        let rest = loop {
            match self.focus(pending, classify, binary) {
                ChardataFocus::Integer {
                    value,
                    tail,
                    pending: next,
                    ..
                } => {
                    prefix.push(RecursiveItem::Leaf(DeepUnicodeItem::Scalar(value)));
                    if prefix.len() == 3 {
                        break tail.attach(next, binary);
                    }
                    self = tail;
                    pending = next;
                }
                ChardataFocus::Binary(bytes, next) => {
                    break Self::Binary(bytes).attach(next, binary);
                }
                ChardataFocus::Empty => break Self::empty(),
                ChardataFocus::Invalid { .. } => {
                    break Self::List(
                        List::from_array([RecursiveItem::Leaf(DeepUnicodeItem::Invalid)]),
                        None,
                    );
                }
            }
        };
        rest.prepend(prefix.into_iter())
    }

    fn read(
        &self,
        classify: &impl for<'a> Fn(&'a T) -> NestedPointInput<'a>,
        decode: &impl Fn(&T) -> Option<u32>,
        binary: &impl Fn(Binary) -> T,
    ) -> ChardataRead<Self> {
        let mut input = self.clone();
        loop {
            match input.focus(None, classify, binary) {
                ChardataFocus::Empty => return Ok(None),
                ChardataFocus::Integer {
                    value,
                    valid,
                    tail,
                    pending,
                } => {
                    let point =
                        valid
                            .then(|| decode(&value))
                            .flatten()
                            .ok_or(ChardataFault::Integer {
                                continuation: pending.is_some() || !tail.is_nil(),
                            })?;
                    let rest = if pending.is_some() {
                        tail.integer_suffix(pending, classify, binary)
                    } else {
                        tail
                    };
                    return Ok(Some((point, rest)));
                }
                ChardataFocus::Binary(bytes, pending) => {
                    let data = bytes.as_bytes();
                    if let Some((point, width)) = first_utf8_codepoint(data) {
                        let tail = Self::Binary(bytes.byte_slice(width, data.len() - width));
                        return Ok(Some((point, tail.attach(pending, binary))));
                    }
                    if !data.is_empty() {
                        return Err(ChardataFault::Encoding(
                            Self::Binary(bytes).attach(pending, binary),
                        ));
                    }
                    let Some(next) = pending else { return Ok(None) };
                    input = next;
                }
                ChardataFocus::Invalid { continuation } => {
                    return Err(ChardataFault::Integer { continuation });
                }
            }
        }
    }

    fn latin1_tail(
        &self,
        classify: &impl for<'a> Fn(&'a T) -> NestedPointInput<'a>,
        binary: &impl Fn(Binary) -> T,
    ) -> Option<Self> {
        match self.clone().focus(None, classify, binary) {
            ChardataFocus::Integer {
                value,
                tail,
                pending,
                ..
            } => {
                let rest = if pending.is_some() {
                    tail.integer_suffix(pending, classify, binary)
                } else {
                    tail
                };
                Some(rest.prepend(std::iter::once(RecursiveItem::Leaf(
                    DeepUnicodeItem::Scalar(value),
                ))))
            }
            ChardataFocus::Empty => Some(Self::empty()),
            ChardataFocus::Binary(..) | ChardataFocus::Invalid { .. } => None,
        }
    }
}
