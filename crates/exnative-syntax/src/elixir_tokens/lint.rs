// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from Elixir's
// lib/elixir/unicode/security.ex and the end of tokenize/5 in
// lib/elixir/src/elixir_tokenizer.erl.

//! `String.Tokenizer.Security.unicode_lint_warnings/1`, the warnings for
//! confusable identifiers, which Elixir's tokenizer adds after its other
//! warnings, and only when the source names something outside ASCII at its
//! top level (an interpolation's tokens neither count nor are checked).

use crate::lexer::suggestion::{direction_name, skeleton};
use crate::term::{Integer, Term};
use crate::warnings::Warning;
use std::collections::HashMap;

/// The token kinds the lint compares.
const LINTED: [&str; 7] = [
    "identifier",
    "op_identifier",
    "kw_identifier",
    "paren_identifier",
    "bracket_identifier",
    "alias",
    "atom",
];

/// The written name a token carries in its location, `{Line, Column,
/// Name}` with `Name` a charlist that is not empty, and its kind, line and
/// column.
fn named(token: &Term) -> Option<(&str, usize, usize, Vec<char>)> {
    let Term::Tuple(parts) = token else {
        return None;
    };
    let (Some(Term::Atom(kind)), Some(Term::Tuple(location))) = (parts.first(), parts.get(1))
    else {
        return None;
    };
    let [line, column, Term::List { items, tail: None }] = location.as_slice() else {
        return None;
    };
    let number = |term: &Term| match term {
        Term::Integer(Integer::Small(n)) => usize::try_from(*n).ok(),
        _ => None,
    };
    let name = items
        .iter()
        .map(|item| number(item).and_then(|n| char::from_u32(n as u32)))
        .collect::<Option<Vec<char>>>()?;
    if name.is_empty() {
        return None;
    }
    Some((kind, number(line)?, number(column)?, name))
}

/// The lint's warnings for `tokens`, the top-level tokens in order.
pub(crate) fn unicode_lint(tokens: &[Term]) -> Vec<Warning> {
    let names: Vec<_> = tokens.iter().filter_map(named).collect();
    // Elixir's tokenizer tracks ASCII for every name it reads, an
    // identifier before `do` (a `do_identifier`) included.
    let tracked = |kind: &str| LINTED.contains(&kind) || kind == "do_identifier";
    if !names
        .iter()
        .any(|(kind, _, _, name)| tracked(kind) && !name.iter().all(char::is_ascii))
    {
        return Vec::new();
    }
    let mut first: HashMap<Vec<char>, (usize, Vec<char>)> = HashMap::new();
    let mut warnings = Vec::new();
    for (kind, line, column, name) in names {
        if !LINTED.contains(&kind) {
            continue;
        }
        match first.get(&skeleton(&name)) {
            Some((_, previous)) if *previous == name => {}
            Some((previous_line, previous)) => {
                warnings.push(Warning::new(
                    line,
                    Some(column),
                    confusable(&name, previous, *previous_line),
                ));
            }
            None => {
                first.insert(skeleton(&name), (line, name));
            }
        }
    }
    warnings
}

fn confusable(name: &[char], previous: &[char], line: usize) -> String {
    let text = |chars: &[char]| chars.iter().collect::<String>();
    let rtl = |chars: &[char]| chars.iter().any(|&c| direction_name(c) == "rtl");
    let breakdown = |chars: &[char]| {
        let mut out = format!("'{}' includes right-to-left characters:\n", text(chars));
        for &c in chars {
            out.push_str(&format!(
                "  \\u{:04X} {c} {}\n",
                u32::from(c),
                direction_name(c)
            ));
        }
        out
    };
    // dir_compare/2: a heredoc of two interpolated lines.
    let first = if rtl(name) {
        format!("\n\n{}", breakdown(name))
    } else {
        String::new()
    };
    let second = if rtl(previous) {
        breakdown(previous)
    } else {
        String::new()
    };
    format!(
        "confusable identifier: '{}' looks like '{}' on line {line}, but they are written using different characters{first}\n{second}\n",
        text(name),
        text(previous)
    )
}
