use std::borrow::Cow as EtsValueBytes;
type EtsVariables = std::collections::BTreeSet<u32>;

const ETS_INVALID_SPEC: RuntimeError =
    RuntimeError::BifArgument("  * 2nd argument: not a valid match specification\n");

struct EtsMatchSpec<'s>(Vec<EtsMatchClause<'s>>);

struct EtsMatchClause<'s> {
    head: &'s [u8],
    guards: Vec<EtsMatchExpr<'s>>,
    result: EtsMatchExpr<'s>,
}

enum EtsMatchExpr<'s> {
    Literal(&'s [u8]),
    Variable(u32),
    Object,
    Bindings,
    Tuple(Vec<Self>),
    Cons(Box<(Self, Self)>),
    Map(Vec<(Self, Self)>),
    Call(EtsMatchFunction, Vec<Self>),
}

#[derive(Clone, Copy)]
enum EtsMatchFunction {
    TypeTest(u8),
    IsInteger,
    IsNumber,
    IsBitstring,
    IsBinary,
    IsReference,
    IsFunctionArity,
    IsBoolean,
    AlwaysFalse,
    Element,
    Head,
    Tail,
    MapGet,
    MapHasKey,
    And,
    Or,
    AndAlso,
    OrElse,
    Not,
    Xor,
    Exact(bool),
    Compare {
        less: bool,
        equal: bool,
        greater: bool,
    },
}

impl<'s> EtsMatchSpec<'s> {
    fn parse(encoding: &'s [u8]) -> Result<Self, RuntimeError> {
        let clauses = ets_spec_list(encoding)?
            .into_iter()
            .map(|clause| {
                let [head, guards, body] = ets_spec_tuple(clause)?
                    .try_into()
                    .map_err(|_| ETS_INVALID_SPEC)?;
                let mut variables = EtsVariables::new();
                ets_pattern_variables(head, &mut variables).map_err(|()| ETS_INVALID_SPEC)?;
                let parse = |term| EtsMatchExpr::parse(term, &variables);
                let guards = ets_spec_list(guards)?
                    .into_iter()
                    .map(parse)
                    .collect::<Result<Vec<_>, _>>()?;
                let mut body = ets_spec_list(body)?
                    .into_iter()
                    .map(parse)
                    .collect::<Result<Vec<_>, _>>()?;
                let result = body.pop().ok_or(ETS_INVALID_SPEC)?;
                Ok(EtsMatchClause {
                    head,
                    guards,
                    result,
                })
            })
            .collect::<Result<Vec<_>, RuntimeError>>()?;
        Ok(Self(clauses))
    }

    fn evaluate<'a>(&'a self, object: &'a [u8]) -> Option<EtsValueBytes<'a, [u8]>> {
        for clause in &self.0 {
            let mut bindings = EtsBindings::new();
            if ets_match_term(clause.head, object, &mut bindings)
                && clause.guards.iter().all(|guard| {
                    guard
                        .evaluate::<false>(object, &bindings)
                        .is_some_and(|term| ets_atom_name(&term) == Some(b"true"))
                })
            {
                return clause.result.evaluate::<true>(object, &bindings);
            }
        }
        None
    }

    fn qualifies(&self, object: &[u8]) -> bool {
        self.evaluate(object)
            .is_some_and(|term| ets_atom_name(&term) == Some(b"true"))
    }

    fn returning_objects(self) -> Result<Self, RuntimeError> {
        if self
            .0
            .iter()
            .all(|clause| matches!(clause.result, EtsMatchExpr::Object))
        {
            Ok(self)
        } else {
            Err(RuntimeError::UnsupportedEtsMatchExpression)
        }
    }
}

