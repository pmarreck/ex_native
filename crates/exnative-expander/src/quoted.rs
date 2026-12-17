// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Elixir code of Elixir's
// lib/elixir/lib/code/formatter.ex (insert_underscores/1, and the segments
// of bitstring_to_algebra/3 and the update of map_to_algebra/4) and
// lib/elixir/lib/inspect.ex (Inspect.Float), and from the Erlang code of
// lib/elixir/src/elixir_utils.erl (var_info/2).

//! Quoted code as Elixir's error messages show it: `Macro.to_string/1`
//! for the forms they show, which are small, and `Macro.inspect_atom/3`.
//! A form this does not print as Elixir's formatter would gives `None`,
//! and the message that needs it is left unworded rather than worded
//! wrongly: a literal, a variable, an alias, a call, a keyword list, a
//! block, and one operator between simple operands are printed, or `=`
//! whose right side is `=`, which needs no parentheses; other nested
//! operators, whose parentheses follow the formatter's rules, are not.

use exnative_syntax::term::{Integer, Term};

use crate::meta::{atom, is_true, list, triple};

mod atoms;

use atoms::{binary, identifier, inspect_key, unary};
pub use atoms::{inspect_atom, remote_name};

/// `Macro.to_string/1` of `ast`, for the forms this prints. Elixir lays
/// it out 98 columns wide; a line longer than this prints, which Elixir
/// might have broken, is left unprinted.
pub fn to_string(ast: &Term) -> Option<String> {
    flat(ast).filter(|text| text.lines().all(|line| line.chars().count() <= 90))
}

/// `ast` on one line, or on the lines of a block.
fn flat(ast: &Term) -> Option<String> {
    match ast {
        Term::Atom(name) => inspect_atom(name),
        Term::Integer(Integer::Small(value)) => Some(underscored(&value.to_string())),
        Term::Float(value) => float(*value),
        Term::Binary(bytes) => string(bytes),
        Term::List { items, tail: None } => list_literal(items),
        Term::Tuple(items) if items.len() == 2 => Some(format!(
            "{{{}, {}}}",
            to_string(&items[0])?,
            to_string(&items[1])?
        )),
        Term::Tuple(items) if items.len() == 3 => form(&items[0], &items[1], &items[2]),
        _ => None,
    }
}

/// A three-element form: a variable, an operator, a call, or another
/// special form.
fn form(head: &Term, meta: &Term, args: &Term) -> Option<String> {
    match (head, args) {
        (Term::Atom(name), Term::Atom(_)) => identifier(name).then(|| name.clone()),
        (Term::Atom(name), _) => {
            let args = list(args)?;
            match (name.as_str(), args) {
                ("__aliases__", parts) => alias(parts),
                ("__block__", [one]) => to_string(one),
                ("__block__", items) if !items.is_empty() => {
                    let lines: Option<Vec<String>> = items.iter().map(to_string).collect();
                    Some(lines?.join("\n"))
                }
                ("{}", items) => Some(format!("{{{}}}", arguments(items)?)),
                ("&", [Term::Integer(Integer::Small(position))]) => Some(format!("&{position}")),
                ("%{}", [update]) if matches!(triple(update), Some((Term::Atom(bar), _, _)) if bar == "|") =>
                {
                    let (_, _, parts) = triple(update)?;
                    let [map, pairs] = list(parts)? else {
                        return None;
                    };
                    Some(format!(
                        "%{{{} | {}}}",
                        simple(map)?,
                        map_pairs(list(pairs)?)?
                    ))
                }
                ("%{}", pairs) => Some(format!("%{{{}}}", map_pairs(pairs)?)),
                ("<<>>", segments) => bitstring(segments),
                ("%", [name, map]) => {
                    let inner = to_string(map)?;
                    Some(format!("%{}{}", to_string(name)?, inner.strip_prefix('%')?))
                }
                (op, [operand]) if unary(op).is_some() => {
                    let operand = simple(operand)?;
                    // Written together, `&&1` would be another operator:
                    // the formatter writes `& &1`. Its rules for other
                    // operators before an operator are not followed here.
                    let space = match (op, operand.chars().next()) {
                        ("not", _) | ("&", Some('&')) => " ",
                        (_, Some(c))
                            if !c.is_ascii_alphanumeric() && c != '_' && c != '"' && c != ':' =>
                        {
                            return None;
                        }
                        _ => "",
                    };
                    Some(format!("{op}{space}{operand}"))
                }
                (op, [left, right]) if binary(op) => {
                    // `=` is right-associative, so the formatter writes a
                    // match on its right without parentheses.
                    let right = match triple(right) {
                        Some((Term::Atom(inner), _, inner_args))
                            if op == "=" && inner == "=" && list(inner_args)?.len() == 2 =>
                        {
                            to_string(right)?
                        }
                        _ => simple(right)?,
                    };
                    let left = simple(left)?;
                    match op {
                        ".." | "//" => Some(format!("{left}{op}{right}")),
                        _ => Some(format!("{left} {op} {right}")),
                    }
                }
                (name, args) if identifier(name) && !has_do_block(args) => {
                    Some(format!("{name}({})", arguments(args)?))
                }
                _ => None,
            }
        }
        (callee, _) => {
            let args = list(args)?;
            let (dot, _, dot_args) = triple(callee)?;
            if atom(dot) != Some(".") {
                return None;
            }
            match list(dot_args)? {
                [function] => Some(format!("{}.({})", simple(function)?, arguments(args)?)),
                [receiver, Term::Atom(name)] => {
                    let receiver = simple(receiver)?;
                    let name = remote_name(name)?;
                    if args.is_empty() && is_true(meta, "no_parens") {
                        Some(format!("{receiver}.{name}"))
                    } else {
                        Some(format!("{receiver}.{name}({})", arguments(args)?))
                    }
                }
                _ => None,
            }
        }
    }
}

