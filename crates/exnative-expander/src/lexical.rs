// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_lexical.erl (trace/2, mode/1, warn_unused_aliases/2,
// warn_unused_imports/2, warn_unused_requires/2,
// unused_imports_for_module/2 and format_error/1) and the Elixir code of
// lib/elixir/lib/kernel/lexical_tracker.ex (its state and the handlers of
// the calls and casts the expander makes), and from the Erlang code of
// lib/elixir/src/elixir_expand.erl (should_warn/3).

//! The directives of a file that went unused, as Elixir's lexical tracker
//! finds them: each `alias`, `require` and `import` registers itself to
//! be warned of, and each use of what it defined marks it used. At the
//! file's end, Elixir warns of the aliases, then the imports, then the
//! requires left unused, each sorted, with the file alone as their place.
//!
//! An alias is used when a lookup finds it. An import is used for each
//! function or macro a call dispatches to through it, and wholly when
//! anything is. A require is used when the file refers to its module at
//! compile time: a macro of it called, or it named or called outside a
//! function.

use std::collections::BTreeMap;

use exnative_syntax::term::Term;

use crate::meta::{atom, get};
use crate::quoted;
use crate::state::Env;
use crate::warnings::{self, Reason, file_warn_in_file};

/// When a module is needed: as the file compiles, or only when its code
/// runs. A compile-time reference outranks a runtime one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Compile,
    Runtime,
}

/// `mode/1`: compile time outside a function.
pub fn mode(e: &Env) -> Mode {
    if e.function.is_none() {
        Mode::Compile
    } else {
        Mode::Runtime
    }
}

/// An import's entry: the keys Elixir's tracker keeps for it, each with
/// the import's metadata, until a dispatch through it deletes them.
#[derive(Clone, Debug, Default)]
struct Import {
    /// Elixir's warn key: present when the import is to be warned of.
    warn: bool,
    /// The module's key, deleted by any dispatch through the import.
    whole: Option<Term>,
    /// A key for each function and macro an `:only` list named.
    listed: BTreeMap<(String, usize), Term>,
}

/// An alias's entry: the metadata of the `alias` that defined it, until a
/// lookup marks it used.
#[derive(Clone, Debug)]
enum AliasUse {
    Unused(Term),
    Used,
}

/// The tracker's state for a file.
#[derive(Clone, Debug, Default)]
pub struct Tracker {
    aliases: BTreeMap<String, AliasUse>,
    imports: BTreeMap<String, Import>,
    /// Each module a `require` named, with its metadata and the alias it
    /// defined with `:as`, if any.
    requires: BTreeMap<String, (Term, Option<String>)>,
    references: BTreeMap<String, Mode>,
    pub(crate) sites: AliasSites,
}

/// Alias resolutions in one input file, before expansion erases their
/// spelling. A macro may expand the same argument under different aliases.
/// In that case a position does not identify a unique module.
#[derive(Clone, Debug, Default)]
pub struct AliasSites(BTreeMap<(usize, usize), Option<String>>);

impl AliasSites {
    fn record(&mut self, meta: &Term, module: &str) {
        use exnative_syntax::term::Integer;
        // Quoted aliases carry a hygiene annotation. Their coordinates
        // can belong to the macro definition or its invocation.
        if get(meta, "alias").is_some() || crate::meta::is_true(meta, "generated") {
            return;
        }
        let Some(Term::Integer(Integer::Small(column))) = get(meta, "column") else {
            return;
        };
        let line = crate::meta::line(meta);
        if line > 0 && *column > 0 {
            self.0
                .entry((line as usize, *column as usize))
                .and_modify(|prior| {
                    if prior.as_deref() != Some(module) {
                        *prior = None;
                    }
                })
                .or_insert_with(|| Some(module.to_owned()));
        }
    }
}

