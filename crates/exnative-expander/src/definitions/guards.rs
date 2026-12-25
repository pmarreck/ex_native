//! ExNative's guard macros, from the defguard documentation and the
//! definitions recorded by the pinned compiler. Expand the test once in
//! guard context. A guard call substitutes its arguments directly. Outside
//! a guard, bind each used argument position before evaluating the test.
//! Reusing a parameter in the test evaluates its argument just once.
//! A repeated name in the head is different: its two positions must match
//! as syntax, and each position contributes its own evaluation.

use crate::clauses;
use crate::functions::{self, Definitions};
use crate::meta::{self, atom, list, triple};
use crate::state::{Env, ExState};
use crate::{Expanded, raise, unsupported};
use exnative_syntax::term::Term;
use std::collections::BTreeMap;

fn call(name: &str, args: Vec<Term>) -> Term {
    Term::call(Term::atom(name), Term::list(vec![]), Term::list(args))
}

fn quote(body: Term, generated: bool) -> Term {
    let mut opts = vec![("do", body)];
    if generated {
        opts.insert(0, ("generated", Term::atom("true")));
    }
    call("quote", vec![Term::keywords(opts)])
}

fn branch(condition: &str, value: Term) -> Term {
    call("->", vec![Term::list(vec![Term::atom(condition)]), value])
}

struct Argument {
    first: Term,
    local: Term,
}

/// Traverse the expanded guard in evaluation order. The argument's
/// temporary follows first use. Its outer version is
/// assigned later, when the ordinary macro clause is stored.
fn substitute(test: &mut Term, vars: &mut BTreeMap<String, Argument>, env: &Env) -> Expanded<()> {
    if let Some((Term::Atom(name), meta, context)) = triple(test)
        && atom(context) == Some("nil")
        && meta::get(meta, "version").is_some()
    {
        let index = vars.len();
        if !vars.contains_key(name) {
            let local = Term::call(
                Term::atom(&format!("arg{}", index + 1)),
                Term::keywords(vec![("counter", env.next_counter()?)]),
                Term::atom(env.module.as_deref().expect("guard in module")),
            );
            vars.insert(
                name.clone(),
                Argument {
                    first: test.clone(),
                    local,
                },
            );
        }
        *test = call("unquote", vec![test.clone()]);
        return Ok(());
    }
    match test {
        Term::Tuple(items) | Term::List { items, tail: None } => {
            for item in items {
                substitute(item, vars, env)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn use_locals(test: &mut Term, vars: &BTreeMap<String, Argument>) {
    if let Some((name, _, args)) = triple(test)
        && atom(name) == Some("unquote")
        && let Some([var]) = list(args)
        && let Some((Term::Atom(name), _, _)) = triple(var)
    {
        *test = vars[name].local.clone();
    } else if let Term::Tuple(items) | Term::List { items, tail: None } = test {
        for item in items {
            use_locals(item, vars);
        }
    }
}

pub(super) fn store(form: &Term, env: &Env, definitions: &mut Definitions) -> Expanded<()> {
    let Some((Term::Atom(kind), meta, args)) = triple(form) else {
        return unsupported("malformed guard definition");
    };
    let Some([clause]) = list(args) else {
        return unsupported("guard definition without a clause");
    };
    let (head, guards) = clauses::extract_guards(clause);
    let Some((Term::Atom(name), _, params)) = triple(head) else {
        return unsupported("guard without a named head");
    };
    let Some(params) = list(params) else {
        return unsupported("guard without an argument list");
    };
    let kind = if kind == "defguardp" {
        "defmacrop"
    } else {
        "defmacro"
    };
    let mut env = env.clone();
    env.line = meta::line(meta);
    let file = env.attributes.borrow_mut().take_file();
    if guards.is_empty() {
        return functions::store_definition(kind, head, None, &env, file, definitions);
    }
    if guards.len() != 1 {
        return raise("Elixir.ArgumentError");
    }
    let mut names = Vec::new();
    let mut bindings = Vec::new();
    // Validate the variables in the test without the default expressions.
    // Keep the original head for store_definition so it can build the same
    // forwarding clauses as an ordinary macro. Repeated parameters share
    // their binding and must still match in the actual macro clause.
    let (variables, _) = crate::defaults::split(params);
    for param in &variables {
        let Some((Term::Atom(name), arg_meta, context)) = triple(param) else {
            return raise("Elixir.ArgumentError");
        };
        if list(context).is_some() {
            return raise("Elixir.ArgumentError");
        }
        if atom(context) != Some("nil") {
            return unsupported("a guard parameter with a non-nil context");
        }
        names.push(name);
        // These bindings only validate the test. The actual macro
        // parameters below are where unused arguments are diagnosed.
        bindings.push(Term::call(
            Term::atom(name),
            meta::prepend(arg_meta, "generated", Term::atom("true")),
            context.clone(),
        ));
    }
    let mut checking = env.clone();
    checking.function = Some((name.clone(), names.len()));
    // The guard context numbers parameters from right to left. The
    // ordinary macro clause binds the original parameters left to right.
    bindings.reverse();
    let Term::Tuple(expanded) = clauses::def(
        meta,
        &bindings,
        &guards,
        &Term::atom("ok"),
        ExState::new(),
        checking,
    )?
    else {
        unreachable!("expanded clause")
    };
    let Some([test]) = list(&expanded[2]) else {
        return unsupported("guard without a single test");
    };
    let mut inline = test.clone();
    let mut vars = BTreeMap::new();
    substitute(&mut inline, &mut vars, &env)?;
    let mut test = inline.clone();
    use_locals(&mut test, &vars);
    let mut lhs = Vec::new();
    let mut rhs = Vec::new();
    for name in names {
        let Some(arg) = vars.get(name) else {
            continue;
        };
        lhs.push(arg.local.clone());
        rhs.push(call("unquote", vec![arg.first.clone()]));
    }
    let assign = call("=", vec![call("{}", lhs), call("{}", rhs)]);
    let block = call("__block__", vec![assign, test]);
    let utils = Term::atom("Elixir.Kernel.Utils");
    let caller = Term::call(
        Term::atom("__CALLER__"),
        Term::keywords(vec![("counter", env.next_counter()?)]),
        utils.clone(),
    );
    let dot = call(
        ".",
        vec![Term::atom("Elixir.Macro.Env"), Term::atom("in_guard?")],
    );
    let condition = Term::call(dot, Term::list(vec![]), Term::list(vec![caller]));
    let branches = Term::list(vec![
        branch("true", quote(inline, false)),
        branch("false", quote(block, true)),
    ]);
    let choose = call(
        "case",
        vec![condition, Term::keywords(vec![("do", branches)])],
    );
    let body = Term::keywords(vec![("do", call("__block__", vec![utils, choose]))]);
    functions::store_definition(kind, head, Some(&body), &env, file, definitions)
}
