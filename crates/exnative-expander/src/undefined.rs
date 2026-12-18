// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Elixir code of Elixir's
// lib/elixir/lib/module/types.ex (infer/7, undefined_function!/5,
// warn_unused_def/5, min_reachable_default/5 and format_error/1's
// undefined_function, unused_def and unused_args clauses) and
// lib/elixir/lib/module/types/expr.ex (the order of_expr/5 visits
// expressions in, and the ones it visits again).

//! The local calls that have neither a definition nor an import, which
//! Elixir's type checker finds once a module is expanded: each is a
//! module error at the call, logged for the module to fail at its end.
//! Imported calls are remote calls by then, so a local call left in an
//! expanded definition names a function of the module.
//!
//! The checker visits the public definitions in order, and a definition a
//! local call reaches as the call is visited, once; then the private
//! definitions no public one reached, last first, warning that each is
//! unused as it comes to it. Within a definition it
//! visits each clause's body (heads hold patterns and guards, which make no
//! local calls) in the order the code runs: a call before its arguments,
//! `try`'s `else` after its `do`, a comprehension's `:reduce` or `:into`
//! before its body. It visits some expressions again to refine their types,
//! and logs their undefined calls each time: a `case`'s subject before each
//! clause's body and once more at its end, a `cond`'s conditions, a
//! `with`'s sources (`Mode`).

use std::collections::{BTreeMap, BTreeSet};

use exnative_syntax::term::{Integer, Term};

use crate::meta::{atom, list, triple};
use crate::quoted;
use crate::state::Env;
use crate::warnings::{Reason, file_warn};
use crate::{Expanded, module_error, unsupported, worded};

/// The functions the compiler generates, which a local call cannot reach.
const GENERATED: &[(&str, usize)] = &[
    ("__info__", 1),
    ("behaviour_info", 1),
    ("module_info", 0),
    ("module_info", 1),
];

/// Logs a module error for each local call of `module`'s definitions,
/// `(name, arity, kind, meta, clauses)`, that no definition with clauses
/// answers, and warns of each private definition no public one reaches
/// (`warn_unused_def/5`), in the order Elixir's type checker finds them.
pub(crate) fn check<'a>(
    module: &str,
    definitions: impl Iterator<Item = (&'a str, usize, &'a str, &'a Term, &'a [Term])>,
    used_private: &BTreeSet<(String, usize)>,
    e: &Env,
) -> Expanded<()> {
    let mut metas = BTreeMap::new();
    let definitions: BTreeMap<(String, usize), (&str, &[Term])> = definitions
        .filter(|(.., clauses)| !clauses.is_empty())
        .map(|(name, arity, kind, meta, clauses)| {
            metas.insert((name.to_owned(), arity), meta);
            ((name.to_owned(), arity), (kind, clauses))
        })
        .collect();
    let mut walk = Walk {
        definitions: &definitions,
        visited: BTreeSet::new(),
        module,
        e,
        probe: None,
    };
    for (key, (kind, _)) in &definitions {
        if matches!(*kind, "def" | "defmacro") {
            walk.definition(key)?;
        }
    }
    // Then the private definitions expansion used, a private macro a call
    // ran, and what they reach.
    for key in used_private {
        if definitions.contains_key(key) {
            walk.definition(key)?;
        }
    }
    // What the public definitions reached is used; a private definition
    // reached only from one that is not is unused too.
    let used = walk.visited.clone();
    for (key, (kind, _)) in definitions.iter().rev() {
        if !matches!(*kind, "def" | "defmacro") {
            if let Some(meta) = metas.get(key) {
                warn_unused_def(key, kind, meta, &used, e);
            }
            walk.definition(key)?;
        }
    }
    Ok(())
}

