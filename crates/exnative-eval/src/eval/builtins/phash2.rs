//! Portable Erlang term hash (`:erlang.phash2/1,2`), matching OTP ERTS outputs.

use crate::{Evaluated, Value, unsupported};

const HASH_GOLDEN_RATIO: u32 = 0x9e37_79b9;
const DEFAULT_RANGE: u64 = 1 << 27;
const MAX_RANGE: u64 = 1 << 32;

pub(super) fn phash2(term: &Value, range: Option<&Value>) -> Evaluated<Value> {
    let limit = match range {
        None => DEFAULT_RANGE,
        Some(value) => {
            let Some(big) = value.as_big() else {
                return unsupported(":erlang.phash2/2 with a non-integer range");
            };
            let Some(n) = big.to_i64() else {
                return unsupported(":erlang.phash2/2 range out of bounds");
            };
            let Ok(u) = u64::try_from(n) else {
                return unsupported(":erlang.phash2/2 with non-positive range");
            };
            if u == 0 || u > MAX_RANGE {
                return unsupported(":erlang.phash2/2 range outside 1..=2^32");
            }
            u
        }
    };
    let hash = hash_value(term, 0)?;
    Ok(Value::Int((u64::from(hash) % limit) as i64))
}

fn mix(mut a: u32, mut b: u32, mut c: u32) -> [u32; 3] {
    for (r1, l2, r3) in [(13, 8, 13), (12, 16, 5), (3, 10, 15)] {
        a = a.wrapping_sub(b).wrapping_sub(c) ^ (c >> r1);
        b = b.wrapping_sub(c).wrapping_sub(a) ^ (a << l2);
        c = c.wrapping_sub(a).wrapping_sub(b) ^ (b >> r3);
    }
    [a, b, c]
}

fn hash_words(hash: u32, seed: u32, first: u32, second: u32) -> u32 {
    let salt = HASH_GOLDEN_RATIO.wrapping_mul(seed);
    mix(salt.wrapping_add(first), salt.wrapping_add(second), hash)[2]
}

fn hash_int(hash: u32, number: i64) -> u32 {
    if (-(1 << 27)..(1 << 27)).contains(&number) {
        let hash = if number < 0 {
            hash_words(hash, 1, number.unsigned_abs() as u32, 0)
        } else {
            hash
        };
        return hash_words(hash, 1, number as u32, 0);
    }
    hash_magnitude(
        hash,
        number.is_negative(),
        &number.unsigned_abs().to_le_bytes(),
    )
}

fn hash_magnitude(mut hash: u32, negative: bool, magnitude: &[u8]) -> u32 {
    let seed = if negative { 10 } else { 11 };
    for chunk in magnitude.chunks(8) {
        let mut word = [0; 8];
        word[..chunk.len()].copy_from_slice(chunk);
        let word = u64::from_le_bytes(word);
        hash = hash_words(hash, seed, word as u32, (word >> 32) as u32);
    }
    hash
}

fn hash_atom_name(name: &str) -> u32 {
    let mut hash = 0u32;
    for scalar in name.chars() {
        let mut encoded = [0; 4];
        let bytes = if let Ok(byte) = u8::try_from(scalar as u32) {
            encoded[0] = byte;
            &encoded[..1]
        } else {
            scalar.encode_utf8(&mut encoded).as_bytes()
        };
        for &byte in bytes {
            let next = (hash << 4).wrapping_add(u32::from(byte));
            let high = next & 0xf000_0000;
            hash = (next ^ (high >> 24)) & !high;
        }
    }
    hash
}

fn hash_bytes(hash: u32, bytes: &[u8]) -> u32 {
    let length = bytes.len() as u32;
    let mut state = [
        HASH_GOLDEN_RATIO,
        HASH_GOLDEN_RATIO,
        hash.wrapping_add(HASH_GOLDEN_RATIO.wrapping_mul(13)),
    ];
    let (chunks, remaining) = bytes.as_chunks::<12>();
    for chunk in chunks {
        for (slot, word) in state.iter_mut().zip(chunk.as_chunks::<4>().0) {
            *slot = slot.wrapping_add(u32::from_le_bytes(*word));
        }
        state = mix(state[0], state[1], state[2]);
    }
    let mut tail = [0; 12];
    tail[..remaining.len()].copy_from_slice(remaining);
    let first = u32::from_le_bytes(tail[..4].try_into().unwrap());
    let second = u32::from_le_bytes(tail[4..8].try_into().unwrap());
    let third = u32::from_le_bytes([0, tail[8], tail[9], tail[10]]);
    mix(
        state[0].wrapping_add(first),
        state[1].wrapping_add(second),
        state[2].wrapping_add(length).wrapping_add(third),
    )[2]
}