impl crate::Expansion {
    /// Keep the roles from source, including value arguments that expansion
    /// turns into ordinary atoms. Only a traced alias can change a binding.
    pub fn resolve_aliases(&self, refs: &mut [exnative_syntax::aliases::Reference]) {
        let Self::Modules { aliases, .. } = self else {
            return;
        };
        for reference in refs {
            if reference.role.traced()
                && !reference.typespec
                && !reference.template
                && let Some(resolution) = aliases.0.get(&(reference.line, reference.column))
            {
                if let Some(module) = resolution {
                    reference.module = Ok(module.clone());
                    reference.assumed = false;
                } else {
                    reference.assumed = true;
                }
            }
        }
    }
}

/// Preserve the source site independently of the dependency tracker,
/// which omits references inside patterns and guards.
pub(crate) fn source_alias(meta: &Term, module: &str, e: &Env) {
    e.tracker.borrow_mut().sites.record(meta, module);
    alias_reference(module, e);
}

impl Tracker {
    /// `warn_alias/4`: an alias to warn of unless a lookup used it.
    pub fn warn_alias(&mut self, meta: &Term, alias: &str) {
        if !matches!(self.aliases.get(alias), Some(AliasUse::Used)) {
            self.aliases
                .insert(alias.to_owned(), AliasUse::Unused(meta.clone()));
        }
    }

    /// `alias_dispatch/2`: a lookup found the alias.
    pub fn alias_dispatch(&mut self, alias: &str) {
        self.aliases.insert(alias.to_owned(), AliasUse::Used);
    }

    /// `add_import/5`: a new entry for `module`'s import, replacing any
    /// before it, with a key for each function `only` names.
    pub fn add_import(&mut self, module: &str, only: &[(String, usize)], meta: &Term, warn: bool) {
        let listed = only
            .iter()
            .map(|pair| (pair.clone(), meta.clone()))
            .collect();
        let entry = Import {
            warn,
            whole: Some(meta.clone()),
            listed,
        };
        self.imports.insert(module.to_owned(), entry);
    }

    /// `warn_import/2`: `module`'s import is to be warned of.
    pub fn warn_import(&mut self, module: &str) {
        self.imports.entry(module.to_owned()).or_default().warn = true;
    }

    /// `import_quoted/4`: a quoted call that records `module`'s imports of
    /// `name` at `arities`, which uses them, with no reference.
    pub fn import_quoted(&mut self, module: &str, name: &str, arities: &[usize]) {
        if let Some(entry) = self.imports.get_mut(module) {
            entry.whole = None;
            for arity in arities {
                entry.listed.remove(&(name.to_owned(), *arity));
            }
        }
    }

    /// `import_dispatch/4`: a call that dispatched through `module`'s
    /// import to `name/arity`.
    pub fn import_dispatch(&mut self, module: &str, name: &str, arity: usize, mode: Mode) {
        if let Some(entry) = self.imports.get_mut(module) {
            entry.whole = None;
            entry.listed.remove(&(name.to_owned(), arity));
        }
        self.remote_dispatch(module, mode);
    }

    /// `warn_require/4`: a require to warn of unless used.
    pub fn warn_require(&mut self, meta: &Term, module: &str, alias: Option<String>) {
        self.requires
            .insert(module.to_owned(), (meta.clone(), alias));
    }

    /// `remote_dispatch/3` and `add_reference/3`.
    pub fn remote_dispatch(&mut self, module: &str, mode: Mode) {
        match mode {
            Mode::Compile => {
                self.references.insert(module.to_owned(), Mode::Compile);
            }
            Mode::Runtime => {
                self.references
                    .entry(module.to_owned())
                    .or_insert(Mode::Runtime);
            }
        }
    }
}

/// `elixir_expand:should_warn/3`: whether a directive with the expanded
/// options `opts` registers itself: as `warn:` says, or unless a macro
/// wrote it (its metadata holds a `context`).
pub fn should_warn(meta: &Term, opts: &[Term]) -> bool {
    let warn = opts.iter().find_map(|item| match item {
        Term::Tuple(pair) if pair.len() == 2 && atom(&pair[0]) == Some("warn") => Some(&pair[1]),
        _ => None,
    });
    match warn.and_then(atom) {
        Some("false") => false,
        Some("true") => true,
        _ => get(meta, "context").is_none(),
    }
}

