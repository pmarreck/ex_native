#![feature(explicit_tail_calls)]
#![expect(incomplete_features)]

fn even(n: u64) -> bool {
    become odd(n, true);
}

fn odd(n: u64, delta: bool) -> bool {
    (n == 0) ^ delta
}

fn main() {
    println!("{}", even(5));
}
