//! The order of encoded keys, against the comparison that ordered ETS tables use, and
//! against the order of classes in Erlang.
#![expect(
    dead_code,
    reason = "generated programs use all of these templates; this only tests the order"
)]

use super::typed_map::Map as NativeMap;
use std::cmp::Ordering;

include!("../runtime/map_key.rs");
include!("../runtime/ets_variable.rs");
include!("../runtime/ets_pattern.rs");
include!("../runtime/ets_term_order.rs");

impl super::typed_map::TermOrder for EncodedKey {
    fn term_cmp(&self, other: &Self) -> Ordering {
        self.term_cmp(other)
    }
}

// Only for comparisons that are not exact
fn compare_small_float(_integer: i64, _float: f64) -> Ordering {
    unreachable!("exact order")
}
fn ets_compare_wide_float(_negative: bool, _magnitude: &[u8], _float: f64) -> Ordering {
    unreachable!("exact order")
}

struct Random(u64);

impl Random {
    fn below(&mut self, limit: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % limit
    }
}

// Few different values, so that many terms are equal in a long part of them.
fn append(random: &mut Random, depth: u64, term: &mut KeyEncoding) {
    match random.below(if depth == 0 { 10 } else { 14 }) {
        0 | 1 => term.encode_integer(random.below(5) as i64 - 2),
        2 => term.encode_big_integer(
            random.below(2) == 0,
            &[1, 0, 0, 0, 0, 0, 0, 0, random.below(3) as u8 + 1],
        ),
        3 => term.float([-1.0_f64, -0.0, 0.0, 1.0, 1.5][random.below(5) as usize].to_bits()),
        4 => term.atom(["a", "ab", "b", ""][random.below(4) as usize]),
        5 => term.external_function(
            ["m", "n"][random.below(2) as usize],
            ["f", "g"][random.below(2) as usize],
            random.below(2) as usize,
        ),
        6 => term.local_pid(1, random.below(3)),
        7 => term.actor_reference([1, random.below(3)]),
        8 => {
            let length = random.below(20) as usize;
            term.bits(
                length,
                (0..length.div_ceil(8)).map(|at| if at == length / 8 { 0x80 } else { 7 }),
            );
        }
        9 => term.nil(),
        10 => {
            let arity = random.below(3);
            term.tuple(arity as usize);
            (0..arity).for_each(|_| append(random, depth - 1, term));
        }
        11 | 12 => {
            for _ in 0..random.below(3) {
                term.encode_cons();
                append(random, depth - 1, term);
            }
            term.nil();
        }
        _ => {
            let mut entries = std::collections::BTreeMap::new();
            for _ in 0..random.below(3) {
                let (mut key, mut value) = (KeyEncoding::default(), KeyEncoding::default());
                append(random, depth - 1, &mut key);
                append(random, depth - 1, &mut value);
                entries.insert(key.0, value.0);
            }
            term.encode_map(entries.into_iter().collect());
        }
    }
}

fn term(random: &mut Random) -> EncodedKey {
    let mut term = KeyEncoding::default();
    append(random, 3, &mut term);
    EncodedKey(term.0)
}

#[test]
fn encoded_keys_have_the_order_of_ets() {
    let mut random = Random(1);
    let terms: Vec<_> = (0..700).map(|_| term(&mut random)).collect();
    let mut seen = [0; 3];
    for left in &terms {
        for right in &terms {
            let order = left.term_cmp(right);
            assert_eq!(order, ets_term_cmp(&left.0, &right.0, true));
            assert_eq!(order.is_eq(), left == right);
            seen[(order as i8 + 1) as usize] += 1;
        }
    }
    assert!(seen.iter().all(|&count| count > 1_000), "{seen:?}");
}

fn encoded(make: impl FnOnce(&mut KeyEncoding)) -> EncodedKey {
    let mut term = KeyEncoding::default();
    make(&mut term);
    EncodedKey(term.0)
}

#[test]
fn classes_have_the_order_of_erlang() {
    let one = || encoded(|term| term.encode_integer(1)).0;
    let ascending = [
        encoded(|term| term.encode_big_integer(true, &[0, 0, 0, 0, 0, 0, 0, 0, 1])),
        encoded(|term| term.encode_integer(1)),
        encoded(|term| term.encode_big_integer(false, &[0, 0, 0, 0, 0, 0, 0, 0, 1])),
        encoded(|term| term.float((-1.0_f64).to_bits())),
        encoded(|term| term.float(1.0_f64.to_bits())),
        encoded(|term| term.atom("a")),
        encoded(|term| term.actor_reference([1, 1])),
        encoded(|term| term.external_function("m", "f", 1)),
        encoded(|term| term.local_pid(1, 1)),
        encoded(|term| term.tuple(0)),
        encoded(|term| term.encode_map(Vec::new())),
        encoded(|term| term.encode_map(vec![(one(), one())])),
        encoded(|term| term.nil()),
        encoded(|term| {
            term.encode_cons();
            term.encode_integer(1);
            term.nil();
        }),
        encoded(|term| term.bits(0, [])),
        encoded(|term| term.bits(8, [1])),
    ];
    for (at, left) in ascending.iter().enumerate() {
        for (other, right) in ascending.iter().enumerate() {
            assert_eq!(left.term_cmp(right), at.cmp(&other), "{at} and {other}");
        }
    }
}
