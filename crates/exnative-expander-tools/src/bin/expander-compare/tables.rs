//! The expander's tables against the pinned sources they are written from:
//! `elixir_rewrite.erl`'s inline and rewrite rules, and the guard functions
//! and operators of OTP's `erl_internal.erl`. Each source is read as
//! written, one clause or macro use per line.

use std::collections::{BTreeMap, BTreeSet};

use exnative_expander::rewrite::{GUARD_BIFS, GUARD_OPERATORS, INLINE, REWRITTEN};

/// The differences between a table and what a source holds, each a line
/// to report; empty when they agree.
pub fn rewrite_differences(source: &str) -> Vec<String> {
    let defines: BTreeMap<String, String> = source
        .lines()
        .filter_map(|line| {
            line.strip_prefix("-define(")?
                .strip_suffix(").")?
                .split_once(", ")
        })
        .map(|(name, value)| (format!("?{name}"), unquote(value)))
        .collect();
    let module = |name: &str| -> String {
        let full = if name.starts_with('?') {
            defines.get(name).cloned().unwrap_or_default()
        } else {
            unquote(name)
        };
        full.strip_prefix("Elixir.")
            .map(str::to_owned)
            .unwrap_or(full)
    };
    let mut inline = BTreeSet::new();
    let mut rewritten = BTreeSet::new();
    let mut unread = Vec::new();
    for line in source.lines() {
        if let Some(arguments) = line
            .strip_prefix("?inline(")
            .and_then(|r| r.strip_suffix(");"))
        {
            match fields(arguments).as_slice() {
                [ex, function, arity, erl, erl_function] => {
                    inline.insert((
                        module(ex),
                        unquote(function),
                        arity.clone(),
                        module(erl),
                        unquote(erl_function),
                    ));
                }
                _ => unread.push(line.to_owned()),
            }
        } else if let Some(rest) = line.strip_prefix("inner_inline(ex_to_erl, ") {
            let parsed = rest
                .strip_suffix("};")
                .and_then(|rest| rest.split_once(") -> {"));
            match parsed.map(|(head, target)| (fields(head), fields(target))) {
                Some((head, target)) if head.len() == 3 && target.len() == 2 => {
                    inline.insert((
                        module(&head[0]),
                        unquote(&head[1]),
                        head[2].clone(),
                        module(&target[0]),
                        unquote(&target[1]),
                    ));
                }
                _ if rest.starts_with('_') => {}
                _ => unread.push(line.to_owned()),
            }
        } else if let Some(arguments) = line
            .strip_prefix("?rewrite(")
            .and_then(|r| r.strip_suffix(");"))
        {
            match fields(arguments).as_slice() {
                [ex, function, ex_arguments, ..] => {
                    let arity = ex_arguments.trim_start_matches('[').trim_end_matches(']');
                    rewritten.insert((
                        module(ex),
                        unquote(function),
                        fields(arity).len().to_string(),
                    ));
                }
                _ => unread.push(line.to_owned()),
            }
        }
    }
    let mut differences: Vec<String> = unread
        .into_iter()
        .map(|line| format!("cannot read {line}"))
        .collect();
    if inline.is_empty() || rewritten.is_empty() {
        differences.push("no ?inline or ?rewrite rule read".into());
    }
    let ours: BTreeSet<_> = INLINE
        .iter()
        .map(|&(m, f, a, em, ef)| {
            (
                m.to_owned(),
                f.to_owned(),
                a.to_string(),
                em.to_owned(),
                ef.to_owned(),
            )
        })
        .collect();
    differences.extend(set_differences("inline rule", &inline, &ours));
    let ours: BTreeSet<_> = REWRITTEN
        .iter()
        .map(|&(m, f, a)| (m.to_owned(), f.to_owned(), a.to_string()))
        .collect();
    differences.extend(set_differences("rewrite rule", &rewritten, &ours));
    differences
}

