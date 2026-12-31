// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir.hrl (the elixir_ex record),
// lib/elixir/src/elixir_env.erl and lib/elixir/src/elixir_module.erl
// (next_counter/1).

//! The two states expansion threads through every form, as Elixir's does:
//! the expansion state (Elixir's `#elixir_ex{}` record), which holds the
//! variables and their versions, and the environment (`Macro.Env`), which
//! holds the module, the function and the context.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use exnative_syntax::term::Term;

use crate::attributes::Attributes;
use crate::cycles::Cycles;
use crate::definitions::Contract;
use crate::kernel::{KERNEL_FUNCTIONS, KERNEL_MACROS};
use crate::lexical::Tracker;
use crate::unused::Unused;
use crate::warnings::Warnings;
use crate::{Diagnostic, Expanded, unsupported};

/// A variable: its name and its context (`meta::var_context`).
pub type Var = (String, crate::meta::VarContext);

/// Variables and the version each was last given.
pub type Vars = BTreeMap<Var, i64>;

/// What a match may read: Elixir's `prematch` field.
#[derive(Clone, Debug, PartialEq)]
pub enum Prematch {
    /// Outside a match.
    None,
    /// Inside the argument of a pin, `^`.
    Pin,
    /// Inside a match: the variables defined before it and the version
    /// counter as it began. A variable whose version is lower is defined
    /// again by the match rather than matched against, and what the
    /// match's variables depend on (`cycles.rs`).
    Match {
        read: Vars,
        version: i64,
        cycles: Cycles,
    },
    /// Inside the size of a bitstring segment in a pattern, expanded as a
    /// guard: the variables before the match, and those before the
    /// bitstring (`original`). A size may read a variable the pattern
    /// defined before it, but not one from outside the pattern unpinned.
    Bitsize { read: Vars, original: Vars },
}

/// Elixir's `#elixir_ex{}`: the expansion state.
#[derive(Clone, Debug)]
pub struct ExState {
    /// Whether `__CALLER__` may be read: in the clauses of a macro.
    pub caller: bool,
    pub prematch: Prematch,
    /// Every variable defined so far, with its current version.
    pub read: Vars,
    /// The variables made available but not yet readable, or `None` for
    /// Elixir's `false`: within a call's arguments, or a pattern's `=`.
    pub write: Option<Vars>,
    /// The next version to give a variable or a case-like construct.
    pub version: i64,
    /// Whether `__STACKTRACE__` may be read: in `catch` and `rescue`.
    pub stacktrace: bool,
    /// The variables defined and whether each was read (crate::unused).
    pub unused: Unused,
}

impl ExState {
    /// `elixir_env:env_to_ex/1` for an environment without variables.
    pub fn new() -> Self {
        Self {
            caller: false,
            prematch: Prematch::None,
            read: Vars::new(),
            write: None,
            version: 0,
            stacktrace: false,
            unused: Unused::new(),
        }
    }

    /// `elixir_env:reset_read/2`: this state's writes with `before`'s reads.
    pub fn reset_read(mut self, before: &ExState) -> Self {
        self.read = before.read.clone();
        self
    }

    /// `elixir_env:prepare_write/2`: outside a match or guard, the reads
    /// become the writes, so that what a call's arguments define is kept.
    pub fn prepare_write(self, e: &Env) -> Self {
        match e.context {
            Context::None => self.prepare_write_always(),
            _ => self,
        }
    }

    /// `elixir_env:prepare_write/1`.
    pub fn prepare_write_always(mut self) -> Self {
        self.write = Some(self.read.clone());
        self
    }

    /// `elixir_env:close_write/2`: the writes become readable, and merge
    /// into the writes of `upper`, if it has any.
    pub fn close_write(mut self, upper: &ExState) -> Self {
        let written = self.write.take().unwrap_or_default();
        self.write = upper
            .write
            .as_ref()
            .map(|upper_write| merge_vars(upper_write.clone(), &written));
        self.read = written;
        self
    }
}

impl Default for ExState {
    fn default() -> Self {
        Self::new()
    }
}

