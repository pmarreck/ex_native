// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_def.erl.

//! A module's functions as `elixir_def` stores them: each `def` and `defp`
//! clause expanded and kept under its name and arity, and the warnings of
//! a clause apart from the others of its function.

mod location;
use std::collections::BTreeMap;

use exnative_syntax::term::Term;

use crate::clauses::{def, extract_guards};
use crate::defaults;
use crate::meta::{self, atom, get, list, triple};
use crate::quoted;
use crate::state::{Env, ExState};
use crate::warnings::{Reason, file_warn_in_file};
use crate::{Expanded, file_error, module_error, worded};

/// A definition as `elixir_def` stores it: its kind, the metadata of its
/// first clause, its expanded clauses, and what `check_valid_defaults/11`
/// reads of it: the most defaults one of its clauses declared, and the
/// defaults of the clause stored last and whether that clause had a body.
#[derive(Debug)]
pub(crate) struct Definition {
    pub(crate) kind: String,
    pub(crate) meta: Term,
    pub(crate) clauses: Vec<Term>,
    max_defaults: usize,
    last_defaults: usize,
    last_has_body: bool,
    check_clauses: bool,
}

impl Definition {
    pub(crate) fn check_kind(
        &self,
        meta: &Term,
        e: &Env,
        kind: &str,
        name: &str,
        arity: usize,
    ) -> Expanded<()> {
        if self.kind == kind {
            return Ok(());
        }
        let line = get(&self.meta, "line")
            .and_then(quoted::to_string)
            .unwrap_or_default();
        let message = format!(
            "{kind} {name}/{arity} already defined as {} in {}:{line}",
            self.kind, e.file
        );
        file_error(meta, worded("changed_kind", message))
    }

    /// A definition the expander makes of clauses without defaults: a
    /// default's, or a struct's.
    pub(crate) fn generated(kind: &str, meta: Term, clauses: Vec<Term>) -> Self {
        Self {
            kind: kind.to_owned(),
            meta,
            last_has_body: !clauses.is_empty(),
            check_clauses: false,
            clauses,
            max_defaults: 0,
            last_defaults: 0,
        }
    }
}

pub(crate) type Stored = BTreeMap<(String, usize), Definition>;
pub(crate) type SharedDefinitions = std::rc::Rc<std::cell::RefCell<Stored>>;

/// A module's definitions under their names and arities, in Erlang's
/// order of the names, and the one stored last (`?last_def`), which a
/// later clause of another definition comes apart from.
#[derive(Default)]
pub(crate) struct Definitions {
    pub(crate) stored: SharedDefinitions,
    last: Option<(String, usize)>,
    /// `{default, Name}` in the module's bag: the name, arity and number
    /// of defaults of each definition stored with defaults, in order.
    defaults: Vec<(String, usize, usize)>,
}

impl Definitions {
    /// Only the declared arity leaves the table. Already generated
    /// wrappers at lower arities remain callable and can forward to a
    /// replacement. The old head no longer reserves its default arities.
    pub(crate) fn take(&mut self, key: &(String, usize)) -> Option<Definition> {
        let definition = self.stored.borrow_mut().remove(key)?;
        if definition.max_defaults > 0 {
            self.defaults
                .retain(|(name, arity, _)| name != &key.0 || *arity != key.1);
        }
        Some(definition)
    }
}

/// What a form is, for an unsupported one.
pub(crate) fn describe(form: &Term) -> String {
    match triple(form) {
        Some((Term::Atom(name), _, args)) => match list(args) {
            Some(args) => format!("{name}/{}", args.len()),
            None => format!("variable {name}"),
        },
        _ => "that is not a call".to_owned(),
    }
}

/// The message of `{invalid_function_head, Prefix}`.
fn function_head(prefix: &str) -> String {
    format!(
        "{prefix} are not allowed in function head, only variables and default arguments (using \\\\)\n\nIf you did not intend to define a function head, make sure your function definition has the proper syntax by wrapping the arguments in parentheses and using the do keyword accordingly:\n\n    def add(a, b), do: a + b\n\n    def add(a, b) do\n      a + b\n    end\n"
    )
}

