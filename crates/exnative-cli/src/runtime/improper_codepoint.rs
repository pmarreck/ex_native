type ChardataItem<T, E> = RecursiveItem<DeepUnicodeItem<T, E>>;

trait ChardataEnd<T>: Clone {
    fn binary(value: Binary) -> Self;
    /// An end holding an invalid term, when this end type can carry one.
    fn invalid(value: T) -> Option<Self>;
    fn as_binary(&self) -> Option<&Binary>;
    fn into_leaf(self, binary: &impl Fn(Binary) -> T) -> T;
}

impl<T> ChardataEnd<T> for Binary {
    fn binary(value: Binary) -> Self {
        value
    }

    fn invalid(_value: T) -> Option<Self> {
        None
    }

    fn as_binary(&self) -> Option<&Binary> {
        Some(self)
    }

    fn into_leaf(self, binary: &impl Fn(Binary) -> T) -> T {
        binary(self)
    }
}

#[derive(Clone)]
enum ChardataTerm<T> {
    Binary(Binary),
    Invalid(T),
}

impl<T: Clone> ChardataEnd<T> for ChardataTerm<T> {
    fn binary(value: Binary) -> Self {
        Self::Binary(value)
    }

    fn invalid(value: T) -> Option<Self> {
        Some(Self::Invalid(value))
    }

    fn as_binary(&self) -> Option<&Binary> {
        match self {
            Self::Binary(value) => Some(value),
            Self::Invalid(_) => None,
        }
    }

    fn into_leaf(self, binary: &impl Fn(Binary) -> T) -> T {
        match self {
            Self::Binary(value) => binary(value),
            Self::Invalid(value) => value,
        }
    }
}

#[derive(Clone)]
enum ChardataTail<T, E = Binary> {
    End(E),
    List(List<ChardataItem<T, E>>, Option<E>),
}

enum ChardataFocus<T, E> {
    Empty,
    Binary(Binary, Option<ChardataTail<T, E>>),
    Integer {
        value: T,
        valid: bool,
        tail: ChardataTail<T, E>,
        pending: Option<ChardataTail<T, E>>,
    },
    Invalid {
        continuation: bool,
        // The remaining input from the invalid item on, with the pending
        // continuation attached, so a later remainder keeps the exact term.
        rest: ChardataTail<T, E>,
    },
}

impl<T: Clone, E: ChardataEnd<T>> ChardataTail<T, E> {
    fn list(items: List<ChardataItem<T, E>>, terminal: Option<E>) -> Self {
        match terminal {
            Some(tail) if items.len() == 0 => Self::End(tail),
            tail => Self::List(items, tail),
        }
    }

    fn binary(value: Binary) -> Self {
        Self::End(E::binary(value))
    }

    fn empty() -> Self {
        Self::List(List::from_array([]), None)
    }

    fn is_nil(&self) -> bool {
        matches!(self, Self::List(items, None) if items.len() == 0)
    }

    fn prepend(
        self,
        items: impl ExactSizeIterator<Item = ChardataItem<T, E>> + DoubleEndedIterator,
    ) -> Self {
        match self {
            Self::End(tail) => Self::list(List::from_values(items), Some(tail)),
            Self::List(tail, terminal) => Self::List(tail.prepend(items), terminal),
        }
    }

    fn item(self, binary: &impl Fn(Binary) -> T) -> ChardataItem<T, E> {
        match self {
            Self::End(tail) => RecursiveItem::Leaf(DeepUnicodeItem::Scalar(tail.into_leaf(binary))),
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
    ) -> ChardataFocus<T, E> {
        loop {
            let (items, terminal) = match self {
                Self::List(items, terminal) => (items, terminal),
                Self::End(end) => {
                    return match end.as_binary() {
                        Some(bytes) => ChardataFocus::Binary(bytes.clone(), pending),
                        None => ChardataFocus::Invalid {
                            continuation: pending.is_some(),
                            rest: Self::End(end).attach(pending, binary),
                        },
                    };
                }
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
                    NestedPointInput::Binary(bytes) => Self::binary(bytes.clone()),
                    // Like a binary, an invalid term becomes the focused end, so a
                    // trailing singleton is unwrapped into the remainder's tail
                    // ([98, :invalid] continues as [98 | :invalid]) as on BEAM.
                    NestedPointInput::Invalid => match E::invalid(value.clone()) {
                        Some(end) => Self::End(end),
                        None => {
                            return ChardataFocus::Invalid {
                                continuation: pending.is_some() || !tail.is_nil(),
                                rest: tail
                                    .prepend(std::iter::once(item.clone()))
                                    .attach(pending, binary),
                            };
                        }
                    },
                },
                RecursiveItem::Branch(branch) => Self::List(branch.clone(), None),
                RecursiveItem::Leaf(DeepUnicodeItem::Improper(list)) => {
                    Self::list(list.0.clone(), Some(list.1.clone()))
                }
                RecursiveItem::Leaf(DeepUnicodeItem::Invalid) => {
                    return ChardataFocus::Invalid {
                        continuation: pending.is_some() || !tail.is_nil(),
                        rest: tail
                            .prepend(std::iter::once(item.clone()))
                            .attach(pending, binary),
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
                    break Self::binary(bytes).attach(next, binary);
                }
                ChardataFocus::Empty => break Self::empty(),
                ChardataFocus::Invalid { rest, .. } => break rest,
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
                        let tail = Self::binary(bytes.byte_slice(width, data.len() - width));
                        return Ok(Some((point, tail.attach(pending, binary))));
                    }
                    if !data.is_empty() {
                        return Err(ChardataFault::Encoding(
                            Self::binary(bytes).attach(pending, binary),
                        ));
                    }
                    let Some(next) = pending else { return Ok(None) };
                    input = next;
                }
                ChardataFocus::Invalid { continuation, .. } => {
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