/// `elixir_env:merge_vars/2`: every variable at the higher of its versions.
pub fn merge_vars(mut into: Vars, other: &Vars) -> Vars {
    for (var, &version) in other {
        let entry = into.entry(var.clone()).or_insert(version);
        if *entry < version {
            *entry = version;
        }
    }
    into
}

/// A module's public functions, sorted.
pub type Exports = Rc<Vec<(String, usize)>>;

/// Imports: each module with the functions or macros imported from it.
pub type Imports = Rc<Vec<(String, Exports)>>;

/// `elixir_dispatch:default_functions/0` and `default_macros/0`: Kernel's.
fn kernel_imports(table: &[(&str, usize)]) -> Imports {
    let set = table
        .iter()
        .map(|&(name, arity)| (name.to_owned(), arity))
        .collect();
    Rc::new(vec![("Elixir.Kernel".to_owned(), Rc::new(set))])
}

/// Where an expression is: Elixir's `context` field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Context {
    None,
    Match,
    Guard,
}

/// Definitions emitted dynamically by module-body expressions (`Enum.reduce`,
/// `Enum.each`, `for` with `case`, etc.) during compile-time evaluation.
#[derive(Debug, Default)]
pub(crate) struct GeneratedDefs {
    pub(crate) envs: Vec<Env>,
    /// Environment index, quoted definition and the @file at execution time.
    pub(crate) forms: Vec<(usize, Term, Option<Term>)>,
}

/// Shared per-body compile-time evaluation state, kept behind one `Rc` so
/// passing `Env` by value stays compact on constrained Wasm debug stacks.
#[derive(Debug, Default)]
pub(crate) struct BodyEval {
    pub(crate) bindings: RefCell<exnative_eval::value::Bindings>,
    pub(crate) generated_defs: RefCell<GeneratedDefs>,
    pub(crate) created_modules: RefCell<Vec<(String, Term, i64)>>,
}