impl<'s> EtsMatchExpr<'s> {
    fn parse(term: &'s [u8], variables: &EtsVariables) -> Result<Self, RuntimeError> {
        let mut tail = term;
        let parsed = match ets_term_head(&mut tail) {
            EtsTermHead::Atom(b"$_") => Self::Object,
            EtsTermHead::Atom(b"$$") => Self::Bindings,
            EtsTermHead::Atom(name) => match ets_variable(name) {
                Some(index) if variables.contains(&index) => Self::Variable(index),
                Some(_) => return Err(ETS_INVALID_SPEC),
                None => Self::Literal(term),
            },
            EtsTermHead::Compound(KEY_TUPLE, size) => {
                let args = ets_term_items(&mut tail, size);
                match args.as_slice() {
                    [inner] if inner[0] == KEY_TUPLE => Self::Tuple(
                        ets_spec_tuple(inner)?
                            .into_iter()
                            .map(|item| Self::parse(item, variables))
                            .collect::<Result<_, _>>()?,
                    ),
                    [name, constant] if ets_atom_name(name) == Some(b"const") => {
                        Self::Literal(constant)
                    }
                    [name, args @ ..] => {
                        let name = ets_atom_name(name).ok_or(ETS_INVALID_SPEC)?;
                        let function = EtsMatchFunction::parse(name, args.len())?;
                        let args = args
                            .iter()
                            .map(|arg| Self::parse(arg, variables))
                            .collect::<Result<_, _>>()?;
                        Self::Call(function, args)
                    }
                    [] => return Err(ETS_INVALID_SPEC),
                }
            }
            EtsTermHead::Compound(KEY_CONS, 2) => {
                let head = strip_first_ets_term(&mut tail);
                Self::Cons(Box::new((
                    Self::parse(head, variables)?,
                    Self::parse(tail, variables)?,
                )))
            }
            EtsTermHead::Map(size) => Self::Map(
                (0..size)
                    .map(|_| {
                        let key = strip_first_ets_term(&mut tail);
                        let item = strip_first_ets_term(&mut tail);
                        Ok((Self::parse(key, variables)?, Self::parse(item, variables)?))
                    })
                    .collect::<Result<_, RuntimeError>>()?,
            ),
            _ => Self::Literal(term),
        };
        Ok(parsed)
    }

    fn evaluate<'a, const BODY: bool>(
        &'a self,
        object: &'a [u8],
        bindings: &EtsBindings<'a>,
    ) -> Option<EtsValueBytes<'a, [u8]>> {
        let eval = |expr: &'a Self| expr.evaluate::<BODY>(object, bindings);
        let mut encoding = KeyEncoding::default();
        match self {
            Self::Literal(term) => return Some(EtsValueBytes::Borrowed(term)),
            Self::Object => return Some(EtsValueBytes::Borrowed(object)),
            Self::Variable(name) => return Some(EtsValueBytes::Borrowed(bindings[name])),
            Self::Bindings => {
                for value in bindings.values() {
                    encoding.encode_cons();
                    encoding.0.extend_from_slice(value);
                }
                encoding.nil();
            }
            Self::Tuple(fields) => {
                encoding.tuple(fields.len());
                for field in fields {
                    encoding.0.extend_from_slice(&eval(field)?);
                }
            }
            Self::Cons(pair) => {
                encoding.encode_cons();
                encoding.0.extend_from_slice(&eval(&pair.0)?);
                encoding.0.extend_from_slice(&eval(&pair.1)?);
            }
            Self::Map(fields) => {
                // Evaluate entries in the term's iteration order. A later
                // expression can resolve to the same key as an earlier one.
                let mut entries = std::collections::BTreeMap::new();
                for (key, value) in fields {
                    entries.insert(eval(key)?.into_owned(), eval(value)?.into_owned());
                }
                encoding.encode_map(entries.into_iter().collect());
            }
            Self::Call(function, args) => {
                // A failed guard rejects the row. A failed body operation
                // yields EXIT in place, even inside another expression.
                return function.evaluate(args, eval).or_else(|| BODY.then(|| ets_result_atom("EXIT")));
            }
        }
        Some(EtsValueBytes::Owned(encoding.0))
    }
}

