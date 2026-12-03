// The byte mixer is Bob Jenkins' public-domain lookup2 hash. The per-term
// seeds and composition below are verified against pinned ERTS outputs.
const HASH_GOLDEN_RATIO: u32 = 0x9e37_79b9;

fn mix_hash_words(mut first: u32, mut second: u32, mut third: u32) -> [u32; 3] {
    for (right_first, left_second, right_third) in [(13, 8, 13), (12, 16, 5), (3, 10, 15)] {
        first = first.wrapping_sub(second).wrapping_sub(third) ^ (third >> right_first);
        second = second.wrapping_sub(third).wrapping_sub(first) ^ (first << left_second);
        third = third.wrapping_sub(first).wrapping_sub(second) ^ (second >> right_third);
    }
    [first, second, third]
}

fn hash_term_words(hash: u32, seed: u32, first: u32, second: u32) -> u32 {
    let salt = HASH_GOLDEN_RATIO.wrapping_mul(seed);
    mix_hash_words(salt.wrapping_add(first), salt.wrapping_add(second), hash)[2]
}

fn hash_term_integer(hash: u32, number: i64) -> u32 {
    if (-(1 << 27)..(1 << 27)).contains(&number) {
        let hash = if number < 0 {
            hash_term_words(hash, 1, number.unsigned_abs() as u32, 0)
        } else {
            hash
        };
        return hash_term_words(hash, 1, number as u32, 0);
    }
    hash_term_magnitude(hash, number.is_negative(), &number.unsigned_abs().to_le_bytes())
}