/// `assert_no_aliases_name/4` and `assert_valid_name/5`, before the
/// clauses expand: a name written as an alias, or a function Elixir or
/// Erlang defines in every module, rejects the file at the definition.
fn assert_valid_name(kind: &str, name: &str, args: &[Term], meta: &Term) -> Expanded<()> {
    match (name, args) {
        ("__aliases__", [Term::Atom(alias)]) => {
            let message = format!(
                "function names should start with lowercase characters or underscore, invalid name {alias}"
            );
            file_error(meta, worded("no_alias", message))
        }
        ("__info__", [_]) => {
            let message =
                format!("cannot define {kind} __info__/1 as it is automatically defined by Elixir");
            file_error(meta, worded("__info__", message))
        }
        ("module_info", [] | [_]) => {
            let arity = args.len();
            let message = format!(
                "cannot define {kind} module_info/{arity} as it is automatically defined by Erlang"
            );
            file_error(meta, worded("module_info", message))
        }
        ("is_record", [_, _]) if matches!(kind, "def" | "defp") => {
            let message = format!(
                "cannot define {kind} is_record/2 due to compatibility with the Erlang compiler (it is a known limitation)"
            );
            file_error(meta, worded("is_record", message))
        }
        _ => Ok(()),
    }
}

/// `elixir_def:store_definition/5` and `/10`, for a clause that
/// `def` or `defp` defines (`kernel_macros::function_clause`).
/// The state a clause expands in: a macro's may read `__CALLER__`
/// (`elixir_def:env_for_expansion/3`).
fn clause_state(kind: &str) -> ExState {
    ExState {
        caller: kind.starts_with("defmacro"),
        ..ExState::new()
    }
}

