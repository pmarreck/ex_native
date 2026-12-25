//! Bit views of binary case subjects.
//!
//! A binary subject that is read as bits is viewed once per case, so that its
//! backing storage is resolved a single time instead of once per field read or
//! length check. The view binding is only emitted when something reads it.

use std::cell::RefCell;

struct Subject {
    // The subject is a binary that a view may be taken of.
    viewable: bool,
    used: bool,
}

thread_local! {
    // One entry per enclosing case, innermost last.
    static SCOPES: RefCell<Vec<Vec<Subject>>> = const { RefCell::new(Vec::new()) };
}

/// Tracks the viewable subjects of one case while its clauses are emitted.
pub(super) struct Scope;

impl Scope {
    pub(super) fn enter(viewable: Vec<bool>) -> Self {
        let subjects = viewable
            .into_iter()
            .map(|viewable| Subject {
                viewable,
                used: false,
            })
            .collect();
        SCOPES.with(|scopes| scopes.borrow_mut().push(subjects));
        Self
    }

    /// Leaves the case and returns which subjects were read through a view.
    pub(super) fn finish(self) -> Vec<bool> {
        SCOPES.with(|scopes| {
            let subjects = scopes.borrow_mut().pop().expect("case scope is open");
            std::mem::forget(self);
            subjects.into_iter().map(|subject| subject.used).collect()
        })
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        SCOPES.with(|scopes| {
            scopes.borrow_mut().pop();
        });
    }
}

/// Whether the innermost case reads `subject` through `_case_view{subject}`.
/// Asking marks the view as used, so the caller must then emit that name.
pub(super) fn use_view(subject: usize) -> bool {
    SCOPES.with(|scopes| {
        scopes
            .borrow_mut()
            .last_mut()
            .and_then(|subjects| subjects.get_mut(subject))
            .is_some_and(|subject| {
                subject.used |= subject.viewable;
                subject.viewable
            })
    })
}

/// Whether the code is the name of a view.
pub(super) fn is_open(value: &str) -> bool {
    let subject = value.strip_prefix("_case_view");
    subject.is_some_and(|subject| subject.bytes().all(|byte| byte.is_ascii_digit()))
}

/// The code for a view of a value, which can be one already.
pub(super) fn open(value: &str) -> String {
    if is_open(value) {
        value.to_owned()
    } else {
        format!("({value}).bit_view()")
    }
}

/// Like `use_view`, but only for a view that other reads already require.
/// Some programs measure binaries without including the bit runtime, which
/// has no views.
pub(super) fn view_in_use(subject: usize) -> bool {
    SCOPES.with(|scopes| {
        scopes
            .borrow()
            .last()
            .and_then(|subjects| subjects.get(subject))
            .is_some_and(|subject| subject.used)
    })
}