/// `warn_unused_def/5`, warned of at the definition, in the module: not
/// of one a macro or a default made (`context`), and of one with
/// defaults by the fewest arguments a call gives it
/// (`min_reachable_default/5`).
fn warn_unused_def(
    key: &(String, usize),
    kind: &str,
    meta: &Term,
    used: &BTreeSet<(String, usize)>,
    e: &Env,
) {
    if crate::meta::get(meta, "context").is_some() || crate::meta::is_true(meta, "from_super") {
        return;
    }
    let (name, arity) = key;
    let defaults = match crate::meta::get(meta, "defaults") {
        Some(Term::Integer(exnative_syntax::term::Integer::Small(n))) => *n as usize,
        _ => 0,
    };
    let unused_def = || {
        let what = if kind == "defmacrop" {
            "macro"
        } else {
            "function"
        };
        let message = format!("{what} {name}/{arity} is unused");
        file_warn(meta, e, Reason::UnusedDef, message);
    };
    if defaults == 0 {
        if !used.contains(key) {
            unused_def();
        }
        return;
    }
    let min = arity - defaults;
    let reached = (min..=*arity).find(|given| used.contains(&(name.clone(), *given)));
    let message = match reached {
        None => return unused_def(),
        Some(given) if given == min => return,
        Some(given) if given == *arity => format!(
            "default values for the optional arguments in the private function {name}/{arity} are never used"
        ),
        Some(given) if arity - given == 1 => format!(
            "the default value for the last optional argument in the private function {name}/{arity} is never used"
        ),
        Some(given) => format!(
            "the default values for the last {} optional arguments in the private function {name}/{arity} are never used",
            arity - given
        ),
    };
    file_warn(meta, e, Reason::UnusedArgs, message);
}

/// The type checker's `reverse_arrow` as it visits an expression. A `case`
/// or `cond` visits its subject or condition first in `Cache`, then again
/// in `Use`, where `cond`, `fn`, `try`, `receive`, `for` and `with`
/// return what they cached rather than being visited again.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Plain,
    Cache,
    Use,
}

type Definitions<'a> = BTreeMap<(String, usize), (&'a str, &'a [Term])>;

struct Walk<'a, 'd> {
    definitions: &'d Definitions<'a>,
    visited: BTreeSet<(String, usize)>,
    module: &'d str,
    e: &'d Env,
    /// While probing, whether an undefined call was found; nothing is
    /// logged and no definition is visited.
    probe: Option<bool>,
}

impl Walk<'_, '_> {
    /// A definition's clause bodies, the first time it is reached.
    fn definition(&mut self, key: &(String, usize)) -> Expanded<()> {
        if !self.visited.insert(key.clone()) {
            return Ok(());
        }
        let Some((_, clauses)) = self.definitions.get(key) else {
            return Ok(());
        };
        for clause in *clauses {
            match clause {
                Term::Tuple(parts) if parts.len() == 4 => self.expr(&parts[3], Mode::Plain)?,
                _ => return unsupported("a definition's clause of another shape"),
            }
        }
        Ok(())
    }

    /// `local_handler`: a defined function is visited, any other logged.
    fn local(&mut self, name: &str, arity: usize, meta: &Term) -> Expanded<()> {
        let key = (name.to_owned(), arity);
        if let Some((kind, _)) = self.definitions.get(&key) {
            if matches!(*kind, "defmacro" | "defmacrop") {
                // Macro calls that could expand already did so. A remaining
                // local call saw no macro at its point of definition.
                if let Some(found) = self.probe.as_mut() {
                    *found = true;
                    return Ok(());
                }
                let message = format!("cannot invoke macro {name}/{arity} before its definition");
                return module_error(
                    meta,
                    self.e,
                    worded("incorrect_dispatch", message).at_identifier(name),
                );
            }
            return match self.probe {
                Some(_) => Ok(()),
                None => self.definition(&key),
            };
        }
        if let Some(found) = self.probe.as_mut() {
            *found = true;
            return Ok(());
        }
        let message = if GENERATED.contains(&(name, arity)) {
            Some(format!(
                "undefined function {name}/{arity} (this function is auto-generated by the \
                 compiler and must always be called as a remote, as in __MODULE__.{name}/{arity})"
            ))
        } else {
            quoted::to_string(&Term::atom(self.module)).map(|module| {
                format!(
                    "undefined function {name}/{arity} (expected {module} to define such a \
                     function or for it to be imported, but none are available)"
                )
            })
        };
        module_error(
            meta,
            self.e,
            worded("undefined_function", message).at_identifier(name),
        )
    }

    fn all(&mut self, terms: &[Term], mode: Mode) -> Expanded<()> {
        terms.iter().try_for_each(|term| self.expr(term, mode))
    }

    /// The bodies of `->` clauses.
    fn bodies(&mut self, clauses: Option<&Term>, mode: Mode) -> Expanded<()> {
        for (_, body) in arrows(clauses)? {
            self.expr(body, mode)?;
        }
        Ok(())
    }