/// The differences between the guard tables and `erl_internal.erl`: its
/// `guard_bif/2` and `new_type_test/2` clauses that answer `true`, and the
/// `op_type/2` clauses that answer `arith`, `comp` or `bool`.
pub fn guard_differences(source: &str) -> Vec<String> {
    let mut bifs = BTreeSet::new();
    let mut operators = BTreeSet::new();
    for line in source.lines() {
        let Some((head, result)) = line.split_once(") -> ") else {
            continue;
        };
        let Some((function, arguments)) = head.split_once('(') else {
            continue;
        };
        let result = result.trim_end_matches([';', '.']);
        let entry = match fields(arguments).as_slice() {
            [name, arity] if arity.parse::<usize>().is_ok() => (unquote(name), arity.clone()),
            _ => continue,
        };
        match (function, result) {
            ("guard_bif" | "new_type_test", "true") => {
                bifs.insert(entry);
            }
            ("op_type", "arith" | "comp" | "bool") => {
                operators.insert(entry);
            }
            _ => {}
        }
    }
    let mut differences = Vec::new();
    if bifs.is_empty() || operators.is_empty() {
        differences.push("no guard function or operator read".into());
    }
    let table = |entries: &[(&str, usize)]| -> BTreeSet<(String, String)> {
        entries
            .iter()
            .map(|&(name, arity)| (name.to_owned(), arity.to_string()))
            .collect()
    };
    differences.extend(set_differences("guard function", &bifs, &table(GUARD_BIFS)));
    differences.extend(set_differences(
        "guard operator",
        &operators,
        &table(GUARD_OPERATORS),
    ));
    differences
}

fn set_differences<T: Ord + std::fmt::Debug>(
    what: &str,
    source: &BTreeSet<T>,
    ours: &BTreeSet<T>,
) -> Vec<String> {
    let mut differences: Vec<String> = source
        .difference(ours)
        .map(|entry| {
            format!("the pinned source has the {what} {entry:?}, the expander's table does not")
        })
        .collect();
    differences.extend(ours.difference(source).map(|entry| {
        format!("the expander's table has the {what} {entry:?}, the pinned source does not")
    }));
    differences
}

/// Comma-separated fields at the top level of brackets, trimmed.
fn fields(text: &str) -> Vec<String> {
    let (mut fields, mut current, mut depth, mut quoted) = (Vec::new(), String::new(), 0i32, false);
    for character in text.chars() {
        match character {
            '\'' => quoted = !quoted,
            '[' | '{' | '(' if !quoted => depth += 1,
            ']' | '}' | ')' if !quoted => depth -= 1,
            ',' if !quoted && depth == 0 => {
                fields.push(current.trim().to_owned());
                current.clear();
                continue;
            }
            _ => {}
        }
        current.push(character);
    }
    if !current.trim().is_empty() {
        fields.push(current.trim().to_owned());
    }
    fields
}

/// An atom as written, without its quotes.
fn unquote(text: &str) -> String {
    let text = text.trim();
    text.strip_prefix('\'')
        .and_then(|t| t.strip_suffix('\''))
        .unwrap_or(text)
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_fields_and_quoted_atoms() {
        assert_eq!(
            fields("?kernel, '!=', 2, erlang, '/='"),
            vec!["?kernel", "'!='", "2", "erlang", "'/='"]
        );
        assert_eq!(
            fields("?float, to_string, [Arg], erlang, f, [Arg, [short]]").len(),
            6
        );
        assert_eq!(unquote("'bnot'"), "bnot");
    }

    #[test]
    fn a_rule_missing_from_the_table_is_reported() {
        let source = "-define(kernel, 'Elixir.Kernel').\n?inline(?kernel, hd, 1, erlang, hd);\n?inline(?kernel, made_up, 1, erlang, made_up);\n?rewrite(?float, to_string, [Arg], erlang, float_to_binary, [Arg, [short]]);\n";
        let differences = rewrite_differences(source);
        assert!(
            differences
                .iter()
                .any(|d| d.contains("made_up") && d.contains("pinned source has"))
        );
        assert!(
            differences
                .iter()
                .any(|d| d.contains("expander's table has"))
        );
    }
}
