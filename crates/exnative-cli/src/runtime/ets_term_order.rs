use std::cmp::Ordering as EtsOrder;

fn ets_term_rank(tag: u8, exact: bool) -> u8 {
    match tag {
        KEY_INTEGER | KEY_BIG_INTEGER => 0,
        KEY_FLOAT if exact => 1,
        KEY_FLOAT => 0,
        KEY_ATOM => 2,
        KEY_ACTOR_REFERENCE | KEY_COMPILED_PATTERN_REFERENCE => 3,
        KEY_EXTERNAL_FUNCTION => 4,
        KEY_LOCAL_PID => 5,
        KEY_TUPLE => 6,
        KEY_MAP => 7,
        KEY_NIL => 8,
        KEY_CONS => 9,
        KEY_BITS => 10,
        _ => unreachable!("encoded ETS term tag"),
    }
}

fn ets_term_cmp(mut left: &[u8], mut right: &[u8], exact: bool) -> EtsOrder {
    let mut remaining = 1;
    while remaining != 0 {
        remaining -= 1;
        let a = key_bytes(&mut left, 1)[0];
        let b = key_bytes(&mut right, 1)[0];
        let rank = ets_term_rank(a, exact).cmp(&ets_term_rank(b, exact));
        if rank.is_ne() {
            return rank;
        }
        let order = match (a, b) {
            (KEY_INTEGER, KEY_INTEGER) => ets_small_int(&mut left).cmp(&ets_small_int(&mut right)),
            (KEY_BIG_INTEGER, KEY_BIG_INTEGER) => big_key_order(&mut left, &mut right),
            (KEY_BIG_INTEGER, KEY_INTEGER) => wide_key_order(left),
            (KEY_INTEGER, KEY_BIG_INTEGER) => wide_key_order(right).reverse(),
            (KEY_FLOAT, KEY_FLOAT) => {
                let a = ets_float(&mut left);
                let b = ets_float(&mut right);
                if exact {
                    a.total_cmp(&b)
                } else {
                    a.partial_cmp(&b).expect("finite float")
                }
            }
            (KEY_INTEGER, KEY_FLOAT) => {
                compare_small_float(ets_small_int(&mut left), ets_float(&mut right))
            }
            (KEY_FLOAT, KEY_INTEGER) => {
                compare_small_float(ets_small_int(&mut right), ets_float(&mut left)).reverse()
            }
            (KEY_BIG_INTEGER, KEY_FLOAT) => ets_wide_float(&mut left, &mut right),
            (KEY_FLOAT, KEY_BIG_INTEGER) => ets_wide_float(&mut right, &mut left).reverse(),
            (KEY_ATOM, KEY_ATOM) => {
                let a_len = key_length(&mut left);
                let b_len = key_length(&mut right);
                key_bytes(&mut left, a_len).cmp(key_bytes(&mut right, b_len))
            }
            (KEY_EXTERNAL_FUNCTION, KEY_EXTERNAL_FUNCTION) => {
                key_function(&mut left).cmp(&key_function(&mut right))
            }
            (KEY_BITS, KEY_BITS) => {
                let a_len = key_length(&mut left);
                let b_len = key_length(&mut right);
                key_bytes(&mut left, a_len.div_ceil(8))
                    .cmp(key_bytes(&mut right, b_len.div_ceil(8)))
                    .then(a_len.cmp(&b_len))
            }
            (KEY_TUPLE, KEY_TUPLE) => {
                let arity = key_length(&mut left);
                let other_arity = key_length(&mut right);
                remaining += arity;
                arity.cmp(&other_arity)
            }
            (KEY_MAP, KEY_MAP) => {
                let a_size = key_length(&mut left);
                let b_size = key_length(&mut right);
                a_size
                    .cmp(&b_size)
                    .then_with(|| ets_compare_maps(&mut left, &mut right, a_size, exact))
            }
            (KEY_CONS, KEY_CONS) => {
                remaining += 2;
                EtsOrder::Equal
            }
            (KEY_NIL, KEY_NIL) => EtsOrder::Equal,
            (KEY_LOCAL_PID, KEY_LOCAL_PID)
            | (KEY_ACTOR_REFERENCE, KEY_ACTOR_REFERENCE)
            | (KEY_COMPILED_PATTERN_REFERENCE, KEY_COMPILED_PATTERN_REFERENCE) => {
                ets_identity(&mut left).cmp(&ets_identity(&mut right))
            }
            (KEY_ACTOR_REFERENCE, KEY_COMPILED_PATTERN_REFERENCE)
            | (KEY_COMPILED_PATTERN_REFERENCE, KEY_ACTOR_REFERENCE) => a.cmp(&b),
            _ => unreachable!("equal rank of encoded ETS terms"),
        };
        if order.is_ne() {
            return order;
        }
    }
    EtsOrder::Equal
}

fn ets_small_int(bytes: &mut &[u8]) -> i64 {
    i64::from_le_bytes(key_word(bytes))
}

fn ets_float(bytes: &mut &[u8]) -> f64 {
    f64::from_bits(u64::from_le_bytes(key_word(bytes)))
}

fn ets_identity(bytes: &mut &[u8]) -> [u64; 2] {
    [
        u64::from_le_bytes(key_word(bytes)),
        u64::from_le_bytes(key_word(bytes)),
    ]
}

fn ets_wide_float(integer: &mut &[u8], float: &mut &[u8]) -> EtsOrder {
    let negative = key_bytes(integer, 1)[0] != 0;
    let length = key_length(integer);
    ets_compare_wide_float(negative, key_bytes(integer, length), ets_float(float))
}

fn ets_compare_maps(left: &mut &[u8], right: &mut &[u8], size: usize, exact: bool) -> EtsOrder {
    fn entries<'a>(map: &mut &'a [u8], size: usize) -> Vec<(&'a [u8], &'a [u8])> {
        let mut entries: Vec<_> = (0..size)
            .map(|_| (strip_first_ets_term(map), strip_first_ets_term(map)))
            .collect();
        entries.sort_unstable_by(|(a, _), (b, _)| ets_term_cmp(a, b, true));
        entries
    }
    let left = entries(left, size);
    let right = entries(right, size);
    left.iter()
        .zip(&right)
        .map(|((a, _), (b, _))| ets_term_cmp(a, b, true))
        .chain(
            left.iter()
                .zip(&right)
                .map(|((_, a), (_, b))| ets_term_cmp(a, b, exact)),
        )
        .find(|result| result.is_ne())
        .unwrap_or(EtsOrder::Equal)
}
