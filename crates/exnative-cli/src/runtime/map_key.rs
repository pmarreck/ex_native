// Exact term encodings have a type tag and self-delimiting fields. A list
// encodes as cons cells followed by its terminal, independent of how its
// elements and tail are represented by the compiler.
const KEY_INTEGER: u8 = 1;
const KEY_BIG_INTEGER: u8 = 2;
const KEY_FLOAT: u8 = 3;
const KEY_ATOM: u8 = 4;
const KEY_TUPLE: u8 = 5;
const KEY_NIL: u8 = 6;
const KEY_CONS: u8 = 7;
const KEY_BITS: u8 = 8;
const KEY_ACTOR_REFERENCE: u8 = 9;
const KEY_COMPILED_PATTERN_REFERENCE: u8 = 10;
const KEY_LOCAL_PID: u8 = 11;
const KEY_MAP: u8 = 12;
const KEY_EXTERNAL_FUNCTION: u8 = 13;

#[derive(Clone, PartialEq, Eq, Hash)]
struct EncodedKey(Vec<u8>);

#[derive(Default)]
struct KeyEncoding(Vec<u8>);

impl KeyEncoding {
    fn length(&mut self, length: usize) {
        self.0.extend_from_slice(&(length as u64).to_le_bytes());
    }

    fn atom(&mut self, value: &str) {
        self.0.push(KEY_ATOM);
        self.length(value.len());
        self.0.extend_from_slice(value.as_bytes());
    }

    fn external_function(&mut self, module: &str, name: &str, arity: usize) {
        self.0.push(KEY_EXTERNAL_FUNCTION);
        for part in [module, name] {
            self.length(part.len());
            self.0.extend_from_slice(part.as_bytes());
        }
        self.length(arity);
    }

    fn integer(&mut self, value: i64) {
        self.0.push(KEY_INTEGER);
        self.0.extend_from_slice(&value.to_le_bytes());
    }

    fn big_integer(&mut self, negative: bool, magnitude: &[u8]) {
        self.0
            .extend_from_slice(&[KEY_BIG_INTEGER, u8::from(negative)]);
        self.length(magnitude.len());
        self.0.extend_from_slice(magnitude);
    }

    fn float(&mut self, bits: u64) {
        self.0.push(KEY_FLOAT);
        self.0.extend_from_slice(&bits.to_le_bytes());
    }

    fn bits(&mut self, length: usize, bytes: impl IntoIterator<Item = u8>) {
        self.0.push(KEY_BITS);
        self.length(length);
        self.0.extend(bytes);
    }

    fn tuple(&mut self, arity: usize) {
        self.0.push(KEY_TUPLE);
        self.length(arity);
    }

    fn cons(&mut self) {
        self.0.push(KEY_CONS);
    }

    fn nil(&mut self) {
        self.0.push(KEY_NIL);
    }

    fn map(&mut self, mut entries: Vec<(Vec<u8>, Vec<u8>)>) {
        // Keep the exact identity independent of the table's map iteration order.
        entries.sort_unstable_by(|(left, _), (right, _)| left.cmp(right));
        self.0.push(KEY_MAP);
        self.length(entries.len());
        for (key, value) in entries {
            self.0.extend(key);
            self.0.extend(value);
        }
    }

    fn local_pid(&mut self, runtime: u64, process: u64) {
        self.identity(KEY_LOCAL_PID, [runtime, process]);
    }

    fn actor_reference(&mut self, identity: [u64; 2]) {
        self.identity(KEY_ACTOR_REFERENCE, identity);
    }

    fn compiled_pattern_reference(&mut self, identity: u64) {
        self.identity(KEY_COMPILED_PATTERN_REFERENCE, [0, identity]);
    }

    fn identity(&mut self, tag: u8, words: [u64; 2]) {
        self.0.push(tag);
        for word in words {
            self.0.extend_from_slice(&word.to_le_bytes());
        }
    }

    fn of<K>(key: &K, encode: fn(&K, &mut Self)) -> EncodedKey {
        let mut identity = Self::default();
        encode(key, &mut identity);
        EncodedKey(identity.0)
    }
}