impl EtsMatchFunction {
    fn parse(name: &[u8], arity: usize) -> Result<Self, RuntimeError> {
        use EtsMatchFunction::*;
        let function = match (name, arity) {
            (b"is_atom", 1) => TypeTest(KEY_ATOM),
            (b"is_float", 1) => TypeTest(KEY_FLOAT),
            (b"is_integer", 1) => IsInteger,
            (b"is_number", 1) => IsNumber,
            (b"is_bitstring", 1) => IsBitstring,
            (b"is_binary", 1) => IsBinary,
            (b"is_reference", 1) => IsReference,
            (b"is_boolean", 1) => IsBoolean,
            (b"is_pid", 1) => TypeTest(KEY_LOCAL_PID),
            (b"is_tuple", 1) => TypeTest(KEY_TUPLE),
            (b"is_map", 1) => TypeTest(KEY_MAP),
            (b"is_port", 1) => AlwaysFalse,
            (b"is_function", 1) => TypeTest(KEY_EXTERNAL_FUNCTION),
            (b"is_function", 2) => IsFunctionArity,
            (b"is_list", 1) => TypeTest(KEY_CONS),
            (b"element", 2) => Element,
            (b"hd", 1) => Head,
            (b"tl", 1) => Tail,
            (b"map_get", 2) => MapGet,
            (b"is_map_key", 2) => MapHasKey,
            (b"and", 1..) => And,
            (b"or", 1..) => Or,
            (b"andalso", 1..) => AndAlso,
            (b"orelse", 1..) => OrElse,
            (b"not", 1) => Not,
            (b"xor", 2) => Xor,
            (b"=:=", 2) => Exact(true),
            (b"=/=", 2) => Exact(false),
            (b"==", 2) => Compare {
                less: false,
                equal: true,
                greater: false,
            },
            (b"/=", 2) => Compare {
                less: true,
                equal: false,
                greater: true,
            },
            (b"<", 2) => Compare {
                less: true,
                equal: false,
                greater: false,
            },
            (b"=<", 2) => Compare {
                less: true,
                equal: true,
                greater: false,
            },
            (b">", 2) => Compare {
                less: false,
                equal: false,
                greater: true,
            },
            (b">=", 2) => Compare {
                less: false,
                equal: true,
                greater: true,
            },
            (
                b"abs" | b"length" | b"map_size" | b"float" | b"round" | b"floor" | b"ceil"
                | b"size" | b"bit_size" | b"byte_size" | b"tuple_size" | b"trunc" | b"bnot",
                1,
            )
            | (b"node", 0..=1)
            | (b"+" | b"-", 1..=2)
            | (
                b"max" | b"min" | b"*" | b"div" | b"rem" | b"band" | b"bor" | b"bxor" | b"bsl"
                | b"bsr" | b"binary_part",
                2,
            )
            | (b"binary_part" | b"is_record", 3)
            | (b"self", 0) => return Err(RuntimeError::UnsupportedEtsMatchExpression),
            _ => return Err(ETS_INVALID_SPEC),
        };
        Ok(function)
    }

