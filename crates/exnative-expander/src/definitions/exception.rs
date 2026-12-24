//! The exception struct and overridable callbacks, following the
//! Exception contract and the debug information for defexception.

use crate::functions::{Definition, Definitions};
use crate::meta::{list, prepend};
use crate::rewrite::remote;
use crate::state::Env;
use crate::{Expanded, unsupported};
use exnative_syntax::term::Term;

pub(super) struct Exception {
    line: i64,
    counter: Term,
    message: bool,
}

pub(super) fn fields(fields: &Term) -> Expanded<Term> {
    let flag = Term::tuple(vec![Term::atom("__exception__"), Term::atom("true")]);
    if let Some(items) = list(fields) {
        let mut all = vec![flag];
        all.extend_from_slice(items);
        return Ok(Term::list(all));
    }
    let dot = Term::call(
        Term::atom("."),
        Term::list(vec![]),
        Term::list(vec![Term::atom("erlang"), Term::atom("++")]),
    );
    Ok(Term::call(
        dot,
        Term::list(vec![]),
        Term::list(vec![Term::list(vec![flag]), fields.clone()]),
    ))
}

fn kernel() -> Term {
    Term::atom("Elixir.Kernel")
}

impl Exception {
    pub(super) fn new(line: i64, counter: Term, e: &Env) -> Self {
        let fields = e.struct_fields.borrow();
        let message = fields
            .as_ref()
            .is_some_and(|fields| fields.iter().any(|(name, ..)| name == "message"));
        Self {
            line,
            counter,
            message,
        }
    }

    /// One entry per original clause, even when the user replaces it.
    pub(super) fn impls(&self, file: &str) -> Vec<Term> {
        let entry = |name| {
            Term::tuple(vec![
                Term::tuple(vec![Term::atom(name), Term::int(1)]),
                kernel(),
                Term::int(0),
                Term::atom("def"),
                Term::int(self.line),
                Term::binary(file),
                Term::atom("true"),
            ])
        };
        let mut entries = Vec::new();
        if self.message {
            entries.push(entry("message"));
            entries.push(entry("exception"));
        }
        entries.push(entry("exception"));
        entries
    }

    fn var(&self, name: &str) -> Term {
        let meta = Term::keywords(vec![
            ("version", Term::int(0)),
            ("line", Term::int(self.line)),
            ("counter", self.counter.clone()),
        ]);
        Term::call(Term::atom(name), meta, kernel())
    }

    /// Install defaults only where the module has no replacement.
    pub(super) fn define(&self, module: &str, definitions: &mut Definitions) -> Expanded<()> {
        let line = Term::int(self.line);
        let plain = Term::keywords(vec![("line", line.clone())]);
        let context = Term::keywords(vec![("line", line.clone()), ("context", kernel())]);
        let clause = |arg, guards, body| {
            Term::tuple(vec![
                context.clone(),
                Term::list(vec![arg]),
                Term::list(guards),
                body,
            ])
        };
        let guard = |arg: &Term, name| {
            remote(
                &plain,
                Term::atom("erlang"),
                name,
                &plain,
                vec![arg.clone()],
            )
        };
        let install = |name: &str, clauses| -> Expanded<()> {
            let key = (name.to_owned(), 1);
            if let Some(existing) = definitions.stored.borrow().get(&key) {
                if existing.kind != "def" || existing.clauses.is_empty() {
                    return unsupported("an invalid override of an exception callback");
                }
                return Ok(());
            }
            let meta = prepend(&context, "from_super", Term::atom("false"));
            definitions
                .stored
                .borrow_mut()
                .insert(key, Definition::generated("def", meta, clauses));
            Ok(())
        };

        let mut constructors = Vec::new();
        if self.message {
            let ex = self.var("exception");
            let access = Term::keywords(vec![
                ("line", line.clone()),
                ("no_parens", Term::atom("true")),
            ]);
            let read = remote(&plain, ex.clone(), "message", &access, vec![]);
            install("message", vec![clause(ex, vec![], read)])?;

            let msg = self.var("msg");
            let options = Term::keywords(vec![("message", msg.clone())]);
            let body = Term::call(
                Term::atom("exception"),
                plain.clone(),
                Term::list(vec![options]),
            );
            constructors.push(clause(msg.clone(), vec![guard(&msg, "is_binary")], body));
        }

        let args = self.var("args");
        let imports = [1, 2]
            .into_iter()
            .map(|arity| Term::tuple(vec![Term::int(arity), kernel()]))
            .collect();
        let meta = Term::keywords(vec![
            ("line", line),
            ("context", kernel()),
            ("imports", Term::list(imports)),
        ]);
        let body = remote(
            &meta,
            kernel(),
            "struct!",
            &meta,
            vec![Term::atom(module), args.clone()],
        );
        constructors.push(clause(args.clone(), vec![guard(&args, "is_list")], body));
        install("exception", constructors)
    }
}

#[cfg(test)]
mod tests {
    use super::Term;
    use exnative_syntax::parse::{Options, string_to_quoted};

    // The differential check intentionally allows one-to-one renaming.
    // Also check the concrete identifiers that the pinned compiler
    // assigns to a conditional after these generated definitions.
    #[test]
    fn generated_definitions_advance_the_next_macro_counter() {
        fn contains(term: &Term, target: &Term) -> bool {
            term == target
                || match term {
                    Term::Tuple(items) | Term::List { items, .. } => {
                        items.iter().any(|v| contains(v, target))
                    }
                    Term::Map(entries) => entries.iter().any(|(_, v)| contains(v, target)),
                    _ => false,
                }
        }

        for (declaration, counter) in [("defstruct [:message]", 5), ("defexception [:message]", 16)]
        {
            let source = format!(
                "defmodule Counter do\n  {declaration}\n  def foo(x), do: if(x, do: 1)\nend"
            );
            let options = Options {
                columns: true,
                token_metadata: true,
            };
            let quoted = string_to_quoted(&source, "counter.ex", options).expect("parses");
            let crate::Expansion::Modules { modules, .. } =
                crate::expand_file(&quoted, "counter.ex").expect("expands")
            else {
                panic!("rejected {declaration}");
            };
            let expected = Term::tuple(vec![
                Term::atom("counter"),
                Term::tuple(vec![Term::atom("Elixir.Counter"), Term::int(counter)]),
            ]);
            let payload = modules[0].payload.as_ref().expect("module expands");
            assert!(
                contains(payload, &expected),
                "{declaration} should produce {expected:?}"
            );
        }
    }
}