/// `Inspect.Float` and the formatter's `float_to_algebra/2`: a whole
/// number from 1.0 to 1.0e16 as an integer with `.0`, and any other as
/// `:erlang.float_to_binary(f, [:short])`, whose output this follows for
/// the numbers that need no exponent and no zeros added: a fraction of at
/// least 0.001, which `std::to_chars` writes as Rust's shortest decimal
/// does, and zero.
fn float(value: f64) -> Option<String> {
    let magnitude = value.abs();
    let text = if (1.0..1.0e16).contains(&magnitude) && value.fract() == 0.0 {
        format!("{value:.0}.0")
    } else if value == 0.0 {
        if value.is_sign_negative() {
            "-0.0"
        } else {
            "0.0"
        }
        .to_owned()
    } else if (0.001..1.0e16).contains(&magnitude) {
        let text = value.to_string();
        if !text.contains('.') {
            return None;
        }
        text
    } else {
        return None;
    };
    let (whole, fraction) = text.split_once('.')?;
    Some(format!("{}.{fraction}", underscored(whole)))
}

/// The formatter's `insert_underscores/1`: digits in threes from the
/// right, once there are six of them.
fn underscored(digits: &str) -> String {
    if let Some(rest) = digits.strip_prefix('-') {
        return format!("-{}", underscored(rest));
    }
    if digits.len() < 6 {
        return digits.to_owned();
    }
    let first = digits.len() % 3;
    let mut text = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && index % 3 == first % 3 {
            text.push('_');
        }
        text.push(digit);
    }
    text
}

/// The formatter's `bitstring_to_algebra/3`: segments, a segment's value
/// and its type joined by `::`, the type's parts by `-`. A first segment
/// that begins with `<<` or `~`, or a last one that ends with `>>`, would
/// be parenthesized; those, and types multiplied with `*`, are not
/// printed here.
fn bitstring(segments: &[Term]) -> Option<String> {
    let printed: Option<Vec<String>> = segments
        .iter()
        .map(|segment| match triple(segment) {
            Some((Term::Atom(op), _, args)) if op == "::" => {
                let [value, spec] = list(args)? else {
                    return None;
                };
                let spec = bitstring_spec(spec)?;
                if spec.starts_with(':') {
                    return None;
                }
                Some(format!("{}::{spec}", simple(value)?))
            }
            _ => simple(segment),
        })
        .collect();
    let printed = printed?.join(", ");
    if printed.starts_with("<<") || printed.starts_with('~') || printed.ends_with(">>") {
        return None;
    }
    Some(format!("<<{printed}>>"))
}

/// A segment's type: its parts joined by `-`, each printed as itself.
fn bitstring_spec(spec: &Term) -> Option<String> {
    match triple(spec) {
        Some((Term::Atom(op), _, args)) if op == "-" => {
            let [left, right] = list(args)? else {
                return None;
            };
            Some(format!("{}-{}", bitstring_spec(left)?, simple(right)?))
        }
        Some((Term::Atom(op), _, _)) if op == "*" => None,
        _ => simple(spec),
    }
}