/// The parts of `Macro.Env` that expansion reads so far.
#[derive(Clone, Debug)]
pub struct Env {
    /// The module being defined, as its atom's text.
    pub module: Option<String>,
    pub file: Rc<str>,
    /// Explicit compilation root for relative kept files in quoted code.
    pub(crate) cwd: Option<std::rc::Rc<std::path::Path>>,
    /// Relative to the Mix application compiling the current source.
    pub relative_file: Rc<str>,
    /// The package compiling this module, even when a definition keeps
    /// its macro provider's source location.
    pub(crate) compiling_app: Option<Rc<str>>,
    pub line: i64,
    /// Remember unquote in a definition before evaluating its template.
    pub(crate) definition_has_unquote: bool,
    /// The function being defined, as a name and an arity.
    pub function: Option<(String, usize)>,
    pub context: Context,
    /// Nested callbacks from the evaluator into Macro.expand/2. These
    /// can span several independently loaded evaluator programs.
    pub(crate) macro_expand_depth: usize,
    /// The modules required, sorted: Elixir's default, Application and
    /// Kernel, and those `require` adds.
    pub requires: Rc<Vec<String>>,
    /// The aliases `alias` and `require ..., as:` define, each the module
    /// an alias's atom stands for, in Elixir's order.
    pub aliases: Rc<Vec<(String, String)>>,
    /// An alias installed by a macro is also visible to quoted references
    /// with that invocation counter, even after a caller alias shadows it.
    pub macro_aliases: Rc<Vec<(String, Term, String)>>,
    /// The modules the file defined before the one being defined, which
    /// are loaded when it compiles, each with its public functions when
    /// the expander expanded it; its macros are in its payload, in
    /// `compiled`.
    pub loaded: Rc<BTreeMap<String, Option<Exports>>>,
    pub(crate) queries: Option<Rc<crate::project::Queries>>,
    pub(crate) config_env: Option<Box<(String, String)>>,
    pub(crate) settings: Option<Rc<crate::settings::Settings>>,
    /// The functions and the macros imported, `functions` and `macros`:
    /// each module with the set it imports from, the latest import first.
    pub functions: Imports,
    pub macros: Imports,
    /// The imported functions and macros the module's functions call,
    /// each with the module it comes from, which a local definition of
    /// the same name and arity conflicts with
    /// (`elixir_import:record/4`), shared by every environment of the
    /// module.
    pub imported: Rc<RefCell<BTreeMap<(String, usize), String>>>,
    /// The modules the top level defined so far, `context_modules`, each
    /// added as its `defmodule` expands.
    pub context_modules: Rc<Vec<String>>,
    /// The module's counter, `elixir_module:next_counter/1`'s, which every
    /// macro expansion and every capture's argument advances, shared by
    /// every environment of the module.
    pub counter: Rc<Cell<i64>>,
    /// The attributes of the module being defined, shared by every
    /// environment of the module (crate::attributes).
    pub attributes: Rc<RefCell<Attributes>>,
    /// Versioned variables and sidecars shared by expressions within this body.
    pub(crate) body_eval: Rc<BodyEval>,
    /// The payloads of the modules the file defined before, whose macros a
    /// call reaches (crate::macros).
    /// During project discovery a protocol can validate defimpl before
    /// its finite set of targets is known to the evaluator.
    pub(crate) discovering: bool,
    pub(crate) protocols: Rc<BTreeMap<String, Rc<Contract>>>,
    pub compiled: Rc<BTreeMap<String, Rc<Term>>>,
    /// The fields of the module being defined once its `defstruct` ran
    /// (crate::defstruct), shared by every environment of the module.
    pub struct_fields: Rc<RefCell<Option<Vec<crate::defstruct::Field>>>>,
    /// What its derive of Inspect shows of that struct.
    pub(crate) derived_inspect: Rc<RefCell<Option<crate::derived_inspect::DerivedInspect>>>,
    /// Structs in enclosing modules whose defstruct has already run,
    /// before the parent module has a completed payload.
    pub(crate) enclosing_structs: Rc<BTreeMap<String, Vec<crate::defstruct::Field>>>,
    /// The module's definitions stored so far, whose
    /// macros a later local call reaches, shared by every environment of
    /// the module.
    pub(crate) defined: crate::functions::SharedDefinitions,
    pub(crate) overrides: Rc<RefCell<crate::definitions::overridable::Overrides>>,
    /// The module's private macros a call ran, which count as used
    /// (`used_private`), shared by every environment of the module.
    pub used_private: Rc<RefCell<BTreeSet<(String, usize)>>>,
    /// The errors logged in the module so far, which fail it at its end
    /// (`elixir_errors:module_error/4`), shared by every environment of
    /// the module.
    pub errors: Rc<RefCell<Vec<Diagnostic>>>,
    /// The warnings the file emitted so far, in Elixir's order, shared by
    /// every environment of the file (crate::warnings).
    pub warnings: Rc<RefCell<Warnings>>,
    /// Which directives the file used, for the warnings of those it did
    /// not, shared by every environment of the file (crate::lexical).
    pub tracker: Rc<RefCell<Tracker>>,
    /// What reads the files `Code.require_file/2` requires, when the
    /// expander's caller gives one (crate::require_file).
    pub loader: Option<Loader>,
    /// Extra host callbacks provided for isolated manifest expansion.
    pub host: Option<ExtraHost>,
    /// The independent library available to expressions run at compile time.
    pub library: crate::library::Library,
    /// The files being required, the latest last, none of which is
    /// required again while it is.
    pub requiring: Rc<Vec<String>>,
}

/// Reads the source of a file `Code.require_file/2` requires, by the path
/// the requiring file resolves: those the expander's caller lets it read,
/// `None` for any other.
#[derive(Clone)]
pub struct Loader(pub Rc<ReadSource>);

/// The function a `Loader` holds: a path to its source.
pub type ReadSource = dyn Fn(&str) -> Option<String>;

impl std::fmt::Debug for Loader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Loader")
    }
}

/// Extra evaluator host callbacks attached by an isolated caller (such as
/// Mix manifest evaluation).
#[derive(Clone)]
pub struct ExtraHost(pub Rc<dyn exnative_eval::Host>);

impl std::fmt::Debug for ExtraHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ExtraHost")
    }
}

