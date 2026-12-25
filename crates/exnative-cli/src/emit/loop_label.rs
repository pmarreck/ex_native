//! The label of the loop of a `for`, which a filter or a failed pattern
//! continues and a full `take` leaves. A nested loop gets a label of its own,
//! and a loop that nothing names gets none, as Rust warns about both.

use std::cell::RefCell;
use std::fmt::Write as _;

thread_local! {
    /// For each open loop, whether something names it.
    static LOOPS: RefCell<Vec<bool>> = const { RefCell::new(Vec::new()) };
}

fn name(depth: usize) -> String {
    match depth {
        0 => "'exn_for".into(),
        depth => format!("'exn_for{depth}"),
    }
}

/// Writes the label of a loop that follows, and returns its place.
pub(super) fn open(rust: &mut String) -> usize {
    let start = rust.len();
    let depth = LOOPS.with_borrow_mut(|loops| {
        loops.push(false);
        loops.len() - 1
    });
    write!(rust, "{}: ", name(depth)).unwrap();
    start
}

/// The label of the innermost loop, for a `break` or a `continue`.
pub(super) fn current() -> String {
    LOOPS.with_borrow_mut(|loops| {
        *loops.last_mut().expect("a loop encloses its own exits") = true;
        name(loops.len() - 1)
    })
}

/// Ends the loop, and takes its label back if nothing has named it. The text
/// before the label must not have changed.
pub(super) fn close(rust: &mut String, start: usize) {
    let (used, depth) = LOOPS.with_borrow_mut(|loops| {
        let used = loops.pop().expect("an open loop");
        (used, loops.len())
    });
    if !used {
        rust.replace_range(start..start + name(depth).len() + ": ".len(), "");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_nested_loops_and_removes_an_unused_label() {
        let mut rust = String::new();
        let outer = open(&mut rust);
        rust.push_str("loop { ");
        let inner = open(&mut rust);
        write!(rust, "loop {{ break {}; }} ", current()).unwrap();
        close(&mut rust, inner);
        let unused = open(&mut rust);
        rust.push_str("loop {} ");
        close(&mut rust, unused);
        write!(rust, "continue {}; }}", current()).unwrap();
        close(&mut rust, outer);
        assert_eq!(
            rust,
            "'exn_for: loop { 'exn_for1: loop { break 'exn_for1; } loop {} continue 'exn_for; }"
        );
        assert!(LOOPS.with_borrow(Vec::is_empty));
    }
}
