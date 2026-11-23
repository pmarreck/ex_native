#![feature(explicit_tail_calls)]
#![expect(incomplete_features)]

use std::{hint::black_box, thread};

type Outcome = (u64, usize, usize);

#[inline(never)]
fn even(n: u64, checksum: u64, low: usize, high: usize) -> Outcome {
    let slot = black_box(n);
    let address = black_box(&slot) as *const u64 as usize;
    let low = low.min(address);
    let high = high.max(address);
    if slot == 0 {
        (checksum, low, high)
    } else {
        become odd(slot - 1, checksum + 1, low, high);
    }
}

#[inline(never)]
fn odd(n: u64, checksum: u64, low: usize, high: usize) -> Outcome {
    let slot = black_box(n);
    let address = black_box(&slot) as *const u64 as usize;
    let low = low.min(address);
    let high = high.max(address);
    if slot == 0 {
        (checksum, low, high)
    } else {
        become even(slot - 1, checksum + 3, low, high);
    }
}

enum Dispatch {
    Even(u64),
    Odd { remaining: u64, delta: u64 },
}

#[inline(never)]
fn dispatch(mut state: Dispatch) -> Outcome {
    let mut checksum = 0;
    let mut low = usize::MAX;
    let mut high = 0;
    loop {
        let slot = black_box(0u64);
        let address = black_box(&slot) as *const u64 as usize;
        low = low.min(address);
        high = high.max(address);
        state = match black_box(state) {
            Dispatch::Even(0) | Dispatch::Odd { remaining: 0, .. } => {
                return (checksum, low, high);
            }
            Dispatch::Even(remaining) => {
                checksum += 1;
                Dispatch::Odd {
                    remaining: remaining - 1,
                    delta: 3,
                }
            }
            Dispatch::Odd { remaining, delta } => {
                checksum += delta;
                Dispatch::Even(remaining - 1)
            }
        };
    }
}

#[inline(never)]
fn ordinary(n: u64) -> Outcome {
    let slot = black_box([n; 8]);
    let address = black_box(&slot).as_ptr() as usize;
    if n == 0 {
        return (0, address, address);
    }
    let (checksum, low, high) = ordinary(n - 1);
    (
        checksum + black_box(slot[0]),
        low.min(address),
        high.max(address),
    )
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    let [_, mode, n] = args.as_slice() else {
        return Err("expected MODE TRANSFERS".into());
    };
    let n = n.parse()?;
    let probe: fn(u64) -> Outcome = match mode.as_str() {
        "become" => |n| even(n, 0, usize::MAX, 0),
        "dispatcher" => |n| dispatch(Dispatch::Even(n)),
        "ordinary" => ordinary,
        _ => return Err("unknown probe".into()),
    };
    let (checksum, low, high) = thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(move || probe(n))?
        .join()
        .map_err(|_| "probe thread panicked")?;
    println!("{checksum} {}", high - low);
    Ok(())
}
