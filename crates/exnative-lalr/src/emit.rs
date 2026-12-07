//! Writes a grammar's tables as a Rust module: its terminals and
//! nonterminals, one `Production` variant per production (its head in
//! CamelCase and its place among that head's productions, documented with
//! the production), each rule's head and length, and each state's actions,
//! default reduction and gotos. The grammar's license notices, its
//! `SPDX-` comment lines, open the module, as tables derived from it.

use crate::table::{Action, Tables};
use crate::yrl::Grammar;
use std::fmt::Write;

/// `dot_call_identifier` as `DotCallIdentifier`; `$accept` as `Accept`.
fn camel(name: &str) -> String {
    name.split(['_', '$'])
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            chars.next().map_or(String::new(), |c| {
                c.to_ascii_uppercase().to_string() + chars.as_str()
            })
        })
        .collect()
}

/// The variant name of each rule: its head's, numbered from 1 among the
/// head's rules, except the start rule, `Accept`.
pub fn production_names(grammar: &Grammar) -> Vec<String> {
    let mut seen = vec![0usize; grammar.nonterminals.len()];
    grammar
        .rules
        .iter()
        .enumerate()
        .map(|(i, rule)| {
            if i == 0 {
                return "Accept".to_string();
            }
            seen[rule.head] += 1;
            format!(
                "{}{}",
                camel(&grammar.nonterminals[rule.head]),
                seen[rule.head]
            )
        })
        .collect()
}

fn rule_text(grammar: &Grammar, rule: usize) -> String {
    let r = &grammar.rules[rule];
    let body: Vec<&str> = r.body.iter().map(|&s| grammar.name(s)).collect();
    let body = if body.is_empty() {
        "'$empty'".to_string()
    } else {
        body.join(" ")
    };
    format!("{} -> {body}", grammar.nonterminals[r.head])
}

fn quoted(names: &[String]) -> String {
    let items: Vec<String> = names.iter().map(|n| format!("{n:?}")).collect();
    items.join(", ")
}

/// The module. `notices` are the grammar's license lines without their
/// comment marks; `source` says which grammar file it came from.
pub fn rust_module(grammar: &Grammar, tables: &Tables, notices: &[String], source: &str) -> String {
    let mut out = String::new();
    for notice in notices {
        writeln!(out, "// {notice}").unwrap();
    }
    writeln!(
        out,
        "//\n// The LALR(1) tables of\n// {source},\n\
         // which ExNative's generator (crates/exnative-lalr) derives from the\n\
         // grammar's productions and precedence table (decision 0013). The\n\
         // grammar's actions are not part of them. Generated: run\n\
         // `lalr-tables GRAMMAR --rust SOURCE` instead of editing.\n"
    )
    .unwrap();
    let (t, n, r, s) = (
        grammar.terminals.len(),
        grammar.nonterminals.len(),
        grammar.rules.len(),
        tables.states.len(),
    );
    writeln!(
        out,
        "pub const TERMINALS: [&str; {t}] = [{}];\n",
        quoted(&grammar.terminals)
    )
    .unwrap();
    writeln!(
        out,
        "pub const NONTERMINALS: [&str; {n}] = [{}];\n",
        quoted(&grammar.nonterminals)
    )
    .unwrap();
    let names = production_names(grammar);
    writeln!(
        out,
        "#[derive(Clone, Copy, Debug, PartialEq, Eq)]\npub enum Production {{"
    )
    .unwrap();
    for (i, name) in names.iter().enumerate() {
        writeln!(out, "    /// `{}`\n    {name},", rule_text(grammar, i)).unwrap();
    }
    writeln!(out, "}}\n").unwrap();
    writeln!(
        out,
        "pub struct Rule {{\n    pub head: u16,\n    pub length: u8,\n    pub production: Production,\n}}\n"
    )
    .unwrap();
    writeln!(out, "pub const RULES: [Rule; {r}] = [").unwrap();
    for (i, rule) in grammar.rules.iter().enumerate() {
        writeln!(
            out,
            "    Rule {{ head: {}, length: {}, production: Production::{} }},",
            rule.head,
            rule.body.len(),
            names[i]
        )
        .unwrap();
    }
    writeln!(out, "];\n").unwrap();
    writeln!(
        out,
        "#[derive(Clone, Copy, Debug, PartialEq, Eq)]\npub enum Action {{\n    Shift(u16),\n    Reduce(u16),\n    Accept,\n}}\n"
    )
    .unwrap();
    writeln!(
        out,
        "/// Each state's actions by terminal, sorted by terminal."
    )
    .unwrap();
    writeln!(out, "pub const ACTIONS: [&[(u8, Action)]; {s}] = [").unwrap();
    for state in &tables.states {
        let items: Vec<String> = state
            .actions
            .iter()
            .map(|(&terminal, &action)| {
                let action = match action {
                    Action::Shift(target) => format!("Action::Shift({target})"),
                    Action::Reduce(rule) => format!("Action::Reduce({rule})"),
                    Action::Accept => "Action::Accept".to_string(),
                };
                format!("({terminal}, {action})")
            })
            .collect();
        writeln!(out, "    &[{}],", items.join(", ")).unwrap();
    }
    writeln!(out, "];\n").unwrap();
    writeln!(
        out,
        "/// The rule each state reduces on a terminal it has no action for."
    )
    .unwrap();
    let defaults: Vec<String> = tables
        .states
        .iter()
        .map(|state| {
            state
                .default
                .map_or("None".into(), |rule| format!("Some({rule})"))
        })
        .collect();
    writeln!(
        out,
        "pub const DEFAULTS: [Option<u16>; {s}] = [{}];\n",
        defaults.join(", ")
    )
    .unwrap();
    writeln!(
        out,
        "/// Each state's gotos by nonterminal, sorted by nonterminal."
    )
    .unwrap();
    writeln!(out, "pub const GOTOS: [&[(u8, u16)]; {s}] = [").unwrap();
    for state in &tables.states {
        let items: Vec<String> = state
            .gotos
            .iter()
            .map(|(n, target)| format!("({n}, {target})"))
            .collect();
        writeln!(out, "    &[{}],", items.join(", ")).unwrap();
    }
    writeln!(out, "];").unwrap();
    out
}

/// The grammar's `SPDX-` comment lines, without their comment marks.
pub fn notices(text: &str) -> Vec<String> {
    text.lines()
        .map(|line| line.trim_start_matches('%').trim())
        .filter(|line| line.starts_with("SPDX-"))
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lalr::Automaton;
    use crate::yrl::read;

    #[test]
    fn names_productions_by_head_and_keeps_notices() {
        let text = "%% SPDX-License-Identifier: Apache-2.0\n\
                    Nonterminals e dot_call. Terminals x. Rootsymbol e.\n\
                    e -> x : x. e -> dot_call : x. dot_call -> x x : x.";
        let grammar = read(text).unwrap();
        assert_eq!(
            production_names(&grammar),
            ["Accept", "E1", "E2", "DotCall1"]
        );
        let tables = Tables::new(&grammar, &Automaton::new(&grammar));
        let module = rust_module(&grammar, &tables, &notices(text), "a test grammar");
        assert!(module.starts_with("// SPDX-License-Identifier: Apache-2.0\n"));
        assert!(module.contains("    /// `dot_call -> x x`\n    DotCall1,"));
        assert!(module.contains("Rule { head: 2, length: 2, production: Production::DotCall1 }"));
    }
}
