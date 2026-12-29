// Use the compiler's declarations directly. Test fixtures cannot tell us
// about a capability that no test has reached yet.
macro_rules! capabilities {
    ($($key:ident => $name:literal,)+) => {
        const NAMES: &[&str] = &[$($name,)+];
    }
}

include!(env!("CATALOG"));

fn main() {
    assert!(NAMES.windows(2).all(|pair| pair[0] < pair[1]));
    for name in NAMES {
        println!("{name}");
    }
}
