//! Bit views of binary case subjects.
//!
//! A binary subject that is read as bits is viewed once per case, so that its
//! backing storage is resolved a single time instead of once per field read or
//! length check. The view binding is only emitted when something reads it.

use std::cell::RefCell;

/// What a case compares its clauses with.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Form {
    /// A binary that a view may be taken of.
    Binary,
    /// A piece of the bits that a comprehension reads. It is a view already.
    View,
    Other,
}

struct Subject {
    form: Form,
    used: bool,
}

thread_local! {
    // One entry per enclosing case, innermost last.
    static SCOPES: RefCell<Vec<Vec<Subject>>> = const { RefCell::new(Vec::new()) };
}

/// Tracks the viewable subjects of one case while its clauses are emitted.
pub(super) struct Scope;

impl Scope {
    pub(super) fn enter(forms: impl Iterator<Item = Form>) -> Self {
        let subjects = forms.map(|form| Subject { form, used: false }).collect();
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
                subject.used |= subject.form != Form::Other;
                subject.used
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

/// The code for the number of bits of a value, which can be a view.
pub(super) fn bits(value: &str) -> String {
    if is_open(value) {
        format!("{value}.bits")
    } else {
        format!("({value}).bit_length()")
    }
}

/// Like `use_view`, but for a binary only if other reads already require it.
/// Some programs measure binaries without including the bit runtime, which
/// has no views.
pub(super) fn view_in_use(subject: usize) -> bool {
    SCOPES.with(|scopes| {
        scopes
            .borrow_mut()
            .last_mut()
            .and_then(|subjects| subjects.get_mut(subject))
            .is_some_and(|subject| {
                subject.used |= subject.form == Form::View;
                subject.used
            })
    })
}
