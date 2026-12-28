// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_errors.erl (file_warn/4, env_format/2 and
// meta_location/2) and lib/elixir/src/elixir_utils.erl (meta_keep/1).

//! The warnings Elixir's expansion emits, and those `Module.Types.infer/7`
//! emits as a module's expansion ends, each through
//! `elixir_errors:file_warn/4` with the module that words it and the
//! warning's reason. The expander keeps them in the order
//! Elixir emits them, for the whole file, as the expanderComparison check
//! compares them with those pinned Elixir emitted for the same source
//! (tests/expander/oracle.exs).

use exnative_syntax::term::{Integer, Term};

use crate::meta;
use crate::state::Env;

mod clauses;
pub(crate) use clauses::check_clauses;

macro_rules! reasons {
    ($($(#[$doc:meta])* $variant:ident => ($emitter:literal, $name:literal),)*) => {
        /// A warning's reason: the expander emits only these, each named as
        /// Elixir names it, with the Erlang module that words it.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
        pub enum Reason {
            $($(#[$doc])* $variant,)*
        }

        impl Reason {
            /// Every reason the expander can warn for.
            pub const ALL: &'static [Reason] = &[$(Reason::$variant,)*];

            /// The Erlang module that words the warning.
            pub fn emitter(self) -> &'static str {
                match self {
                    $(Reason::$variant => $emitter,)*
                }
            }

            /// Elixir's name for the reason: its term's first element.
            pub fn name(self) -> &'static str {
                match self {
                    $(Reason::$variant => $name,)*
                }
            }
        }
    };
}

reasons! {
    SuperInGenServer => ("elixir_expand", "super_in_genserver"),
    /// A variable a pattern defined that nothing read.
    UnusedVar => ("elixir_env", "unused_var"),
    /// An underscored variable that a pattern holds twice.
    UnderscoredVarRepeat => ("elixir_expand", "underscored_var_repeat"),
    /// An underscored variable read after a pattern defined it.
    UnderscoredVarAccess => ("elixir_expand", "underscored_var_access"),
    /// A variable from before a match read unpinned in a segment's size.
    UnpinnedBitsizeVar => ("elixir_expand", "unpinned_bitsize_var"),
    /// `:uniq` given to a comprehension whose value is not used.
    ForWithUnusedUniq => ("elixir_expand", "for_with_unused_uniq"),
    /// A capture by arity whose module is neither an atom nor a variable.
    ComplexModuleCapture => ("elixir_fn", "complex_module_capture"),
    /// A `__struct__` key given to a struct.
    IgnoredStructKeyInStruct => ("elixir_map", "ignored_struct_key_in_struct"),
    /// A literal key supplied again outside a map pattern.
    RepeatedKey => ("elixir_map", "repeated_key"),
    /// An alias no lookup used.
    UnusedAlias => ("elixir_lexical", "unused_alias"),
    /// An import no call dispatched through, or a function it named
    /// that none did.
    UnusedImport => ("elixir_lexical", "unused_import"),
    /// A require whose module the file never needed at compile time.
    UnusedRequire => ("elixir_lexical", "unused_require"),
    /// A number or string before the end of a block, whose value is lost.
    UselessLiteral => ("elixir_expand", "useless_literal"),
    /// A variable before the end of a block, whose value is lost.
    UselessVar => ("elixir_expand", "useless_var"),
    /// A module attribute read alone before the end of a block.
    UselessAttr => ("elixir_expand", "useless_attr"),
    /// `0.0` in a pattern, which matches `+0.0` alone.
    InvalidMatchOnZeroFloat => ("elixir_expand", "invalid_match_on_zero_float"),
    /// A head without a body after a clause of the same function.
    LateFunctionHead => ("elixir_def", "late_function_head"),
    /// Defaults beside other clauses of their function, outside a head.
    MixedDefaults => ("elixir_def", "mixed_defaults"),
    /// A clause after one of another function of the same name.
    UngroupedName => ("elixir_def", "ungrouped_name"),
    /// A clause after one of another function.
    UngroupedArity => ("elixir_def", "ungrouped_arity"),
    /// `True`, `False` or `Nil` as an alias, which names a module.
    CommonlyMistakenAlias => ("elixir_expand", "commonly_mistaken_alias"),
    /// A remote capture of arity 0 written with parentheses.
    ParensRemoteCapture => ("elixir_fn", "parens_remote_capture"),
    /// A bitstring specifier written with empty parentheses.
    ParensBittype => ("elixir_bitstring", "parens_bittype"),
    /// A bitstring specifier written as a variable that names no type.
    UnknownBittype => ("elixir_bitstring", "unknown_bittype"),
    /// A function an import's `:only` or `:except` lists twice.
    DuplicatedImport => ("elixir_import", "duplicated_import"),
    /// A function an import's `:only` lists that the module does not
    /// export.
    InvalidImport => ("elixir_import", "invalid_import"),
    /// A function an import would bring in under a special form's name and
    /// arity, which the import discards.
    SpecialFormConflict => ("elixir_import", "special_form_conflict"),
    /// A module the file defined before, defined again.
    ModuleDefined => ("elixir_module", "module_defined"),
    /// A module attribute set and not used since, once the module is
    /// compiled (`attributes.rs`).
    UnusedAttribute => ("elixir_module", "unused_attribute"),
    /// A `try` whose only clause besides `do` is `else`, which a `case`
    /// says plainly.
    TryWithOnlyElseClause => ("elixir_clauses", "try_with_only_else_clause"),
    /// A `try`'s `rescue` written after its `catch`.
    CatchBeforeRescue => ("elixir_clauses", "catch_before_rescue"),
    /// A `with`'s `else` when every clause binds a variable alone.
    UnmatchableElseInWith => ("elixir_clauses", "unmatchable_else_in_with"),
    /// A clause's guard that compares a list's length with 0 by `==`.
    ZeroListLengthInGuard => ("elixir_clauses", "zero_list_length_in_guard"),
    /// A clause's guard that compares a list's length with 0 by `>`.
    PositiveListLengthInGuard => ("elixir_clauses", "positive_list_length_in_guard"),
    /// A private function no public one reaches, which the type checker
    /// warns of once the module is expanded (`undefined.rs`).
    UnusedDef => ("Elixir.Module.Types", "unused_def"),
    /// Default arguments of a private function no call leaves out.
    UnusedArgs => ("Elixir.Module.Types", "unused_args"),
    /// A head whose types have all been covered by earlier clauses.
    Redundant => ("Elixir.Module.Types.Pattern", "redundant"),
}

/// A warning as Elixir emits it.
#[derive(Clone, Debug, PartialEq)]
pub struct Warning {
    pub reason: Reason,
    /// The file the diagnostic names: the environment's, or the one a
    /// quoted expression kept (`location: :keep`).
    pub file: String,
    pub line: i64,
    pub column: Option<i64>,
    /// The end of the warned code, `{line, column}`, when its metadata
    /// gives one (`span`).
    pub span: Option<(i64, i64)>,
    pub message: String,
    /// The first entry of the diagnostic's stack trace: the module and the
    /// function being defined, or `__MODULE__/0` in a module's body, or
    /// none outside a module.
    pub site: Option<(String, String, usize)>,
}

/// A diagnostic reported once the module has compiled.
/// Compile options can suppress a diagnostic even if they occur later.
#[derive(Clone, Debug, PartialEq)]
pub struct CheckerWarning {
    /// Typed reason for diagnostics included in the expansion inventory.
    pub reason: Option<Reason>,
    pub line: i64,
    pub column: Option<i64>,
    pub message: String,
    missing_require: Option<MissingRequire>,
}

#[derive(Clone, Debug, PartialEq)]
struct MissingRequire {
    owner: String,
    target: String,
    name: String,
    arity: usize,
}

pub(crate) fn missing_require(meta: &Term, e: &Env, receiver: &str, name: &str, arity: usize) {
    let Some(owner) = &e.module else {
        return;
    };
    if e.function.is_none() || meta::is_true(meta, "generated") {
        return;
    }
    let module = crate::dispatch::inspect_module(receiver);
    let message = format!(
        "{module}.{name}/{arity} is undefined or private. However, there is a macro with the same name and arity. Be sure to require {module} if you intend to invoke this macro"
    );
    e.warnings.borrow_mut().checker.push(CheckerWarning {
        line: meta::line(meta),
        column: small(meta::get(meta, "column")),
        message,
        reason: None,
        missing_require: Some(MissingRequire {
            owner: owner.clone(),
            target: receiver.to_owned(),
            name: name.to_owned(),
            arity,
        }),
    });
}

impl MissingRequire {
    fn suppressed(&self, option: &Term) -> bool {
        match option {
            Term::Atom(module) => module == &self.target || module == "all_warnings",
            Term::Tuple(items) => matches!(items.as_slice(),
                [Term::Atom(module), Term::Atom(name), arity]
                if module == &self.target && name == &self.name && *arity == Term::int(self.arity as i64)),
            _ => meta::list(option).is_some_and(|items| items.iter().any(|v| self.suppressed(v))),
        }
    }
}

pub(crate) fn apply_options(e: &Env, module: &str, options: &Term) {
    let opts = meta::list(options).unwrap_or_default();
    e.warnings.borrow_mut().checker.retain(|diagnostic| {
        let Some(warning) = &diagnostic.missing_require else { return true };
        warning.owner != module || !opts.iter().any(|item| matches!(item, Term::Tuple(fields)
            if matches!(fields.as_slice(), [Term::Atom(key), value] if key == "no_warn_undefined" && warning.suppressed(value))))
    });
}

/// The warnings of a file, in the order Elixir emits them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Warnings {
    /// Bytes written by evaluated module code, kept off the CLI output stream.
    pub stdout: Vec<u8>,
    /// Diagnostics emitted by a macro during evaluation, separate from
    /// expansion warnings associated with an Erlang compiler emitter.
    pub macro_warnings: Vec<crate::Diagnostic>,
    /// Diagnostics reported after expansion, separate from ordered file warnings.
    pub checker: Vec<CheckerWarning>,
    pub list: Vec<Warning>,
    /// Why the list may differ from Elixir's even where the expander
    /// follows Elixir: an order or a column that the expander does not
    /// reproduce. The comparison leaves such a file's warnings uncompared.
    pub unsupported: Option<String>,
}

/// `elixir_errors:file_warn/4`: a warning at `meta`, in the environment
/// `e`, with Elixir's message for it.
pub(crate) fn file_warn(meta: &Term, e: &Env, reason: Reason, message: String) {
    let (file, line, column) = match meta_keep(meta) {
        Some((file, line)) => (file, line, None),
        None => (
            e.file.to_string(),
            meta::line(meta),
            small(meta::get(meta, "column")),
        ),
    };
    let span = match meta::get(meta, "span") {
        Some(Term::Tuple(pair)) if pair.len() == 2 => {
            small(Some(&pair[0])).zip(small(Some(&pair[1])))
        }
        _ => None,
    };
    let site = match (&e.module, &e.function) {
        (Some(module), Some((name, arity))) => Some((module.clone(), name.clone(), *arity)),
        (Some(module), None) => Some((module.clone(), "__MODULE__".to_owned(), 0)),
        (None, _) => None,
    };
    e.warnings.borrow_mut().list.push(Warning {
        reason,
        file,
        line,
        column,
        span,
        message,
        site,
    });
}

/// `elixir_errors:file_warn/4` given the environment's file rather than
/// the environment, as some of Elixir's callers do: no site.
pub(crate) fn file_warn_in_file(meta: &Term, e: &Env, reason: Reason, message: String) {
    let file_only = Env {
        module: None,
        function: None,
        ..e.clone()
    };
    file_warn(meta, &file_only, reason, message);
}

/// A warning whose message the expander cannot word yet: the file's
/// warnings are left uncompared rather than worded wrong.
pub(crate) fn file_warn_worded(meta: &Term, e: &Env, reason: Reason, message: Option<String>) {
    match message {
        Some(message) => file_warn(meta, e, reason, message),
        None => unsupported(e, "a warning whose message the expander cannot word yet"),
    }
}

/// Marks the file's warnings as ones the expander may not order or place
/// as Elixir does, for `why`; the first reason given stays.
pub(crate) fn unsupported(e: &Env, why: &str) {
    let mut warnings = e.warnings.borrow_mut();
    if warnings.unsupported.is_none() {
        warnings.unsupported = Some(why.to_owned());
    }
}

/// `elixir_utils:meta_keep/1`: the file and line a quoted expression kept.
fn meta_keep(meta: &Term) -> Option<(String, i64)> {
    match meta::get(meta, "keep") {
        Some(Term::Tuple(pair)) if pair.len() == 2 => match (&pair[0], small(Some(&pair[1]))) {
            (Term::Binary(file), Some(line)) => {
                Some((String::from_utf8_lossy(file).into_owned(), line))
            }
            _ => None,
        },
        _ => None,
    }
}

fn small(term: Option<&Term>) -> Option<i64> {
    match term {
        Some(Term::Integer(Integer::Small(value))) => Some(*value),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_reason_is_listed_once_with_its_emitter() {
        let mut names: Vec<(&str, &str)> = Reason::ALL
            .iter()
            .map(|r| (r.emitter(), r.name()))
            .collect();
        let count = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), count);
        assert!(Reason::ALL.contains(&Reason::UnusedVar));
    }
}
