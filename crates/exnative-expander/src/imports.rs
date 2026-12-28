// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_import.erl.

//! What `import` changes: the functions and the macros the environment
//! imports from a module, by its `:only` and `:except` options, and the
//! special forms an import may not shadow.

use std::rc::Rc;

use exnative_syntax::term::{Integer, Term};

use crate::meta::{atom, list};
use crate::quoted;
use crate::state::{Env, Exports, Imports};
use crate::warnings::{Reason, file_warn, file_warn_worded};
use crate::{Expanded, file_error, worded};

/// A module's functions and macros, as `__info__/1` gives them.
pub struct Info {
    pub functions: Vec<(String, usize)>,
    pub macros: Vec<(String, usize)>,
}

/// `elixir_import:import/6`: the environment with `module`'s imports, by
/// the expanded options `opts`, and the module required.
pub fn import(meta: &Term, module: &str, opts: &[Term], info: &Info, mut e: Env) -> Expanded<Env> {
    let except = match keyfind(opts, "except") {
        None => None,
        Some(value) => match keyword_list(value) {
            Some(pairs) => Some(without_duplicates(pairs, "except", meta, &e)),
            None => {
                let message = quoted::to_string(value).map(|value| {
                    format!(
                        "invalid :except option for import, expected value to be a literal keyword list of function names with arity as values, got: {value}"
                    )
                });
                return file_error(meta, worded("invalid_option", message));
            }
        },
    };
    let (functions, macros) = match keyfind(opts, "only").map(|only| (atom(only), only)) {
        Some((Some("functions"), _)) => (
            calculate_except(meta, &e, module, except.as_deref(), &e.functions, || {
                underscored_out(&info.functions)
            }),
            keydelete(module, &e.macros),
        ),
        Some((Some("macros"), _)) => (
            keydelete(module, &e.functions),
            calculate_except(meta, &e, module, except.as_deref(), &e.macros, || {
                underscored_out(&info.macros)
            }),
        ),
        Some((Some("sigils"), _)) => (
            calculate_except(meta, &e, module, except.as_deref(), &e.functions, || {
                sigils(&info.functions)
            }),
            calculate_except(meta, &e, module, except.as_deref(), &e.macros, || {
                sigils(&info.macros)
            }),
        ),
        Some((_, only)) => match keyword_list(only) {
            Some(_) if except.is_some() => {
                let message = ":only and :except can only be given together to import when :only is :functions, :macros, or :sigils";
                return file_error(meta, worded("only_and_except_given", message.to_owned()));
            }
            Some(pairs) => {
                let only = without_duplicates(pairs, "only", meta, &e);
                let listed = |all: &[(String, usize)]| -> Vec<(String, usize)> {
                    only.iter()
                        .filter(|pair| all.contains(pair))
                        .cloned()
                        .collect()
                };
                let (functions, macros) = (listed(&info.functions), listed(&info.macros));
                let imported = (
                    calculate_key(meta, &e, module, &e.functions, functions.clone()),
                    calculate_key(meta, &e, module, &e.macros, macros.clone()),
                );
                // `(Only -- Used1) -- Used2`: each listed function the
                // module does not export, or a special form, which no
                // import keeps.
                for (name, arity) in &only {
                    let pair = (name.clone(), *arity);
                    if (functions.contains(&pair) || macros.contains(&pair))
                        && !special_form(name, *arity)
                    {
                        continue;
                    }
                    let message = quoted::to_string(&Term::atom(module)).map(|module| {
                        format!(
                            "cannot import {module}.{name}/{arity} because it is undefined or private"
                        )
                    });
                    file_warn_worded(meta, &e, Reason::InvalidImport, message);
                }
                imported
            }
            None => {
                let message = quoted::to_string(only).map(|only| {
                    format!(
                        "invalid :only option for import, expected value to be an atom :functions, :macros, :sigils, or a literal keyword list of function names with arity as values, got: {only}"
                    )
                });
                return file_error(meta, worded("invalid_option", message));
            }
        },
        None => (
            calculate_except(meta, &e, module, except.as_deref(), &e.functions, || {
                underscored_out(&info.functions)
            }),
            calculate_except(meta, &e, module, except.as_deref(), &e.macros, || {
                underscored_out(&info.macros)
            }),
        ),
    };
    e.functions = functions;
    e.macros = macros;
    // `elixir_aliases:require/5`: an ordered set.
    if let Err(at) = e
        .requires
        .binary_search_by(|required| required.as_str().cmp(module))
    {
        Rc::make_mut(&mut e.requires).insert(at, module.to_owned());
    }
    Ok(e)
}

