//! Module body operations and the lexical scope each one captured.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use exnative_syntax::term::Term;

use super::super::{Declaration, fragments, protocol};
use crate::state::{Env, ExState};
use crate::{defstruct, meta};

/// What a module's body does as it runs, in order: an attribute set to its
/// value, expanded, or a definition, with the environment its `def` or
/// `defp` captured.
pub(super) enum Step {
    Override(Term, Term),
    Eval(Term),
    Set {
        name: String,
        value: Term,
        line: i64,
    },
    Nested(Declaration, Box<Env>),
    Protocol(protocol::Contract, Box<Env>),
    Define(Term, Box<Env>),
    Guard(Term, Box<Env>),
    Generated(Term, Box<Env>),
    WrittenSpec(String, Term, Box<Env>),
    Spec(String, Term, Box<Env>),
    Comprehension(Term, Vec<Env>),
    /// Expanded fields and, for defexception, the macro invocation counter.
    Struct {
        counter: Option<Term>,
        fields: Term,
        site: defstruct::Site,
    },
    Conditional(fragments::Conditional, Box<ExState>),
}

pub(super) fn nested(declaration: Declaration, form_meta: &Term, e: &Env) -> Step {
    let mut captured = e.clone();
    captured.line = meta::line(form_meta);
    captured.imported = Rc::new(RefCell::new(BTreeMap::new()));
    Step::Nested(declaration, Box::new(captured))
}