impl Env {
    /// `elixir_env:new/0`, at line 1 of `file`.
    pub fn new(file: &str) -> Self {
        // Cloned lexical snapshots usually share both file names. A
        // kept quote or a new source unit can replace either independently.
        let file: Rc<str> = file.into();
        Self {
            module: None,
            file: Rc::clone(&file),
            cwd: None,
            relative_file: file,
            compiling_app: None,
            line: 1,
            definition_has_unquote: false,
            function: None,
            context: Context::None,
            macro_expand_depth: 0,
            requires: Rc::new(vec![
                "Elixir.Application".to_owned(),
                "Elixir.Kernel".to_owned(),
            ]),
            aliases: Rc::default(),
            macro_aliases: Rc::default(),
            loaded: Rc::new(BTreeMap::new()),
            queries: None,
            config_env: None,
            settings: None,
            functions: kernel_imports(KERNEL_FUNCTIONS),
            macros: kernel_imports(KERNEL_MACROS),
            imported: Rc::new(RefCell::new(BTreeMap::new())),
            context_modules: Rc::default(),
            counter: Rc::new(Cell::new(0)),
            attributes: Rc::new(RefCell::new(Attributes::default())),
            body_eval: Rc::default(),
            discovering: false,
            protocols: Rc::default(),
            compiled: Rc::new(BTreeMap::new()),
            struct_fields: Rc::new(RefCell::new(None)),
            derived_inspect: Rc::new(RefCell::new(None)),
            enclosing_structs: Rc::default(),
            defined: Default::default(),
            overrides: Default::default(),
            used_private: Rc::new(RefCell::new(BTreeSet::new())),
            errors: Rc::new(RefCell::new(Vec::new())),
            warnings: Rc::new(RefCell::new(Warnings::default())),
            tracker: Rc::new(RefCell::new(Tracker::default())),
            loader: None,
            host: None,
            library: crate::library::Library::default(),
            requiring: Rc::new(Vec::new()),
        }
    }

    /// `elixir_module:next_counter/1`: `{Module, N}`, N counting from 1.
    pub fn next_counter(&self) -> Expanded<Term> {
        // Config expressions run outside any module. A counter local to
        // that evaluation keeps generated variables distinct without
        // changing __MODULE__ or leaking into the compiled sources.
        if self.module.is_none() && self.config_env.is_some() {
            let next = self.counter.get() + 1;
            self.counter.set(next);
            return Ok(Term::int(next));
        }
        let Some(module) = &self.module else {
            return unsupported("a capture outside a module");
        };
        let next = self.counter.get() + 1;
        self.counter.set(next);
        Ok(Term::Tuple(vec![Term::atom(module), Term::int(next)]))
    }

    pub fn with_context(mut self, context: Context) -> Self {
        self.context = context;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn var(name: &str) -> Var {
        (name.to_owned(), crate::meta::VarContext::Atom("nil".into()))
    }

    #[test]
    fn closing_writes_makes_them_readable_and_merges_them_upward() {
        let mut upper = ExState::new();
        upper.write = Some(Vars::from([(var("a"), 0)]));
        let mut inner = ExState::new();
        inner.write = Some(Vars::from([(var("a"), 2), (var("b"), 1)]));
        let closed = inner.close_write(&upper);
        assert_eq!(closed.read, Vars::from([(var("a"), 2), (var("b"), 1)]));
        assert_eq!(
            closed.write,
            Some(Vars::from([(var("a"), 2), (var("b"), 1)]))
        );
        let mut no_upper_write = ExState::new();
        no_upper_write.write = Some(Vars::from([(var("c"), 3)]));
        let closed = no_upper_write.close_write(&ExState::new());
        assert_eq!(closed.write, None);
        assert_eq!(closed.read, Vars::from([(var("c"), 3)]));
    }

    #[test]
    fn merging_keeps_the_higher_version() {
        let merged = merge_vars(
            Vars::from([(var("a"), 4), (var("b"), 1)]),
            &Vars::from([(var("a"), 2), (var("b"), 5)]),
        );
        assert_eq!(merged, Vars::from([(var("a"), 4), (var("b"), 5)]));
    }
}