/// `trace/2` of `{alias_reference, Meta, Module}`: a module named outside
/// a directive, needed at compile time outside a function and at runtime
/// in one, outside its patterns and guards.
pub fn alias_reference(module: &str, e: &Env) {
    let mode = match (&e.function, e.context) {
        (None, _) => Mode::Compile,
        (Some(_), crate::state::Context::None) => Mode::Runtime,
        _ => return,
    };
    e.tracker.borrow_mut().remote_dispatch(module, mode);
}

/// `{imported_macro, ...}` for one of Kernel's macros that the expander
/// expands itself, such as `def`: a dispatch through the import that gives
/// it, at compile time.
pub fn kernel_macro(name: &str, arity: usize, e: &Env) {
    let receiver = e
        .macros
        .iter()
        .find(|(_, set)| set.iter().any(|(n, a)| n == name && *a == arity));
    if let Some((module, _)) = receiver {
        e.tracker
            .borrow_mut()
            .import_dispatch(module, name, arity, Mode::Compile);
    }
}

/// Erlang's `MAP_SMALL_MAP_LIMIT`.
const SMALL_MAP: usize = 32;

/// `warn_unused_aliases/2`, `warn_unused_imports/2` and
/// `warn_unused_requires/2`, in that order, at the end of a file that
/// compiled.
pub fn warn_unused(e: &Env) {
    let tracker = e.tracker.borrow().clone();
    for (alias, entry) in &tracker.aliases {
        if let AliasUse::Unused(meta) = entry {
            let message = quoted::inspect_atom(alias).map(|alias| format!("unused alias {alias}"));
            warn(meta, e, Reason::UnusedAlias, message);
        }
    }
    for (module, entry) in tracker.imports.iter().filter(|(_, entry)| entry.warn) {
        let Some(name) = quoted::inspect_atom(module) else {
            warnings::unsupported(e, "a warning whose message the expander cannot word yet");
            continue;
        };
        if let Some(meta) = &entry.whole {
            warn(
                meta,
                e,
                Reason::UnusedImport,
                Some(format!("unused import {name}")),
            );
            continue;
        }
        // The keys left after the warn key's removal, which Erlang walks
        // in hash order beyond 32.
        if entry.listed.len() + 1 > SMALL_MAP && entry.listed.len() > 1 {
            warnings::unsupported(
                e,
                "warnings of unused imports from a map of more than 32 keys, in its hash order",
            );
        }
        for ((function, arity), meta) in &entry.listed {
            let message = format!("unused import {name}.{function}/{arity}");
            warn(meta, e, Reason::UnusedImport, Some(message));
        }
    }
    for (module, (meta, alias)) in &tracker.requires {
        if tracker.references.get(module) == Some(&Mode::Compile) {
            continue;
        }
        let suffix = match alias {
            None => "",
            Some(alias) if matches!(tracker.aliases.get(alias), Some(AliasUse::Used)) => {
                " (convert it to an alias instead)"
            }
            Some(_) => " (the alias is also unused)",
        };
        let message =
            quoted::inspect_atom(module).map(|module| format!("unused require {module}{suffix}"));
        warn(meta, e, Reason::UnusedRequire, message);
    }
}

/// `elixir_errors:file_warn/4` with the file alone, as these warnings are.
fn warn(meta: &Term, e: &Env, reason: Reason, message: Option<String>) {
    match message {
        Some(message) => file_warn_in_file(meta, e, reason, message),
        None => warnings::unsupported(e, "a warning whose message the expander cannot word yet"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_alias_site_must_have_one_unambiguous_source_resolution() {
        let meta = Term::keywords(vec![("line", Term::int(2)), ("column", Term::int(3))]);
        let mut aliases = AliasSites::default();
        for flag in ["generated", "alias"] {
            aliases.record(
                &crate::meta::prepend(&meta, flag, Term::atom("true")),
                "Generated",
            );
        }
        assert!(aliases.0.is_empty());
        aliases.record(&meta, "One");
        aliases.record(&meta, "One");
        assert_eq!(aliases.0[&(2, 3)].as_deref(), Some("One"));
        aliases.record(&meta, "Two");
        aliases.record(&meta, "One");
        assert_eq!(aliases.0[&(2, 3)], None);
    }
}
