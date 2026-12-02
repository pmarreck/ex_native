use std::cell::Cell;
use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;

const LEGACY_MODULI: [u32; 3] = [30_269, 30_307, 30_323];
const LEGACY_MULTIPLIERS: [u32; 3] = [171, 172, 170];
const LEGACY_DEFAULT: [u32; 3] = [3_172, 9_814, 20_125];
const MASK_58: u64 = (1 << 58) - 1;
const EXSSS_BITS: u32 = 58;

#[derive(Clone, Copy)]
enum Word {
    Legacy(u64),
    Modern(u64),
}

thread_local! {
    static LEGACY: Cell<Option<[u32; 3]>> = const { Cell::new(None) };
    static RAND: Cell<Option<Generator>> = const { Cell::new(None) };
}

#[derive(Clone, Copy)]
enum Generator {
    Exs64(u64),
    Exsss(u64, u64),
}

pub fn legacy_seed(seed: [u32; 3]) -> Option<[u32; 3]> {
    LEGACY.with(|state| state.replace(Some(seed)))
}

pub fn legacy_uniform() -> f64 {
    LEGACY.with(|state| {
        let previous = state.get().unwrap_or(LEGACY_DEFAULT);
        let next: [u32; 3] =
            std::array::from_fn(|i| previous[i] * LEGACY_MULTIPLIERS[i] % LEGACY_MODULI[i]);
        state.set(Some(next));
        let fraction = f64::from(next[0]) / f64::from(LEGACY_MODULI[0])
            + f64::from(next[1]) / f64::from(LEGACY_MODULI[1])
            + f64::from(next[2]) / f64::from(LEGACY_MODULI[2]);
        fraction - fraction.trunc()
    })
}

pub fn seed_exs64([first, second, third]: [u64; 3]) {
    let v1 = exs64_next((first & u64::from(u32::MAX)) * 4_294_967_197 + 1).0;
    let v2 = exs64_next((second & u64::from(u32::MAX)) * 4_294_967_231 + 1).0;
    let v3 = exs64_next((third & u64::from(u32::MAX)) * 4_294_967_279 + 1).0;
    let modulus = u128::from(u64::MAX - 1);
    let pair = u128::from(v1) * u128::from(v2) % modulus;
    let value = (pair * u128::from(v3) % modulus) as u64 + 1;
    RAND.with(|state| state.set(Some(Generator::Exs64(value))));
}

pub fn seed_exsss(seed: [u64; 3]) {
    RAND.with(|state| state.set(Some(exsss_seed(seed))));
}

fn exsss_seed([first, second, third]: [u64; 3]) -> Generator {
    let (_, next) = seed58(first);
    let (s0, next) = seed58(second ^ next);
    let (s1, _) = seed58(third ^ next);
    Generator::Exsss(s0, s1)
}

fn seed58(mut state: u64) -> (u64, u64) {
    loop {
        state = state.wrapping_add(0x9e3779b97f4a7c15);
        let step = (state ^ (state >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        let step = (step ^ (step >> 27)).wrapping_mul(0x94d049bb133111eb);
        let seed = (step ^ (step >> 31)) & MASK_58;
        if seed != 0 {
            return (seed, state);
        }
    }
}

fn exs64_next(state: u64) -> (u64, u64) {
    let state = state ^ (state >> 12);
    let state = state ^ (state << 25);
    let state = state ^ (state >> 27);
    (state.wrapping_mul(2_685_821_657_736_338_717), state)
}

fn next_word() -> Word {
    RAND.with(|cell| {
        let state = cell.get().unwrap_or_else(|| {
            let random = RandomState::new();
            exsss_seed([
                random.hash_one(0_u8),
                random.hash_one(1_u8),
                random.hash_one(2_u8),
            ])
        });
        match state {
            Generator::Exs64(state) => {
                let (value, next) = exs64_next(state);
                cell.set(Some(Generator::Exs64(next)));
                Word::Legacy(value)
            }
            Generator::Exsss(first, second) => {
                let shift = first ^ ((first << 24) & MASK_58);
                let next = shift ^ second ^ (shift >> 11) ^ (second >> 41);
                let scramble = (second * 5) & MASK_58;
                let scramble = ((scramble << 7) & MASK_58) | (scramble >> 51);
                let value = (scramble * 9) & MASK_58;
                cell.set(Some(Generator::Exsss(second, next)));
                Word::Modern(value)
            }
        }
    })
}

fn fraction(value: u64) -> f64 {
    value as f64 / 18_446_744_073_709_551_616.0
}

pub fn uniform() -> f64 {
    match next_word() {
        Word::Legacy(value) => fraction(value),
        Word::Modern(value) => (value >> 5) as f64 / 9_007_199_254_740_992.0,
    }
}

fn modern_word() -> u64 {
    match next_word() {
        Word::Modern(value) => value,
        Word::Legacy(_) => unreachable!("the modern generator remains selected"),
    }
}

pub fn uniform_bounded(limit: u64) -> u64 {
    let top = 1_u64 << EXSSS_BITS;
    match next_word() {
        Word::Legacy(value) => value % limit + 1,
        Word::Modern(mut value) if limit <= top => {
            // Discard the incomplete final bucket to keep all outcomes even.
            loop {
                let residue = value % limit;
                if value - residue <= top - limit {
                    return residue + 1;
                }
                value = modern_word();
            }
        }
        Word::Modern(mut first) => {
            let limit = u128::from(limit);
            loop {
                let value = (u128::from(first) << EXSSS_BITS) | u128::from(modern_word());
                let residue = value % limit;
                if value - residue <= (1_u128 << (EXSSS_BITS * 2)) - limit {
                    return (residue + 1) as u64;
                }
                first = modern_word();
            }
        }
    }
}

fn shuffle_keyed<T>(keyed: &mut [(f64, T)]) {
    // Elixir prepends each decorated element and then uses a stable keysort.
    keyed.reverse();
    keyed.sort_by(|(first, _), (second, _)| first.total_cmp(second));
}

pub fn shuffle_array<T, const N: usize>(
    items: [T; N],
) -> impl ExactSizeIterator<Item = T> + DoubleEndedIterator {
    let mut keyed = items.map(|item| (uniform(), item));
    shuffle_keyed(&mut keyed);
    keyed.into_iter().map(|(_, item)| item)
}

pub fn shuffle<T>(
    items: impl Iterator<Item = T>,
) -> impl ExactSizeIterator<Item = T> + DoubleEndedIterator {
    let mut keyed: Vec<_> = items.map(|item| (uniform(), item)).collect();
    shuffle_keyed(&mut keyed);
    keyed.into_iter().map(|(_, item)| item)
}
