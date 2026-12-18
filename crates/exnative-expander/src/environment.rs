//! Compile-time __ENV__ and its fields, from the public Macro.Env
//! structure and the terms recorded by the pinned compiler.

use exnative_syntax::term::Term;

use crate::meta;
use crate::state::{Context, Env, ExState, Imports};
use crate::{Expanded, unsupported};

fn modules(names: &[String]) -> Term {
    Term::list(names.iter().map(|name| Term::atom(name)).collect())
}

fn imports(entries: &Imports) -> Term {
    Term::list(
        entries
            .iter()
            .map(|(module, items)| {
                let names = items
                    .iter()
                    .map(|(name, arity)| {
                        Term::tuple(vec![Term::atom(name), Term::int(*arity as i64)])
                    })
                    .collect();
                Term::tuple(vec![Term::atom(module), Term::list(names)])
            })
            .collect(),
    )
}

fn vars(s: &ExState) -> Expanded<Term> {
    let mut pairs = Vec::new();
    for ((name, context), version) in &s.read {
        let Some(context) = context.strip_prefix(':') else {
            return unsupported("a hygienic counter in __ENV__.versioned_vars");
        };
        let key = Term::tuple(vec![Term::atom(name), Term::atom(context)]);
        pairs.push(Term::tuple(vec![key, Term::int(*version)]));
    }
    Ok(map(pairs))
}

fn map(pairs: Vec<Term>) -> Term {
    Term::call(Term::atom("%{}"), Term::list(vec![]), Term::list(pairs))
}

/// Field reads use the variable versions visible at the call site,
/// before a surrounding assignment writes its left-hand side.
pub(crate) fn field(name: &str, meta: &Term, s: &ExState, e: &Env) -> Expanded<Term> {
    Ok(match name {
        "__struct__" => Term::atom("Elixir.Macro.Env"),
        "aliases" => Term::list(
            e.aliases
                .iter()
                .map(|(short, module)| Term::tuple(vec![Term::atom(short), Term::atom(module)]))
                .collect(),
        ),
        "context" => Term::atom(match e.context {
            Context::None => "nil",
            Context::Guard => "guard",
            Context::Match => "match",
        }),
        "context_modules" => modules(&e.context_modules),
        "file" => Term::binary(&e.file),
        "function" => e.function.as_ref().map_or_else(
            || Term::atom("nil"),
            |(name, arity)| Term::tuple(vec![Term::atom(name), Term::int(*arity as i64)]),
        ),
        "functions" => imports(&e.functions),
        "lexical_tracker" => Term::atom("nil"),
        "line" => Term::int(meta::line(meta)),
        "macro_aliases" => Term::list(
            e.macro_aliases
                .iter()
                .map(|(key, id, module)| {
                    Term::tuple(vec![
                        Term::atom(key),
                        Term::tuple(vec![id.clone(), Term::atom(module)]),
                    ])
                })
                .collect(),
        ),
        "tracers" => Term::list(vec![]),
        "macros" => imports(&e.macros),
        "module" => Term::atom(e.module.as_deref().unwrap_or("nil")),
        "requires" => modules(&e.requires),
        "versioned_vars" => vars(s)?,
        _ => return unsupported(format!("unknown __ENV__ field {name}")),
    })
}

/// Derive the field set from the same table used for struct literals.
/// A newly recorded field must be handled explicitly above.
pub(crate) fn quoted(meta: &Term, s: &ExState, e: &Env) -> Expanded<Term> {
    let Some(fields) = crate::structs::fields("Elixir.Macro.Env") else {
        return unsupported("missing Macro.Env in the struct table");
    };
    let mut pairs = Vec::with_capacity(fields.len() + 1);
    for name in std::iter::once("__struct__").chain(fields.iter().map(|(name, ..)| *name)) {
        pairs.push(Term::tuple(vec![
            Term::atom(name),
            field(name, meta, s, e)?,
        ]));
    }
    Ok(map(pairs))
}
