// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Elixir code of Elixir's
// lib/elixir/lib/macro.ex (inspect_atom/3 and classify_atom/1) and
// lib/elixir/lib/code/identifier.ex (unary_op/1 and binary_op/1).

//! Atoms as quoted code shows them: operators, identifiers, and an atom
//! written as `:name`, `:"name"` or an alias.

use super::{alias_part, string};

/// `Code.Identifier.unary_op/1`.
pub(super) fn unary(op: &str) -> Option<u32> {
    match op {
        "&" | "..." => Some(90),
        "!" | "^" | "not" | "+" | "-" | "~~~" => Some(300),
        "@" => Some(320),
        _ => None,
    }
}

/// `Code.Identifier.binary_op/1`, less `.` and `//`'s own forms.
pub(super) fn binary(op: &str) -> bool {
    matches!(
        op,
        "<-" | "\\\\"
            | "when"
            | "::"
            | "|"
            | "="
            | "||"
            | "|||"
            | "or"
            | "&&"
            | "&&&"
            | "and"
            | "=="
            | "!="
            | "=~"
            | "==="
            | "!=="
            | "<"
            | "<="
            | ">="
            | ">"
            | "|>"
            | "<<<"
            | ">>>"
            | "<~"
            | "~>"
            | "<<~"
            | "~>>"
            | "<~>"
            | "<|>"
            | "in"
            | "^^^"
            | "++"
            | "--"
            | ".."
            | "<>"
            | "+++"
            | "---"
            | "+"
            | "-"
            | "*"
            | "/"
            | "**"
    )
}

/// An identifier a variable or a local call may be named: ASCII, a
/// lowercase letter or an underscore first, `?` or `!` last.
pub(super) fn identifier(name: &str) -> bool {
    let body = name.strip_suffix(['?', '!']).unwrap_or(name);
    let mut chars = body.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_lowercase() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// What `classify_atom/1` makes of an ASCII atom, or `None` for one this
/// does not classify.
#[derive(PartialEq)]
enum Class {
    Alias,
    Identifier,
    Operator,
    NotCallable,
    Quoted,
}

fn classify(name: &str) -> Option<Class> {
    if !name.is_ascii() {
        return None;
    }
    if matches!(
        name,
        "%" | "%{}" | "{}" | "<<>>" | "..." | ".." | "." | "..//" | "->"
    ) {
        return Some(Class::NotCallable);
    }
    if matches!(name, "::" | "^^^" | "~~~" | "<|>") {
        return Some(Class::Quoted);
    }
    if (unary(name).is_some() || binary(name)) && name != "//" {
        return Some(Class::Operator);
    }
    if let Some(rest) = name.strip_prefix("Elixir")
        && (rest.is_empty()
            || rest
                .split('.')
                .skip(1)
                .all(|part| alias_part(part).is_some())
                && rest.starts_with('.'))
    {
        return Some(Class::Alias);
    }
    if identifier(name) {
        return Some(Class::Identifier);
    }
    let mut chars = name.chars();
    let tokenizes = matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && name
            .trim_end_matches(['?', '!'])
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '@');
    if tokenizes {
        // An alias-like atom such as `:Foo`, or one with an `@`.
        return Some(Class::NotCallable);
    }
    Some(Class::Quoted)
}

/// `Macro.inspect_atom(:literal, atom)`.
pub fn inspect_atom(name: &str) -> Option<String> {
    if matches!(name, "nil" | "true" | "false") {
        return Some(name.to_owned());
    }
    match classify(name)? {
        Class::Alias => Some(match name {
            "Elixir" | "Elixir.Elixir" => name.to_owned(),
            _ if name.starts_with("Elixir.Elixir.") => name.to_owned(),
            _ => name.strip_prefix("Elixir.")?.to_owned(),
        }),
        Class::Quoted => Some(format!(":{}", string(name.as_bytes())?)),
        _ => Some(format!(":{name}")),
    }
}

/// `Macro.inspect_atom(:key, atom)`.
pub(super) fn inspect_key(name: &str) -> Option<String> {
    match classify(name)? {
        Class::Alias => Some(format!("\"{name}\":")),
        Class::Quoted => Some(format!("{}:", string(name.as_bytes())?)),
        _ => Some(format!("{name}:")),
    }
}

/// `Macro.inspect_atom(:remote_call, atom)`.
pub(super) fn remote_name(name: &str) -> Option<String> {
    match classify(name)? {
        Class::Identifier | Class::Operator => Some(name.to_owned()),
        Class::NotCallable | Class::Alias => Some(format!("\"{name}\"")),
        Class::Quoted if matches!(name, "::" | "^^^" | "~~~" | "<|>") => Some(name.to_owned()),
        Class::Quoted => string(name.as_bytes()),
    }
}
