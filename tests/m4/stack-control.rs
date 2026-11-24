use std::hint::black_box;

#[inline(never)]
fn sum_retaining_frames(remaining: u64) -> u64 {
    if remaining == 0 {
        return 0;
    }
    black_box(remaining + sum_retaining_frames(remaining - 1))
}

fn main() {
    let count = std::env::args().nth(1).unwrap().parse().unwrap();
    println!("{}", sum_retaining_frames(count));
}
