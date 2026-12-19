//! The VM exposes behaviour_info/1 for a module with callback signatures.
//! Derive it at load time. The function is absent from the source definitions
//! in debug information and must stay out of the importable function list.

use crate::ast::list;
use exnative_syntax::term::Term;

pub struct Behaviour {
    callbacks: Vec<Term>,
    optional: Vec<Term>,
}

impl Behaviour {
    /// Read the grouped signatures in compiler order. Overloaded callbacks
    /// have a single key and a list of alternatives.
    pub fn from_specs(specs: &Term) -> Option<Self> {
        let mut callbacks = Vec::new();
        let mut optional = Vec::new();
        for attr in list(specs)? {
            let Term::Tuple(parts) = attr else { continue };
            let [_, _, Term::Atom(kind), value] = parts.as_slice() else {
                continue;
            };
            match (kind.as_str(), value) {
                ("callback", Term::Tuple(pair)) => {
                    let [key, _] = pair.as_slice() else {
                        return None;
                    };
                    callbacks.push(key.clone());
                }
                ("optional_callbacks", _) => optional.extend_from_slice(list(value)?),
                _ => {}
            }
        }
        (!callbacks.is_empty()).then_some(Self {
            callbacks,
            optional,
        })
    }

    pub fn callbacks(self) -> Term {
        Term::list(self.callbacks)
    }

    /// Both the evaluator and the native backend can use ordinary
    /// function dispatch, including its missing-clause error.
    pub fn definition(self) -> Term {
        let meta = Term::keywords(vec![("generated", Term::atom("true"))]);
        let clause = |query: &str, keys| {
            Term::tuple(vec![
                meta.clone(),
                Term::list(vec![Term::atom(query)]),
                Term::list(vec![]),
                Term::list(keys),
            ])
        };
        let clauses = vec![
            clause("callbacks", self.callbacks),
            clause("optional_callbacks", self.optional),
        ];
        Term::tuple(vec![
            Term::tuple(vec![Term::atom("behaviour_info"), Term::int(1)]),
            Term::atom("def"),
            meta,
            Term::list(clauses),
        ])
    }
}