    fn evaluate<'a, 's: 'a>(
        self,
        args: &'a [EtsMatchExpr<'s>],
        eval: impl Fn(&'a EtsMatchExpr<'s>) -> Option<EtsValueBytes<'a, [u8]>>,
    ) -> Option<EtsValueBytes<'a, [u8]>> {
        use EtsMatchFunction::*;
        let first = || eval(&args[0]);
        let second = || eval(&args[1]);
        let truth = |value: &[u8]| match ets_atom_name(value) {
            Some(b"true") => Some(true),
            Some(b"false") => Some(false),
            _ => None,
        };
        let boolean = match self {
            TypeTest(KEY_CONS) => matches!(first()?[0], KEY_CONS | KEY_NIL),
            TypeTest(tag) => first()?[0] == tag,
            IsInteger => matches!(first()?[0], KEY_INTEGER | KEY_BIG_INTEGER),
            IsNumber => matches!(first()?[0], KEY_INTEGER | KEY_BIG_INTEGER | KEY_FLOAT),
            IsBitstring => first()?[0] == KEY_BITS,
            IsBinary => {
                let value = first()?;
                value[0] == KEY_BITS && key_length(&mut &value[1..]) % 8 == 0
            }
            IsReference => matches!(
                first()?[0],
                KEY_ACTOR_REFERENCE | KEY_COMPILED_PATTERN_REFERENCE
            ),
            IsFunctionArity => {
                let value = first()?;
                let arity = second()?;
                let matches = match arity[0] {
                    KEY_INTEGER => {
                        let n = usize::try_from(ets_small_int(&mut &arity[1..])).ok()?;
                        value[0] == KEY_EXTERNAL_FUNCTION && key_function(&mut &value[1..]).2 == n
                    }
                    KEY_BIG_INTEGER if arity[1] == 0 => false,
                    _ => return None,
                };
                matches
            }
            IsBoolean => matches!(ets_atom_name(&first()?), Some(b"true" | b"false")),
            AlwaysFalse => {
                first()?;
                false
            }
            Exact(equal) => (first()? == second()?) == equal,
            Compare {
                less,
                equal,
                greater,
            } => match ets_term_cmp(&first()?, &second()?, false) {
                EtsOrder::Less => less,
                EtsOrder::Equal => equal,
                EtsOrder::Greater => greater,
            },
            And | AndAlso | Or | OrElse => {
                let and = matches!(self, And | AndAlso);
                let short_circuit = matches!(self, AndAlso | OrElse);
                let mut result = and;
                for (index, arg) in args.iter().enumerate() {
                    // Only operands that control evaluation must be booleans.
                    if short_circuit && index + 1 == args.len() {
                        return eval(arg);
                    }
                    let value = truth(&eval(arg)?)?;
                    result = if and {
                        result && value
                    } else {
                        result || value
                    };
                    if short_circuit && result != and {
                        break;
                    }
                }
                result
            }
            Not => !truth(&first()?)?,
            Xor => truth(&first()?)? ^ truth(&second()?)?,
            Element => {
                let position = first()?;
                if position[0] != KEY_INTEGER {
                    return None;
                }
                let position = usize::try_from(ets_small_int(&mut &position[1..])).ok()?;
                let tuple = second()?;
                return Some(ets_value_part(&tuple, ets_tuple_field(&tuple, position)?));
            }
            Head | Tail => {
                let list = first()?;
                if list[0] != KEY_CONS {
                    return None;
                }
                let mut items = &list[1..];
                let head = strip_first_ets_term(&mut items);
                return Some(ets_value_part(
                    &list,
                    if matches!(self, Head) { head } else { items },
                ));
            }
            MapGet | MapHasKey => {
                let key = first()?;
                let map = second()?;
                let mut items = map.as_ref();
                let EtsTermHead::Map(size) = ets_term_head(&mut items) else {
                    return None;
                };
                let value = (0..size).find_map(|_| {
                    let found = strip_first_ets_term(&mut items);
                    let value = strip_first_ets_term(&mut items);
                    (found == key.as_ref()).then_some(value)
                });
                if matches!(self, MapGet) {
                    return value.map(|value| ets_value_part(&map, value));
                }
                value.is_some()
            }
        };
        Some(ets_result_atom(if boolean { "true" } else { "false" }))
    }
}

fn ets_value_part<'a>(encoding: &EtsValueBytes<'a, [u8]>, part: &[u8]) -> EtsValueBytes<'a, [u8]> {
    match encoding {
        EtsValueBytes::Borrowed(bytes) => {
            let offset = part.as_ptr() as usize - bytes.as_ptr() as usize;
            EtsValueBytes::Borrowed(&bytes[offset..][..part.len()])
        }
        EtsValueBytes::Owned(_) => EtsValueBytes::Owned(part.to_vec()),
    }
}

fn ets_atom_name(mut bytes: &[u8]) -> Option<&[u8]> {
    match ets_term_head(&mut bytes) {
        EtsTermHead::Atom(name) => Some(name),
        _ => None,
    }
}

fn ets_result_atom(name: &str) -> EtsValueBytes<'static, [u8]> {
    let mut encoding = KeyEncoding::default();
    encoding.atom(name);
    EtsValueBytes::Owned(encoding.0)
}

fn ets_term_items<'a>(bytes: &mut &'a [u8], count: usize) -> Vec<&'a [u8]> {
    (0..count).map(|_| strip_first_ets_term(bytes)).collect()
}

fn ets_spec_tuple(mut bytes: &[u8]) -> Result<Vec<&[u8]>, RuntimeError> {
    match ets_term_head(&mut bytes) {
        EtsTermHead::Compound(KEY_TUPLE, size) => Ok(ets_term_items(&mut bytes, size)),
        _ => Err(ETS_INVALID_SPEC),
    }
}

fn ets_spec_list(mut bytes: &[u8]) -> Result<Vec<&[u8]>, RuntimeError> {
    let mut terms = Vec::new();
    while bytes[0] == KEY_CONS {
        bytes = &bytes[1..];
        terms.push(strip_first_ets_term(&mut bytes));
    }
    if bytes[0] == KEY_NIL {
        Ok(terms)
    } else {
        Err(ETS_INVALID_SPEC)
    }
}
