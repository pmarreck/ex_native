//! The label of the block that a case leaves with its value. A case inside of
//! another one gets a label of its own, as Rust warns about a hidden label.

use std::cell::Cell;
use std::fmt::Write as _;

thread_local! {
    static DEPTH: Cell<usize> = const { Cell::new(0) };
}

/// The label of the current case, until dropped.
pub(super) struct Label {
    depth: usize,
    start: usize,
    used: bool,
}

impl Label {
    /// Writes the label of a block that follows.
    pub(super) fn open(rust: &mut String) -> Self {
        let label = Self {
            depth: DEPTH.replace(DEPTH.get() + 1),
            start: rust.len(),
            used: false,
        };
        write!(rust, "{}: ", label.name()).unwrap();
        label
    }

    fn name(&self) -> String {
        match self.depth {
            0 => "'exn_case".into(),
            depth => format!("'exn_case{depth}"),
        }
    }

    /// Leaves the block with a value that the caller writes next.
    pub(super) fn leave(&mut self, rust: &mut String) {
        self.used = true;
        write!(rust, "break {} ", self.name()).unwrap();
    }

    /// Takes the label back if nothing left the block through it. The text
    /// before the label must not have changed.
    pub(super) fn close(self, rust: &mut String) {
        if !self.used {
            let end = self.start + self.name().len() + ": ".len();
            rust.replace_range(self.start..end, "");
        }
    }
}

impl Drop for Label {
    fn drop(&mut self) {
        DEPTH.set(self.depth);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_nested_cases_and_removes_an_unused_label() {
        let mut rust = String::new();
        let mut outer = Label::open(&mut rust);
        rust.push_str("{ ");
        let inner = Label::open(&mut rust);
        rust.push_str("{ return } ");
        inner.close(&mut rust);
        let mut second = Label::open(&mut rust);
        rust.push_str("{ ");
        second.leave(&mut rust);
        rust.push_str("1; }; ");
        second.close(&mut rust);
        outer.leave(&mut rust);
        rust.push_str("2; }");
        outer.close(&mut rust);
        assert_eq!(
            rust,
            "'exn_case: { { return } 'exn_case1: { break 'exn_case1 1; }; break 'exn_case 2; }"
        );
        assert_eq!(DEPTH.get(), 0);
    }
}