pub(crate) fn store_definition(
    kind: &str,
    call: &Term,
    body: Option<&Term>,
    e: &Env,
    file: Option<Term>,
    definitions: &mut Definitions,
) -> Expanded<()> {
    let (head, mut guards) = extract_guards(call);
    let (name, name_meta, mut args) = match triple(head) {
        Some((Term::Atom(name), name_meta, Term::Atom(_))) => (name.clone(), name_meta, Vec::new()),
        Some((Term::Atom(name), name_meta, args)) if list(args).is_some() => (
            name.clone(),
            name_meta,
            list(args).unwrap_or_default().to_vec(),
        ),
        // At the definition's line alone, `[{line, Line}]`.
        _ => {
            let line = Term::keywords(vec![("line", Term::int(e.line))]);
            let message =
                quoted::to_string(head).map(|head| format!("invalid syntax in {kind} {head}"));
            return file_error(&line, worded("invalid_def", message));
        }
    };
    let mut kept_body;
    let keep = location::kept(name_meta);
    let body = if keep.is_some() {
        for term in args.iter_mut().chain(&mut guards) {
            location::restore(term);
        }
        kept_body = body.cloned();
        if let Some(value) = &mut kept_body {
            location::restore(value);
        }
        kept_body.as_ref()
    } else {
        body
    };
    let mut def_meta = vec![Term::tuple(vec![Term::atom("line"), Term::int(e.line)])];
    let source = match file {
        Some(value) => Some(location::definition_file(value, e.cwd.as_deref())?),
        None => keep
            .map(|(item, path, _)| (item.clone(), location::source_file(path, e.cwd.as_deref()))),
    };
    let mut fun_env = e.clone();
    if let Some((mut item, path)) = source {
        // Keep the original path in __ENV__.file. The frame and Logger
        // must agree on the display path, including a kept quote or @file.
        if let Some(relative) = e.settings.as_ref().and_then(|s| s.package_relative(&path))
            && let Term::Tuple(pair) = &mut item
        {
            pair[0] = Term::binary(relative);
        }
        if let Term::Tuple(pair) = &item
            && let Term::Binary(file) = &pair[0]
            && let Ok(relative) = std::str::from_utf8(file)
        {
            fun_env.relative_file = relative.into();
        }
        def_meta.push(Term::tuple(vec![Term::atom("file"), item]));
        fun_env.file = path.into();
    }
    if meta::is_true(name_meta, "generated") {
        def_meta.push(Term::tuple(vec![
            Term::atom("generated"),
            Term::atom("true"),
        ]));
    }
    if let Some(column) = get(name_meta, "column") {
        def_meta.push(Term::tuple(vec![Term::atom("column"), column.clone()]));
    }
    // A quoted head records the module that generated it. Its line
    // belongs to the caller, its argument variables to the macro.
    if let Some(context) = get(name_meta, "context") {
        def_meta.push(Term::tuple(vec![Term::atom("context"), context.clone()]));
    }
    let def_meta = Term::list(def_meta);
    // Quoted clauses do not interrupt the grouping of handwritten
    // definitions. Elixir compares the flags on both adjacent clauses
    // of this function, even when the first clause supplied its location.
    let check_clauses = !e.definition_has_unquote && get(name_meta, "context").is_none();
    assert_valid_name(kind, &name, &args, &def_meta)?;
    let (args, defaults) = defaults::split(&args);
    let arity = args.len();
    e.attributes
        .borrow_mut()
        .record_impl(e, kind, &name, arity, defaults.len());
    fun_env.function = Some((name.clone(), arity));
    let clauses = match body {
        // `def_to_clauses/6` of a head without a body: Elixir logs each
        // argument that is not a variable, then a guard, and goes on.
        None => {
            let is_var = |arg: &Term| matches!(triple(arg), Some((Term::Atom(_), _, Term::Atom(_))));
            for _ in args.iter().filter(|arg| !is_var(arg)) {
                module_error(&def_meta, e, worded("invalid_function_head", function_head("patterns")))?;
            }
            if !guards.is_empty() {
                module_error(&def_meta, e, worded("invalid_function_head", function_head("guards")))?;
            }
            Vec::new()
        }
        Some(body) => match list(body) {
            Some([Term::Tuple(pair)]) if pair.len() == 2 && atom(&pair[0]) == Some("do") => {
                vec![def(&def_meta, &args, &guards, &pair[1], clause_state(kind), fun_env)?]
            }
            Some(options)
                if options
                    .iter()
                    .any(|option| matches!(option, Term::Tuple(pair) if pair.len() == 2 && atom(&pair[0]) == Some("do"))) =>
            {
                // `def_to_clauses/6`: a body with `rescue`, `catch`, `else`
                // or `after` is a `try` marked as the definition's.
                let meta = meta::prepend(&def_meta, "definition", Term::atom(kind));
                let body = Term::call(Term::atom("try"), meta, Term::list(vec![body.clone()]));
                vec![def(&def_meta, &args, &guards, &body, clause_state(kind), fun_env)?]
            }
            _ => {
                let message = format!("missing :do option in \"{kind}\"");
                return file_error(&def_meta, worded("missing_option", message));
            }
        },
    };
    let has_body = !clauses.is_empty();
    check_previous_defaults(
        &def_meta,
        kind,
        (&name, arity),
        defaults.len(),
        &definitions.defaults,
    )?;
    let mut table = definitions.stored.borrow_mut();
    match table.get_mut(&(name.clone(), arity)) {
        Some(stored) => {
            stored.check_kind(&def_meta, e, kind, &name, arity)?;
            check_valid_defaults(
                &def_meta,
                e,
                kind,
                (&name, arity),
                stored,
                defaults.len(),
                has_body,
            )?;
            if !defaults.is_empty() {
                // The first clause still supplies the definition's location.
                stored.max_defaults = defaults.len();
                stored.meta =
                    meta::prepend(&stored.meta, "defaults", Term::int(defaults.len() as i64));
            }
            if check_clauses && stored.check_clauses {
                let last = definitions.last.as_ref();
                check_valid_clause(&def_meta, e, kind, (&name, arity), stored, last, &clauses);
            }
            stored.check_clauses = check_clauses;
            stored.clauses.extend(clauses);
            stored.last_defaults = defaults.len();
            stored.last_has_body = has_body;
        }
        None => {
            let meta = if defaults.is_empty() {
                def_meta.clone()
            } else {
                meta::prepend(&def_meta, "defaults", Term::int(defaults.len() as i64))
            };
            table.insert(
                (name.clone(), arity),
                Definition {
                    kind: kind.to_owned(),
                    meta,
                    clauses,
                    max_defaults: defaults.len(),
                    last_defaults: defaults.len(),
                    last_has_body: has_body,
                    check_clauses,
                },
            );
        }
    }
    drop(table);
    if !defaults.is_empty() {
        definitions
            .defaults
            .push((name.clone(), arity, defaults.len()));
        defaults::store(kind, &name, arity, &def_meta, &defaults, e, definitions)?;
    }
    if check_clauses {
        definitions.last = Some((name, arity));
    }
    Ok(())
}