fn hash_term_magnitude(mut hash: u32, negative: bool, magnitude: &[u8]) -> u32 {
    let seed = if negative { 10 } else { 11 };
    for chunk in magnitude.chunks(8) {
        let mut word = [0; 8];
        word[..chunk.len()].copy_from_slice(chunk);
        let word = u64::from_le_bytes(word);
        hash = hash_term_words(hash, seed, word as u32, (word >> 32) as u32);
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

fn hash_term_bytes(hash: u32, bytes: &[u8]) -> u32 {
    let length = bytes.len() as u32;
    let mut state = [
        HASH_GOLDEN_RATIO,
        HASH_GOLDEN_RATIO,
        hash.wrapping_add(HASH_GOLDEN_RATIO.wrapping_mul(13)),
    ];
    let mut chunks = bytes.chunks_exact(12);
    for chunk in chunks.by_ref() {
        for (slot, word) in state.iter_mut().zip(chunk.chunks_exact(4)) {
            *slot = slot.wrapping_add(u32::from_le_bytes(word.try_into().unwrap()));
        }
        state = mix_hash_words(state[0], state[1], state[2]);
    }
    let mut tail = [0; 12];
    let remaining = chunks.remainder();
    tail[..remaining.len()].copy_from_slice(remaining);
    let first = u32::from_le_bytes(tail[..4].try_into().unwrap());
    let second = u32::from_le_bytes(tail[4..8].try_into().unwrap());
    let third = u32::from_le_bytes([0, tail[8], tail[9], tail[10]]);
    mix_hash_words(
        state[0].wrapping_add(first),
        state[1].wrapping_add(second),
        state[2].wrapping_add(length).wrapping_add(third),
    )[2]
}

fn hash_term_bits(hash: u32, length: usize, bytes: &[u8]) -> u32 {
    if length == 0 {
        return hash.wrapping_add(HASH_GOLDEN_RATIO.wrapping_mul(13));
    }
    let whole = length / 8;
    let tail = length % 8;
    let hash = hash_term_bytes(hash, &bytes[..whole]);
    if tail == 0 {
        hash
    } else {
        let last = u32::from(bytes[whole] >> (8 - tail));
        hash_term_words(hash, 15, tail as u32, last)
    }
}

enum HashWork {
    Value,
    TupleElements(usize),
    ListElements,
    MapEntries {
        remaining: usize,
        outer: u32,
        entries: u32,
    },
}

fn portable_term_hash(key: &EncodedKey) -> u32 {
    let mut term = key.0.as_slice();
    let mut hash = 0;
    let mut work = vec![HashWork::Value];
    while let Some(next) = work.pop() {
        match next {
            HashWork::Value if term[0] == KEY_CONS => work.push(HashWork::ListElements),
            HashWork::Value => hash = hash_value(&mut term, hash, &mut work),
            HashWork::TupleElements(remaining) => {
                if remaining > 1 {
                    work.push(HashWork::TupleElements(remaining - 1));
                }
                work.push(HashWork::Value);
            }
            HashWork::ListElements => {
                let (next_hash, more) = hash_list_bytes(&mut term, hash);
                hash = next_hash;
                if more {
                    work.push(HashWork::ListElements);
                }
                work.push(HashWork::Value);
            }
            HashWork::MapEntries {
                remaining,
                outer,
                entries,
            } => {
                let entries = entries ^ hash;
                if remaining == 0 {
                    hash = hash_term_words(outer, 19, entries, 0);
                } else {
                    hash = start_map_entry(&mut work, remaining - 1, outer, entries);
                }
            }
        }
    }
    debug_assert!(term.is_empty(), "consumed encoded hash input");
    hash
}

fn hash_value(term: &mut &[u8], hash: u32, work: &mut Vec<HashWork>) -> u32 {
    match key_bytes(term, 1)[0] {
        KEY_INTEGER => hash_term_integer(hash, i64::from_le_bytes(key_word(term))),
        KEY_BIG_INTEGER => {
            let negative = key_bytes(term, 1)[0] != 0;
            let length = key_length(term);
            hash_term_magnitude(hash, negative, key_bytes(term, length))
        }
        KEY_FLOAT => {
            let mut bits = u64::from_le_bytes(key_word(term));
            if bits << 1 == 0 {
                bits = 0;
            }
            hash_term_words(hash, 12, (bits >> 32) as u32, bits as u32)
        }
        KEY_ATOM => {
            let length = key_length(term);
            let bytes = key_bytes(term, length);
            let name = std::str::from_utf8(bytes).expect("encoded atom name");
            let name = hash_atom_name(name);
            if hash == 0 {
                name
            } else {
                hash_term_words(hash, 3, name, 0)
            }
        }
        KEY_NIL => hash_term_words(hash, 2, 2, 0),
        KEY_LOCAL_PID => {
            key_word(term);
            let number = u64::from_le_bytes(key_word(term));
            hash_term_words(hash, 5, number as u32, 0)
        }
        KEY_TUPLE => {
            let arity = key_length(term);
            if arity != 0 {
                work.push(HashWork::TupleElements(arity));
            }
            hash_term_words(hash, 9, arity as u32, 0)
        }
        KEY_MAP => {
            let size = key_length(term);
            let hash = hash_term_words(hash, 16, size as u32, 0);
            if size == 0 {
                hash
            } else {
                start_map_entry(work, size - 1, hash, 0)
            }
        }
        KEY_BITS => {
            let length = key_length(term);
            hash_term_bits(hash, length, key_bytes(term, length.div_ceil(8)))
        }
        _ => unreachable!("portable encoded term hash input"),
    }
}

fn hash_list_bytes(term: &mut &[u8], mut hash: u32) -> (u32, bool) {
    let mut packed = 0;
    let mut count = 0;
    while term[0] == KEY_CONS {
        key_bytes(term, 1);
        let byte = (term[0] == KEY_INTEGER).then(|| {
            i64::from_le_bytes(term[1..9].try_into().expect("encoded list integer"))
        });
        let Some(byte) = byte.and_then(|number| u8::try_from(number).ok()) else {
            if count != 0 {
                hash = hash_term_words(hash, 4, packed, 0);
            }
            return (hash, true);
        };
        key_bytes(term, 9);
        packed = (packed << 8) | u32::from(byte);
        count += 1;
        if count == 4 {
            hash = hash_term_words(hash, 4, packed, 0);
            packed = 0;
            count = 0;
        }
    }
    if count != 0 {
        hash = hash_term_words(hash, 4, packed, 0);
    }
    (hash, false)
}

fn start_map_entry(work: &mut Vec<HashWork>, remaining: usize, outer: u32, entries: u32) -> u32 {
    work.push(HashWork::MapEntries { remaining, outer, entries });
    work.push(HashWork::Value);
    work.push(HashWork::Value);
    0
}
