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

impl Behaviour {
    /// The two interfaces share callback names but disagree on which
    /// callbacks are required and on their order. Keep the public order
    /// for each interface, including the two format_status arities.
    pub fn otp(module: &str) -> Option<Self> {
        type Key = (&'static str, i64);
        const SERVER: &[Key] = &[
            ("init", 1),
            ("handle_call", 3),
            ("handle_cast", 2),
            ("handle_info", 2),
            ("handle_continue", 2),
            ("terminate", 2),
            ("code_change", 3),
            ("format_status", 2),
            ("format_status", 1),
        ];
        const APPLICATION: &[Key] = &[
            ("start", 2),
            ("stop", 1),
            ("config_change", 3),
            ("prep_stop", 1),
            ("start_phase", 3),
        ];
        let (all, optional): (&[Key], &[Key]) = match module {
            "Elixir.GenServer" => (SERVER, &SERVER[1..]),
            "gen_server" => (SERVER, &SERVER[3..]),
            "Elixir.Application" | "application" => (APPLICATION, &APPLICATION[2..]),
            "Elixir.Supervisor" | "supervisor" => (&[("init", 1)], &[]),
            _ => return None,
        };
        let mut all = all.to_vec();
        let mut optional = optional.to_vec();
        if module == "gen_server" {
            // Erlang lists the optional format_status arities in ascending order.
            optional.sort_by_key(|&(name, arity)| if name == "format_status" { arity } else { 0 });
        }
        if module.starts_with("Elixir.") {
            all.sort_unstable_by(|a, b| b.cmp(a));
            optional.sort_unstable_by(|a, b| b.cmp(a));
        }
        let keys = |items: Vec<Key>| {
            items
                .into_iter()
                .map(|(name, arity)| Term::tuple(vec![Term::atom(name), Term::int(arity)]))
                .collect()
        };
        Some(Self {
            callbacks: keys(all),
            optional: keys(optional),
        })
    }

    pub fn query(self, name: &str) -> Option<Term> {
        match name {
            "callbacks" => Some(self.callbacks()),
            "optional_callbacks" => Some(Term::list(self.optional)),
            _ => None,
        }
    }
}