impl EncodedKey {
    // Exact Erlang term order compares all integers before floats. Walking
    // the two preorder encodings in parallel also compares long lists
    // without recursing through their tails.
    fn term_cmp(&self, other: &Self) -> std::cmp::Ordering {
        use std::cmp::Ordering;

        let mut left = self.0.as_slice();
        let mut right = other.0.as_slice();
        let mut remaining = 1;
        while remaining > 0 {
            remaining -= 1;
            let a = key_bytes(&mut left, 1)[0];
            let b = key_bytes(&mut right, 1)[0];
            let rank = |tag| {
                if tag == KEY_BIG_INTEGER {
                    KEY_INTEGER
                } else {
                    tag
                }
            };
            let order = rank(a).cmp(&rank(b));
            if order.is_ne() {
                return order;
            }
            let order = match (a, b) {
                (KEY_INTEGER, KEY_INTEGER) => {
                    let integer = |bytes: &mut &[u8]| i64::from_le_bytes(key_word(bytes));
                    integer(&mut left).cmp(&integer(&mut right))
                }
                (KEY_BIG_INTEGER, KEY_BIG_INTEGER) => big_key_order(&mut left, &mut right),
                (KEY_BIG_INTEGER, KEY_INTEGER) => wide_key_order(left),
                (KEY_INTEGER, KEY_BIG_INTEGER) => wide_key_order(right).reverse(),
                (KEY_FLOAT, KEY_FLOAT) => {
                    let float =
                        |bytes: &mut &[u8]| f64::from_bits(u64::from_le_bytes(key_word(bytes)));
                    float(&mut left).total_cmp(&float(&mut right))
                }
                (KEY_ATOM, KEY_ATOM) => {
                    let a = key_length(&mut left);
                    let b = key_length(&mut right);
                    key_bytes(&mut left, a).cmp(key_bytes(&mut right, b))
                }
                (KEY_BITS, KEY_BITS) => {
                    let a = key_length(&mut left);
                    let b = key_length(&mut right);
                    key_bytes(&mut left, a.div_ceil(8))
                        .cmp(key_bytes(&mut right, b.div_ceil(8)))
                        .then(a.cmp(&b))
                }
                (KEY_TUPLE, KEY_TUPLE) => {
                    let a = key_length(&mut left);
                    let b = key_length(&mut right);
                    remaining += a;
                    a.cmp(&b)
                }
                (KEY_CONS, KEY_CONS) => {
                    remaining += 2;
                    Ordering::Equal
                }
                (KEY_NIL, KEY_NIL) => Ordering::Equal,
                (KEY_LOCAL_PID, KEY_LOCAL_PID)
                | (KEY_ACTOR_REFERENCE, KEY_ACTOR_REFERENCE)
                | (KEY_COMPILED_PATTERN_REFERENCE, KEY_COMPILED_PATTERN_REFERENCE) => {
                    let id = |bytes: &mut &[u8]| {
                        [
                            u64::from_le_bytes(key_word(bytes)),
                            u64::from_le_bytes(key_word(bytes)),
                        ]
                    };
                    id(&mut left).cmp(&id(&mut right))
                }
                _ => unreachable!("internally encoded map key"),
            };
            if order.is_ne() {
                return order;
            }
        }
        Ordering::Equal
    }
}

fn key_function<'a>(bytes: &mut &'a [u8]) -> (&'a [u8], &'a [u8], usize) {
    let module_len = key_length(bytes);
    let module = key_bytes(bytes, module_len);
    let name_len = key_length(bytes);
    let name = key_bytes(bytes, name_len);
    (module, name, key_length(bytes))
}

fn key_bytes<'a>(bytes: &mut &'a [u8], length: usize) -> &'a [u8] {
    let (word, tail) = bytes.split_at(length);
    *bytes = tail;
    word
}

fn key_word(bytes: &mut &[u8]) -> [u8; 8] {
    key_bytes(bytes, 8).try_into().expect("key word width")
}

fn key_length(bytes: &mut &[u8]) -> usize {
    u64::from_le_bytes(key_word(bytes)) as usize
}

fn wide_key_order(bytes: &[u8]) -> std::cmp::Ordering {
    if bytes[0] == 0 {
        std::cmp::Ordering::Greater
    } else {
        std::cmp::Ordering::Less
    }
}

fn big_key_order(left: &mut &[u8], right: &mut &[u8]) -> std::cmp::Ordering {
    let a_negative = key_bytes(left, 1)[0] != 0;
    let b_negative = key_bytes(right, 1)[0] != 0;
    let sign = b_negative.cmp(&a_negative);
    if sign.is_ne() {
        return sign;
    }
    let a_length = key_length(left);
    let b_length = key_length(right);
    let a = key_bytes(left, a_length);
    let b = key_bytes(right, b_length);
    let magnitude = a_length
        .cmp(&b_length)
        .then_with(|| a.iter().rev().cmp(b.iter().rev()));
    if a_negative {
        magnitude.reverse()
    } else {
        magnitude
    }
}

// The typed key is still needed when iteration returns it to Elixir code.
// Exact membership, replacement and removal are indexed by the encoding.
#[derive(Clone)]
struct EncodedKeyMap<K, V> {
    entries: NativeMap<EncodedKey, (K, V)>,
    encode: fn(&K, &mut KeyEncoding),
}

impl<K: Clone, V: Clone> EncodedKeyMap<K, V> {
    fn with_capacity(capacity: usize, encode: fn(&K, &mut KeyEncoding)) -> Self {
        Self {
            entries: NativeMap::with_capacity(capacity),
            encode,
        }
    }

    fn len(&self) -> usize {
        self.entries.len()
    }

    fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.entries.iter().map(|(_, (key, value))| (key, value))
    }

    fn get(&self, key: &EncodedKey) -> Option<&V> {
        self.entries.get(key).map(|(_, value)| value)
    }

    fn get_mut(&mut self, key: &EncodedKey) -> Option<&mut V> {
        self.entries.get_mut(key).map(|(_, value)| value)
    }

    fn insert(&mut self, key: K, value: V) -> Option<V> {
        let identity = KeyEncoding::of(&key, self.encode);
        self.entries
            .insert(identity, (key, value))
            .map(|(_, value)| value)
    }

    fn remove(&mut self, key: &EncodedKey) -> Option<V> {
        self.entries.remove(key).map(|(_, value)| value)
    }
}