    fn expr(&mut self, term: &Term, mode: Mode) -> Expanded<()> {
        match term {
            Term::List { items, tail } => {
                self.all(items, mode)?;
                tail.as_deref().map_or(Ok(()), |tail| self.expr(tail, mode))
            }
            Term::Tuple(items) => match triple(term) {
                Some((Term::Atom(name), meta, args)) => match list(args) {
                    Some(args) => self.form(name, meta, args, mode),
                    // A variable.
                    None => Ok(()),
                },
                // A remote or anonymous call: the callee, then the arguments.
                Some((callee @ Term::Tuple(_), _, args)) => {
                    self.expr(callee, mode)?;
                    self.expr(args, mode)
                }
                _ => self.all(items, mode),
            },
            _ => Ok(()),
        }
    }

    fn form(&mut self, name: &str, meta: &Term, args: &[Term], mode: Mode) -> Expanded<()> {
        let cached = mode == Mode::Use;
        match (name, args) {
            // The pattern makes no calls.
            ("=", [_, right]) => self.expr(right, mode),
            ("case", [subject, opts]) => {
                let clauses = arrows(keyword(opts, "do"))?;
                if cached {
                    // Visited again, a case reuses the clauses it cached and
                    // visits what their types call for: declined when that
                    // could log an error.
                    let mut probe = Walk {
                        definitions: self.definitions,
                        visited: BTreeSet::new(),
                        module: self.module,
                        e: self.e,
                        probe: Some(false),
                    };
                    probe.expr(subject, Mode::Plain)?;
                    probe.bodies(keyword(opts, "do"), Mode::Plain)?;
                    return match probe.probe {
                        Some(true) => unsupported(
                            "an undefined local call in a case the type checker visits again",
                        ),
                        _ => Ok(()),
                    };
                }
                self.expr(subject, Mode::Cache)?;
                for (_, body) in clauses {
                    self.expr(subject, Mode::Use)?;
                    self.expr(body, mode)?;
                }
                self.expr(subject, Mode::Use)
            }
            ("cond", [opts]) if !cached => {
                let clauses = arrows(keyword(opts, "do"))?;
                let heads: Vec<(&Term, &Term)> = clauses
                    .iter()
                    .map(|(heads, body)| match list(heads) {
                        Some([head]) => Ok((head, *body)),
                        _ => unsupported("a cond clause of another shape"),
                    })
                    .collect::<Expanded<_>>()?;
                // Each condition is visited, then visited again for what is
                // true after it, its branch, and again for what is false
                // after it unless it is the last. `cond do c -> a; true -> b
                // end`, which Elixir visits apart, logs the same, since its
                // last condition is an atom.
                let last = heads.len().saturating_sub(1);
                for (index, (head, body)) in heads.iter().enumerate() {
                    self.expr(head, Mode::Cache)?;
                    self.expr(head, Mode::Use)?;
                    self.expr(body, mode)?;
                    if index < last {
                        self.expr(head, Mode::Use)?;
                    }
                }
                Ok(())
            }
            ("receive", [opts]) if !cached => {
                for (key, value) in pairs(opts) {
                    match key {
                        "do" => self.bodies(Some(value), mode)?,
                        "after" => {
                            for (timeout, body) in arrows(Some(value))? {
                                self.all(list(timeout).unwrap_or_default(), mode)?;
                                self.expr(body, mode)?;
                            }
                        }
                        _ => return unsupported("a receive option of another kind"),
                    }
                }
                Ok(())
            }
            ("try", [opts]) if !cached => {
                let opts = pairs(opts);
                let block = |key| opts.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
                if let Some(body) = block("do") {
                    self.expr(body, mode)?;
                }
                self.bodies(block("else"), mode)?;
                for (key, value) in &opts {
                    if matches!(*key, "rescue" | "catch") {
                        self.bodies(Some(value), mode)?;
                    }
                }
                block("after").map_or(Ok(()), |after| self.expr(after, mode))
            }
            ("fn", clauses) if !cached => self.bodies(Some(&Term::list(clauses.to_vec())), mode),
            ("for", [qualifiers @ .., opts]) if !cached => {
                for qualifier in qualifiers {
                    match generator(qualifier) {
                        Some(source) => self.expr(source, mode)?,
                        None => self.expr(qualifier, mode)?,
                    }
                }
                let opts = pairs(opts);
                let block = |key| opts.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
                if let Some(reduce) = block("reduce") {
                    self.expr(reduce, mode)?;
                    return self.bodies(block("do"), mode);
                }
                if let Some(into) = block("into") {
                    self.expr(into, mode)?;
                }
                block("do").map_or(Ok(()), |body| self.expr(body, mode))
            }
            ("with", [clauses @ .., opts]) if !cached => {
                for clause in clauses {
                    match named(clause) {
                        Some(("<-", [_, source])) => {
                            self.expr(source, Mode::Cache)?;
                            self.expr(source, Mode::Use)?;
                        }
                        _ => self.expr(clause, mode)?,
                    }
                }
                let opts = pairs(opts);
                let block = |key| opts.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
                if let Some(body) = block("do") {
                    self.expr(body, mode)?;
                }
                self.bodies(block("else"), mode)
            }
            ("cond" | "receive" | "try" | "fn" | "for" | "with", _) if cached => Ok(()),
            ("<<>>", segments) => {
                for segment in segments {
                    match named(segment) {
                        Some(("::", [value, spec])) => {
                            self.expr(value, mode)?;
                            self.sizes(spec, mode)?;
                        }
                        Some(("::", _)) => {
                            return unsupported("a bitstring segment of another shape");
                        }
                        _ => self.expr(segment, mode)?,
                    }
                }
                Ok(())
            }
            ("super", args) => {
                if self.probe.is_none()
                    && let Some(target) = crate::reachable::super_target(name, meta)
                {
                    self.definition(&(target.to_owned(), args.len()))?;
                }
                self.all(args, mode)
            }
            ("&", [slash]) => match local_capture(slash) {
                Some((name, arity, meta)) => self.local(name, arity, meta),
                // A remote capture names no local function.
                None => Ok(()),
            },
            (
                "__block__" | "{}" | "%{}" | "%" | "|" | "." | "^" | "->" | "when" | "<-" | "::",
                _,
            ) => self.all(args, mode),
            _ => {
                self.local(name, args.len(), meta)?;
                self.all(args, mode)
            }
        }
    }