/// An operand printed without parentheses: anything but an operator,
/// which a unary operator may still apply to a simple operand of.
fn simple(ast: &Term) -> Option<String> {
    if let Some((Term::Atom(name), _, Term::List { items, tail: None })) = triple(ast) {
        match (name.as_str(), items.as_slice()) {
            ("&", [Term::Integer(_)]) => {}
            ("&" | "...", [_]) => return None,
            (op, [_, _]) if binary(op) => return None,
            _ => {}
        }
    }
    to_string(ast)
}

fn has_do_block(args: &[Term]) -> bool {
    match args.last().and_then(list) {
        Some(pairs) => pairs.iter().any(|pair| match pair {
            Term::Tuple(items) if items.len() == 2 => atom(&items[0]) == Some("do"),
            _ => false,
        }),
        None => false,
    }
}

/// Call arguments, a keyword list last written without its brackets.
fn arguments(args: &[Term]) -> Option<String> {
    let mut printed = Vec::with_capacity(args.len());
    for (index, arg) in args.iter().enumerate() {
        let last = index + 1 == args.len();
        match (last, arg) {
            (true, Term::List { items, tail: None }) if keyword(items) => {
                printed.push(keyword_pairs(items)?)
            }
            _ => printed.push(to_string(arg)?),
        }
    }
    Some(printed.join(", "))
}

fn list_literal(items: &[Term]) -> Option<String> {
    // The formatter may print a list of integers as a charlist sigil.
    if !items.is_empty() && items.iter().all(|item| matches!(item, Term::Integer(_))) {
        return None;
    }
    if keyword(items) {
        return Some(format!("[{}]", keyword_pairs(items)?));
    }
    let printed: Option<Vec<String>> = items.iter().map(to_string).collect();
    Some(format!("[{}]", printed?.join(", ")))
}

/// A non-empty list of pairs whose keys are atoms.
fn keyword(items: &[Term]) -> bool {
    !items.is_empty()
        && items.iter().all(|item| matches!(item, Term::Tuple(pair) if pair.len() == 2 && matches!(pair[0], Term::Atom(_))))
}

fn keyword_pairs(items: &[Term]) -> Option<String> {
    let printed: Option<Vec<String>> = items
        .iter()
        .map(|item| match item {
            Term::Tuple(pair) => Some(format!(
                "{} {}",
                inspect_key(atom(&pair[0])?)?,
                to_string(&pair[1])?
            )),
            _ => None,
        })
        .collect();
    Some(printed?.join(", "))
}

fn map_pairs(pairs: &[Term]) -> Option<String> {
    if keyword(pairs) {
        return keyword_pairs(pairs);
    }
    let printed: Option<Vec<String>> = pairs
        .iter()
        .map(|pair| match pair {
            Term::Tuple(items) if items.len() == 2 => Some(format!(
                "{} => {}",
                to_string(&items[0])?,
                to_string(&items[1])?
            )),
            _ => None,
        })
        .collect();
    Some(printed?.join(", "))
}

/// An alias: its atoms joined, or a head that is no atom followed by them.
fn alias(parts: &[Term]) -> Option<String> {
    let (head, rest) = parts.split_first()?;
    let mut printed = match head {
        Term::Atom(name) => alias_part(name)?,
        other => simple(other)?,
    };
    for part in rest {
        printed.push('.');
        printed.push_str(&alias_part(atom(part)?)?);
    }
    Some(printed)
}

fn alias_part(name: &str) -> Option<String> {
    let mut chars = name.chars();
    (chars.next()?.is_ascii_uppercase() && chars.all(|c| c.is_ascii_alphanumeric() || c == '_'))
        .then(|| name.to_owned())
}

