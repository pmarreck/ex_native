#[derive(Clone, Copy, PartialEq, Eq)]
enum EtsTermHead<'a> {
    Atom(&'a [u8]),
    Compound(u8, usize),
    Map(usize),
    Scalar(&'a [u8]),
}

impl EtsTermHead<'_> {
    fn children(self) -> usize {
        match self {
            Self::Compound(_, count) => count,
            Self::Map(size) => size * 2,
            _ => 0,
        }
    }
}

fn ets_term_head<'a>(term: &mut &'a [u8]) -> EtsTermHead<'a> {
    let original = *term;
    let tag = key_bytes(term, 1)[0];
    let size = match tag {
        KEY_ATOM => {
            let length = key_length(term);
            return EtsTermHead::Atom(key_bytes(term, length));
        }
        KEY_TUPLE => return EtsTermHead::Compound(tag, key_length(term)),
        KEY_CONS => return EtsTermHead::Compound(tag, 2),
        KEY_MAP => return EtsTermHead::Map(key_length(term)),
        KEY_EXTERNAL_FUNCTION => {
            key_function(term);
            0
        }
        KEY_NIL => 0,
        KEY_INTEGER | KEY_FLOAT => 8,
        KEY_LOCAL_PID | KEY_ACTOR_REFERENCE | KEY_COMPILED_PATTERN_REFERENCE => 16,
        KEY_BIG_INTEGER => {
            key_bytes(term, 1);
            key_length(term)
        }
        KEY_BITS => key_length(term).div_ceil(8),
        _ => unreachable!("encoded ETS term tag"),
    };
    key_bytes(term, size);
    EtsTermHead::Scalar(&original[..original.len() - term.len()])
}

fn strip_first_ets_term<'a>(terms: &mut &'a [u8]) -> &'a [u8] {
    let original = *terms;
    let mut remaining = 1;
    while remaining != 0 {
        remaining -= 1;
        remaining += ets_term_head(terms).children();
    }
    &original[..original.len() - terms.len()]
}

type EtsBindings<'o> = std::collections::BTreeMap<u32, &'o [u8]>;

fn ets_pattern_matches(pattern: &[u8], object: &[u8]) -> bool {
    let mut bindings = std::collections::BTreeMap::new();
    ets_match_term(pattern, object, &mut bindings)
}

fn ets_match_term<'o>(
    mut pattern: &[u8],
    mut object: &'o [u8],
    bindings: &mut EtsBindings<'o>,
) -> bool {
    let mut remaining = 1;
    while remaining != 0 {
        remaining -= 1;
        let expected = ets_term_head(&mut pattern);
        if let EtsTermHead::Atom(name) = expected {
            if name == b"_" {
                strip_first_ets_term(&mut object);
                continue;
            }
            if let Some(index) = ets_variable(name) {
                let term = strip_first_ets_term(&mut object);
                if *bindings.entry(index).or_insert(term) != term {
                    return false;
                }
                continue;
            }
        }
        let actual = ets_term_head(&mut object);
        if let EtsTermHead::Map(required) = expected {
            let EtsTermHead::Map(available) = actual else {
                return false;
            };
            if !ets_map_pattern(&mut pattern, required, &mut object, available, bindings) {
                return false;
            }
            continue;
        }
        if expected != actual {
            return false;
        }
        remaining += expected.children();
    }
    true
}

fn ets_map_pattern<'o>(
    pattern: &mut &[u8],
    required: usize,
    object: &mut &'o [u8],
    available: usize,
    bindings: &mut EtsBindings<'o>,
) -> bool {
    let mut object_left = available;
    for _ in 0..required {
        let key = strip_first_ets_term(pattern);
        let value = strip_first_ets_term(pattern);
        loop {
            if object_left == 0 {
                return false;
            }
            object_left -= 1;
            let other_key = strip_first_ets_term(object);
            let other_value = strip_first_ets_term(object);
            match other_key.cmp(key) {
                std::cmp::Ordering::Less => continue,
                std::cmp::Ordering::Greater => return false,
                std::cmp::Ordering::Equal => {
                    if !ets_match_term(value, other_value, bindings) {
                        return false;
                    }
                    break;
                }
            }
        }
    }
    for _ in 0..object_left * 2 {
        strip_first_ets_term(object);
    }
    true
}

fn ets_pattern_variables(
    mut pattern: &[u8],
    variables: &mut std::collections::BTreeSet<u32>,
) -> Result<(), ()> {
    let mut remaining = 1;
    while remaining != 0 {
        remaining -= 1;
        match ets_term_head(&mut pattern) {
            EtsTermHead::Atom(name) => {
                variables.extend(ets_variable(name));
            }
            EtsTermHead::Map(size) => {
                for _ in 0..size {
                    let key = strip_first_ets_term(&mut pattern);
                    if ets_contains_pattern_variable(key) {
                        return Err(());
                    }
                    let value = strip_first_ets_term(&mut pattern);
                    ets_pattern_variables(value, variables)?;
                }
            }
            head => remaining += head.children(),
        }
    }
    Ok(())
}

fn ets_contains_pattern_variable(mut term: &[u8]) -> bool {
    while !term.is_empty() {
        if let EtsTermHead::Atom(name) = ets_term_head(&mut term)
            && (name == b"_" || ets_variable(name).is_some())
        {
            return true;
        }
    }
    false
}

// ETS key positions and match-spec element/2 both use one-based indexing.
// Walk the encoded tuple in place, including any nested fields before the key.
fn ets_tuple_field(mut bytes: &[u8], position: usize) -> Option<&[u8]> {
    let EtsTermHead::Compound(KEY_TUPLE, arity) = ets_term_head(&mut bytes) else {
        return None;
    };
    if position == 0 || position > arity {
        return None;
    }
    for _ in 1..position {
        strip_first_ets_term(&mut bytes);
    }
    Some(strip_first_ets_term(&mut bytes))
}