/// `lists:keyfind(Key, 1, Opts)` of a pair.
fn keyfind<'a>(opts: &'a [Term], key: &str) -> Option<&'a Term> {
    opts.iter().find_map(|item| match item {
        Term::Tuple(pair) if pair.len() == 2 && atom(&pair[0]) == Some(key) => Some(&pair[1]),
        _ => None,
    })
}

/// `ensure_keyword_list/1`: pairs of an atom and an integer, or `None`.
pub(crate) fn keyword_list(value: &Term) -> Option<Vec<(String, usize)>> {
    list(value)?
        .iter()
        .map(|item| match item {
            Term::Tuple(pair) if pair.len() == 2 => match (&pair[0], &pair[1]) {
                (Term::Atom(name), Term::Integer(Integer::Small(arity))) => {
                    // An arity no function has matches nothing.
                    Some((name.clone(), usize::try_from(*arity).unwrap_or(usize::MAX)))
                }
                (Term::Atom(name), Term::Integer(_)) => Some((name.clone(), usize::MAX)),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// `ensure_no_duplicates/5`: the pairs of the option `kind` without
/// repeats, each repeat warned of, last first, as Elixir's fold leaves them.
fn without_duplicates(
    pairs: Vec<(String, usize)>,
    kind: &str,
    meta: &Term,
    e: &Env,
) -> Vec<(String, usize)> {
    let mut seen = Vec::with_capacity(pairs.len());
    for pair in pairs {
        if seen.contains(&pair) {
            let (name, arity) = &pair;
            let message =
                format!("invalid :{kind} option for import, {name}/{arity} is duplicated");
            file_warn(meta, e, Reason::DuplicatedImport, message);
        } else {
            seen.push(pair);
        }
    }
    seen.reverse();
    seen
}

/// `calculate_except/7`: the module's imports less `except`, from those
/// already imported when there are some.
fn calculate_except(
    meta: &Term,
    e: &Env,
    module: &str,
    except: Option<&[(String, usize)]>,
    old: &Imports,
    existing: impl Fn() -> Vec<(String, usize)>,
) -> Imports {
    let new = match except {
        None => existing(),
        Some(except) => {
            let mut base = match old.iter().find(|(key, _)| key == module) {
                Some((_, imported)) => imported.to_vec(),
                None => existing(),
            };
            for pair in except {
                if let Some(at) = base.iter().position(|item| item == pair) {
                    base.remove(at);
                }
            }
            base
        }
    };
    calculate_key(meta, e, module, old, new)
}

/// `calculate_key/6`: the imports with the module's new set first, less
/// any special form, each warned of at the import, or without the module
/// when the set is empty.
fn calculate_key(
    meta: &Term,
    e: &Env,
    module: &str,
    old: &Imports,
    mut new: Vec<(String, usize)>,
) -> Imports {
    new.sort_by(|(a, x), (b, y)| (a.as_bytes(), x).cmp(&(b.as_bytes(), y)));
    new.dedup();
    let rest = keydelete(module, old);
    if new.is_empty() {
        return rest;
    }
    // `ensure_no_special_form_conflict/5`, over the sorted set.
    new.retain(|(name, arity)| {
        if !special_form(name, *arity) {
            return true;
        }
        let message = quoted::to_string(&Term::atom(module)).map(|module| {
            format!(
                "cannot import {module}.{name}/{arity} because it conflicts with Elixir special forms, the import has been discarded"
            )
        });
        file_warn_worded(meta, e, Reason::SpecialFormConflict, message);
        false
    });
    let mut imports = vec![(module.to_owned(), Exports::new(new))];
    imports.extend(rest.iter().cloned());
    Rc::new(imports)
}

/// `keydelete/2`.
fn keydelete(module: &str, old: &Imports) -> Imports {
    Rc::new(
        old.iter()
            .filter(|(key, _)| key != module)
            .cloned()
            .collect(),
    )
}

/// `remove_underscored/1`.
fn underscored_out(all: &[(String, usize)]) -> Vec<(String, usize)> {
    all.iter()
        .filter(|(name, _)| !name.starts_with('_'))
        .cloned()
        .collect()
}

/// `filter_sigils/1`: `sigil_x/2`, one lowercase letter, or an uppercase
/// letter and more uppercase letters and digits.
fn sigils(all: &[(String, usize)]) -> Vec<(String, usize)> {
    let is_sigil = |name: &str| match name.strip_prefix("sigil_").map(str::as_bytes) {
        // `[L] when L >= $a, L =< $z`, else the uppercase clause.
        Some([letter]) if letter.is_ascii_lowercase() => true,
        Some([first, rest @ ..]) => {
            first.is_ascii_uppercase()
                && rest
                    .iter()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        }
        _ => false,
    };
    all.iter()
        .filter(|(name, arity)| *arity == 2 && is_sigil(name))
        .cloned()
        .collect()
}

/// `special_form/2`.
pub fn special_form(name: &str, arity: usize) -> bool {
    matches!(
        (name, arity),
        ("&" | "^", 1)
            | ("=" | "%" | "|" | "." | "::", 2)
            | (
                "__aliases__" | "__block__" | "__cursor__" | "->" | "<<>>" | "{}" | "%{}",
                _
            )
            | ("alias" | "require" | "import", 1 | 2)
            | (
                "__ENV__" | "__CALLER__" | "__STACKTRACE__" | "__MODULE__" | "__DIR__",
                0
            )
            | ("quote", 1 | 2)
            | ("unquote" | "unquote_splicing", 1)
            | ("fn" | "super" | "for" | "with", _)
            | ("cond" | "try" | "receive", 1)
            | ("case", 2)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(items: &[(&str, usize)]) -> Vec<(String, usize)> {
        items
            .iter()
            .map(|&(name, arity)| (name.to_owned(), arity))
            .collect()
    }

    #[test]
    fn sigils_are_one_lowercase_letter_or_uppercase_letters_and_digits() {
        let all = pairs(&[
            ("sigil_r", 2),
            ("sigil_R", 2),
            ("sigil_AB1", 2),
            ("sigil_aB", 2),
            ("sigil_", 2),
            ("sigil_r", 1),
            ("sigil_1A", 2),
        ]);
        assert_eq!(
            sigils(&all),
            pairs(&[("sigil_r", 2), ("sigil_R", 2), ("sigil_AB1", 2)])
        );
    }

    #[test]
    fn special_forms_are_never_imported() {
        let old = Rc::new(Vec::new());
        let e = Env::new("m.ex");
        let imports = calculate_key(
            &Term::list(vec![]),
            &e,
            "Elixir.M",
            &old,
            pairs(&[("case", 2), ("case", 3), ("for", 9), ("f", 1)]),
        );
        assert_eq!(imports[0].1.to_vec(), pairs(&[("case", 3), ("f", 1)]));
        let warned: Vec<String> = e
            .warnings
            .borrow()
            .list
            .iter()
            .map(|w| w.message.clone())
            .collect();
        assert_eq!(
            warned,
            [
                "cannot import M.case/2 because it conflicts with Elixir special forms, the import has been discarded",
                "cannot import M.for/9 because it conflicts with Elixir special forms, the import has been discarded",
            ]
        );
    }
}