    /// The expressions in a segment's `size(...)`.
    fn sizes(&mut self, spec: &Term, mode: Mode) -> Expanded<()> {
        match triple(spec) {
            Some((Term::Atom(name), _, args)) => match (name.as_str(), list(args)) {
                ("size", Some(args)) => self.all(args, mode),
                ("-" | "*", Some(args)) => args.iter().try_for_each(|arg| self.sizes(arg, mode)),
                _ => Ok(()),
            },
            _ => Ok(()),
        }
    }
}

/// The heads and bodies of `->` clauses.
fn arrows(clauses: Option<&Term>) -> Expanded<Vec<(&Term, &Term)>> {
    clauses
        .and_then(list)
        .unwrap_or_default()
        .iter()
        .map(|clause| match triple(clause) {
            Some((Term::Atom(arrow), _, args)) if arrow == "->" => match list(args) {
                Some([heads, body]) => Ok((heads, body)),
                _ => unsupported("a clause of another shape"),
            },
            _ => unsupported("a clause of another shape"),
        })
        .collect()
}

/// A form's name and arguments.
fn named(term: &Term) -> Option<(&str, &[Term])> {
    let (name, _, args) = triple(term)?;
    Some((atom(name)?, list(args)?))
}

/// `{:<-, _, [pattern, source]}`, alone or in a bitstring generator.
fn generator(term: &Term) -> Option<&Term> {
    let (Term::Atom(name), _, args) = triple(term)? else {
        return None;
    };
    match (name.as_str(), list(args)?) {
        ("<-", [_, source]) => Some(source),
        ("<<>>", [inner]) => generator(inner),
        _ => None,
    }
}

/// `&fun/arity` of a local function: its name, arity and metadata.
fn local_capture(slash: &Term) -> Option<(&str, usize, &Term)> {
    let (Term::Atom(slash_name), _, parts) = triple(slash)? else {
        return None;
    };
    let [fun, Term::Integer(Integer::Small(arity))] = list(parts)? else {
        return None;
    };
    let (Term::Atom(name), meta, _) = triple(fun)? else {
        return None;
    };
    let arity = usize::try_from(*arity).ok()?;
    (slash_name == "/").then_some((name.as_str(), arity, meta))
}

/// A keyword list's pairs, in order.
fn pairs(opts: &Term) -> Vec<(&str, &Term)> {
    list(opts)
        .unwrap_or_default()
        .iter()
        .filter_map(|pair| match pair {
            Term::Tuple(items) if items.len() == 2 => Some((atom(&items[0])?, &items[1])),
            _ => None,
        })
        .collect()
}

fn keyword<'t>(opts: &'t Term, key: &str) -> Option<&'t Term> {
    pairs(opts)
        .into_iter()
        .find(|(k, _)| *k == key)
        .map(|(_, v)| v)
}