/// `check_previous_defaults/7`: a definition whose arity is one another
/// definition of the name fills with its defaults, or whose defaults fill
/// the arity of another with defaults, rejects the file.
fn check_previous_defaults(
    meta: &Term,
    kind: &str,
    (name, arity): (&str, usize),
    count: usize,
    stored: &[(String, usize, usize)],
) -> Expanded<()> {
    for (other, a, d) in stored {
        let a = *a;
        let conflicts = (arity + d >= a && arity < a) || (a + count >= arity && a < arity);
        if other != name || a == arity || !conflicts {
            continue;
        }
        let message = if arity > a {
            format!("{kind} {name}/{arity} defaults conflicts with {name}/{a}")
        } else {
            format!("{kind} {name}/{arity} conflicts with defaults from {name}/{a}")
        };
        return file_error(meta, worded("defs_with_defaults", message));
    }
    Ok(())
}

/// `check_valid_defaults/11`: a later clause of a stored definition that
/// declares defaults when an earlier one did rejects the file; one that
/// declares them after clauses without, or a clause with a body and
/// without defaults right after one with both, warns with the file alone.
fn check_valid_defaults(
    meta: &Term,
    e: &Env,
    kind: &str,
    (name, arity): (&str, usize),
    stored: &Definition,
    count: usize,
    has_body: bool,
) -> Expanded<()> {
    // `maybe_stored_meta_line/1`.
    let previous = match meta::line(&stored.meta) {
        line if line > 0 => format!("\nthe previous clause is defined on line {line}\n"),
        _ => String::new(),
    };
    if count > 0 && stored.max_defaults > 0 {
        let message = format!(
            "{kind} {name}/{arity} defines defaults multiple times. Elixir allows defaults to be declared once per definition. Instead of:\n\n    def foo(:first_clause, b \\\\ :default) do ... end\n    def foo(:second_clause, b \\\\ :default) do ... end\n\none should write:\n\n    def foo(a, b \\\\ :default)\n    def foo(:first_clause, b) do ... end\n    def foo(:second_clause, b) do ... end\n{previous}"
        );
        return file_error(meta, worded("duplicate_defaults", message));
    }
    let mixed = if count > 0 {
        stored.max_defaults == 0
    } else {
        has_body && stored.last_has_body && stored.last_defaults > 0
    };
    if mixed {
        let message = format!(
            "{kind} {name}/{arity} has multiple clauses and also declares default values. In such cases, the default values should be defined in a header. Instead of:\n\n    def foo(:first_clause, b \\\\ :default) do ... end\n    def foo(:second_clause, b) do ... end\n\none should write:\n\n    def foo(a, b \\\\ :default)\n    def foo(:first_clause, b) do ... end\n    def foo(:second_clause, b) do ... end\n{previous}"
        );
        file_warn_in_file(meta, e, Reason::MixedDefaults, message);
    }
    Ok(())
}

/// `check_valid_clause/9`: a later clause of a stored definition, warned
/// of with the file alone where the definition stored last is another, or
/// is the same and this clause a head without a body.
fn check_valid_clause(
    meta: &Term,
    e: &Env,
    kind: &str,
    (name, arity): (&str, usize),
    stored: &Definition,
    last: Option<&(String, usize)>,
    clauses: &[Term],
) {
    let Some((last_name, last_arity)) = last else {
        return;
    };
    let line = meta::line(&stored.meta);
    let (reason, message) = if last_name == name && *last_arity == arity {
        if !clauses.is_empty() {
            return;
        }
        let message = format!(
            "function head for {kind} {name}/{arity} must come at the top of its direct implementation. Instead of:\n\n    def add(a, b), do: a + b\n    def add(a, b)\n\none should write:\n\n    def add(a, b)\n    def add(a, b), do: a + b\n"
        );
        (Reason::LateFunctionHead, message)
    } else if last_name == name {
        let message = format!(
            "clauses with the same name should be grouped together, \"{kind} {name}/{arity}\" was previously defined ({}:{line})",
            e.file
        );
        (Reason::UngroupedName, message)
    } else {
        let message = format!(
            "clauses with the same name and arity (number of arguments) should be grouped together, \"{kind} {name}/{arity}\" was previously defined ({}:{line})",
            e.file
        );
        (Reason::UngroupedArity, message)
    };
    file_warn_in_file(meta, e, reason, message);
}