/// A string literal of printable ASCII, which needs no escape but for a
/// quote or a backslash; anything else is not printed.
fn string(bytes: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(bytes).ok()?;
    if text.contains("#{") || !text.chars().all(|c| (' '..='~').contains(&c)) {
        return None;
    }
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        if c == '"' || c == '\\' {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    Some(out)
}

/// `elixir_utils:var_info/2`: a variable's name, quoted, with its context
/// when it has one.
pub fn var_info(name: &str, kind: &Term) -> Option<String> {
    match kind {
        Term::Atom(context) if context == "nil" => Some(format!("\"{name}\"")),
        Term::Integer(_) => Some(format!("\"{name}\"")),
        Term::Atom(context) => Some(format!("\"{name}\" (context {})", inspect_atom(context)?)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(name: &str, args: Vec<Term>) -> Term {
        Term::call(Term::atom(name), Term::list(vec![]), Term::list(args))
    }

    fn var(name: &str) -> Term {
        Term::call(Term::atom(name), Term::list(vec![]), Term::atom("nil"))
    }

    #[test]
    fn prints_what_elixir_s_messages_show() {
        let pin_plus = call("+", vec![call("^", vec![var("x")]), Term::int(1)]);
        assert_eq!(to_string(&pin_plus).as_deref(), Some("^x + 1"));
        let block = call(
            "__block__",
            vec![call("&", vec![Term::int(1)]), Term::int(2)],
        );
        assert_eq!(to_string(&block).as_deref(), Some("&1\n2"));
        assert_eq!(
            to_string(&call("g", vec![var("x")])).as_deref(),
            Some("g(x)")
        );
        let options = Term::list(vec![Term::Tuple(vec![
            Term::atom("only"),
            Term::atom("everything"),
        ])]);
        assert_eq!(to_string(&options).as_deref(), Some("[only: :everything]"));
        assert_eq!(
            to_string(&Term::atom("Elixir.Nested.Name")).as_deref(),
            Some("Nested.Name")
        );
        assert_eq!(
            to_string(&Term::atom("with space")).as_deref(),
            Some(":\"with space\"")
        );
        assert_eq!(to_string(&Term::atom("Foo")).as_deref(), Some(":Foo"));
        assert_eq!(to_string(&Term::atom("+")).as_deref(), Some(":+"));
        let nested = call("+", vec![call("+", vec![var("a"), var("b")]), var("c")]);
        assert_eq!(to_string(&nested), None);
        let pair = call("{}", vec![var("x"), var("y")]);
        let matches = call("=", vec![var("x"), call("=", vec![var("y"), pair.clone()])]);
        assert_eq!(to_string(&matches).as_deref(), Some("x = y = {x, y}"));
        let left_nested = call("=", vec![call("=", vec![var("x"), var("y")]), pair]);
        assert_eq!(to_string(&left_nested), None);
    }

    /// What Elixir 1.20's `Macro.to_string/1` printed for each, run on
    /// the BEAM; the numbers it would print with an exponent are not
    /// printed.
    #[test]
    fn prints_numbers_bitstrings_and_map_updates_as_elixir_does() {
        let printed = |term: Term| to_string(&term);
        assert_eq!(printed(Term::int(123_456)).as_deref(), Some("123_456"));
        assert_eq!(
            printed(Term::int(-1_234_567)).as_deref(),
            Some("-1_234_567")
        );
        assert_eq!(printed(Term::int(12345)).as_deref(), Some("12345"));
        assert_eq!(
            printed(Term::Float(123_456.5)).as_deref(),
            Some("123_456.5")
        );
        assert_eq!(
            printed(Term::Float(1.0e15)).as_deref(),
            Some("1_000_000_000_000_000.0")
        );
        assert_eq!(printed(Term::Float(1000.0)).as_deref(), Some("1000.0"));
        assert_eq!(printed(Term::Float(-0.0)).as_deref(), Some("-0.0"));
        assert_eq!(printed(Term::Float(0.001)).as_deref(), Some("0.001"));
        assert_eq!(printed(Term::Float(0.25)).as_deref(), Some("0.25"));
        assert_eq!(printed(Term::Float(1.0e16)), None);
        assert_eq!(printed(Term::Float(0.0005)), None);
        let integer_size = call("-", vec![var("integer"), call("size", vec![Term::int(1)])]);
        let segment = call("::", vec![Term::int(1), integer_size]);
        assert_eq!(
            printed(call("<<>>", vec![segment])).as_deref(),
            Some("<<1::integer-size(1)>>")
        );
        let binary = call("::", vec![var("x"), var("binary")]);
        let text = Term::Binary(b"a".to_vec());
        assert_eq!(
            printed(call("<<>>", vec![binary, text])).as_deref(),
            Some("<<x::binary, \"a\">>")
        );
        let nested = call("<<>>", vec![call("<<>>", vec![Term::int(1)])]);
        assert_eq!(printed(nested), None);
        let keyword = Term::list(vec![Term::Tuple(vec![Term::atom("a"), Term::int(1)])]);
        let update = call("|", vec![var("x"), keyword]);
        assert_eq!(
            printed(call("%{}", vec![update])).as_deref(),
            Some("%{x | a: 1}")
        );
        let pairs = Term::list(vec![Term::Tuple(vec![
            Term::Binary(b"a".to_vec()),
            Term::int(1),
        ])]);
        let update = call("|", vec![var("x"), pairs]);
        assert_eq!(
            printed(call("%{}", vec![update])).as_deref(),
            Some("%{x | \"a\" => 1}")
        );
        let long = call("f", vec![Term::Binary(vec![b'a'; 100])]);
        assert_eq!(printed(long), None);
    }
}
