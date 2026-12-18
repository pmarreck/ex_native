//! Default arguments, `arg \\ default`, written from their documentation
//! and the definitions Elixir's compiler records for them.
//!
//! A definition of `n` arguments, `d` of them with defaults, is stored
//! with `defaults: d` in its metadata, and beside it, for each arity from
//! `n - d` to `n - 1`, a definition of one clause in `:elixir_def`'s
//! context. That clause takes the arguments given, as generated
//! variables `x0`, `x1`, ..., the leftmost defaults first, and calls the
//! whole definition through `super` with the rest of the defaults,
//! expanded where the definition is, its metadata naming the definition
//! and the `\\` of the first default it fills.

use exnative_syntax::term::Term;

use crate::expand::expand;
use crate::functions::{Definition, Definitions};
use crate::meta::{self, atom, list, triple};
use crate::state::{Env, ExState};
use crate::{Expanded, unsupported};

/// A default: the position of its argument, its expression, and the
/// metadata of its `\\`.
pub(crate) struct Default {
    index: usize,
    value: Term,
    meta: Term,
}

/// The arguments without their defaults, and the defaults.
pub(crate) fn split(args: &[Term]) -> (Vec<Term>, Vec<Default>) {
    let mut defaults = Vec::new();
    let args = args
        .iter()
        .enumerate()
        .map(|(index, arg)| match triple(arg) {
            Some((Term::Atom(op), op_meta, parts)) if op == "\\\\" => match list(parts) {
                Some([arg, value]) => {
                    defaults.push(Default {
                        index,
                        value: value.clone(),
                        meta: op_meta.clone(),
                    });
                    arg.clone()
                }
                _ => arg.clone(),
            },
            _ => arg.clone(),
        })
        .collect();
    (args, defaults)
}

/// The definitions of the arities the defaults leave out, each stored
/// beside the whole one, `name/arity` of kind `kind` whose metadata is
/// `def_meta`.
pub(crate) fn store(
    kind: &str,
    name: &str,
    arity: usize,
    def_meta: &Term,
    defaults: &[Default],
    e: &Env,
    definitions: &mut Definitions,
) -> Expanded<()> {
    let required = arity - defaults.len();
    let location = keep_location(def_meta);
    for given in required..arity {
        let mut fun_env = e.clone();
        fun_env.function = Some((name.to_owned(), given));
        let mut s = ExState {
            caller: kind.starts_with("defmacro"),
            ..ExState::new()
        };
        let mut vars = Vec::new();
        let mut call_args = Vec::with_capacity(arity);
        let mut filled = None;
        let supplied = given - required;
        let mut seen = 0;
        for index in 0..arity {
            match defaults.iter().find(|default| default.index == index) {
                Some(default) if seen >= supplied => {
                    seen += 1;
                    filled.get_or_insert(&default.meta);
                    let (value, next_s, next_e) = expand(&default.value, s, fun_env)?;
                    (s, fun_env) = (next_s, next_e);
                    call_args.push(value);
                }
                found => {
                    if found.is_some() {
                        seen += 1;
                    }
                    let var = generated_var(vars.len());
                    vars.push(var.clone());
                    call_args.push(var);
                }
            }
        }
        let Some(filled) = filled else {
            return unsupported("a default clause that fills no default");
        };
        let super_meta = meta::prepend(
            &meta::prepend(&keep_location(filled), "default", Term::atom("true")),
            "super",
            Term::tuple(vec![Term::atom(kind), Term::atom(name)]),
        );
        let body = Term::call(Term::atom("super"), super_meta, Term::list(call_args));
        let clause = Term::tuple(vec![
            location.clone(),
            Term::list(vars),
            Term::list(vec![]),
            body,
        ]);
        // A lower arity can have explicit clauses before the default
        // wrapper. Try them in source order before supplying defaults.
        let mut table = definitions.stored.borrow_mut();
        if let Some(earlier) = table.get_mut(&(name.to_owned(), given)) {
            earlier.check_kind(def_meta, e, kind, name, given)?;
            earlier.clauses.push(clause);
        } else {
            table.insert(
                (name.to_owned(), given),
                Definition::generated(
                    kind,
                    meta::prepend(&location, "context", Term::atom("elixir_def")),
                    vec![clause],
                ),
            );
        }
    }
    Ok(())
}

/// The `line` and `column` of metadata.
fn keep_location(meta: &Term) -> Term {
    let kept = list(meta)
        .unwrap_or_default()
        .iter()
        .filter(|entry| match entry {
            Term::Tuple(pair) if pair.len() == 2 => {
                matches!(atom(&pair[0]), Some("line" | "column"))
            }
            _ => false,
        })
        .cloned()
        .collect();
    Term::list(kept)
}

/// `{:xN, [generated: true, version: N], :elixir_def}`.
fn generated_var(n: usize) -> Term {
    Term::call(
        Term::atom(&format!("x{n}")),
        Term::keywords(vec![
            ("generated", Term::atom("true")),
            ("version", Term::int(n as i64)),
        ]),
        Term::atom("elixir_def"),
    )
}