fn hash_value(term: &Value, hash: u32) -> Evaluated<u32> {
    match term {
        Value::Int(n) => Ok(hash_int(hash, *n)),
        Value::Big(big) => {
            if let Some(n) = big.to_i64() {
                Ok(hash_int(hash, n))
            } else {
                let (negative, bytes) = big.to_le_bytes();
                Ok(hash_magnitude(hash, negative, &bytes))
            }
        }
        Value::Float(f) => {
            let mut bits = f.to_bits();
            if bits << 1 == 0 {
                bits = 0;
            }
            Ok(hash_words(hash, 12, (bits >> 32) as u32, bits as u32))
        }
        Value::Atom(name) => {
            let atom_hash = hash_atom_name(name);
            Ok(if hash == 0 {
                atom_hash
            } else {
                hash_words(hash, 3, atom_hash, 0)
            })
        }
        Value::Binary(bytes) => {
            if bytes.is_empty() {
                Ok(hash.wrapping_add(HASH_GOLDEN_RATIO.wrapping_mul(13)))
            } else {
                Ok(hash_bytes(hash, bytes))
            }
        }
        Value::Tuple(items) => {
            let mut h = hash_words(hash, 9, items.len() as u32, 0);
            for item in items {
                h = hash_value(item, h)?;
            }
            Ok(h)
        }
        Value::List { items, tail } => {
            let mut h = hash;
            let mut idx = 0;
            while idx < items.len() {
                let mut packed = 0u32;
                let mut count = 0;
                while idx < items.len() {
                    let byte = match &items[idx] {
                        Value::Int(n) => u8::try_from(*n).ok(),
                        _ => None,
                    };
                    let Some(byte) = byte else { break };
                    packed = (packed << 8) | u32::from(byte);
                    count += 1;
                    idx += 1;
                    if count == 4 {
                        h = hash_words(h, 4, packed, 0);
                        packed = 0;
                        count = 0;
                    }
                }
                if count != 0 {
                    h = hash_words(h, 4, packed, 0);
                }
                if idx < items.len() {
                    h = hash_value(&items[idx], h)?;
                    idx += 1;
                }
            }
            match tail {
                None => Ok(hash_words(h, 2, 2, 0)),
                Some(rest) => hash_value(rest, h),
            }
        }
        Value::Map(entries) => {
            let outer = hash_words(hash, 16, entries.len() as u32, 0);
            if entries.is_empty() {
                return Ok(outer);
            }
            let mut combined = 0u32;
            for (k, v) in entries {
                let kh = hash_value(k, 0)?;
                let vh = hash_value(v, kh)?;
                combined ^= vh;
            }
            Ok(hash_words(outer, 19, combined, 0))
        }
        _ => unsupported(":erlang.phash2 on a function or unsupported value"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_erts_phash2_oracle_vectors() {
        let cases = [
            (Value::atom("ok"), 1883, 883),
            (
                Value::tuple(vec![
                    Value::list(vec![Value::atom("version")]),
                    Value::list(vec![Value::atom("version"), Value::atom("inserted_at")]),
                ]),
                22_619_608,
                792,
            ),
            (Value::Binary(b"hello".to_vec()), 47_480_723, 459),
            (
                Value::list(vec![Value::Int(1), Value::Int(2), Value::Int(3)]),
                25_788_620,
                188,
            ),
            (
                Value::map(vec![
                    (Value::atom("a"), Value::Int(1)),
                    (Value::atom("b"), Value::Binary(b"two".to_vec())),
                ]),
                70_098_867,
                699,
            ),
            (Value::Int(-5), 115_015_680, 864),
        ];
        for (term, expected_default, expected_mod) in cases {
            assert!(matches!(phash2(&term, None), Ok(Value::Int(v)) if v == expected_default));
            assert!(
                matches!(phash2(&term, Some(&Value::Int(1000))), Ok(Value::Int(v)) if v == expected_mod)
            );
        }
    }
}
