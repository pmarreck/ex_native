//! The parse actions of each state, with conflicts resolved as yecc
//! resolves them, and the default reduction yecc's generated parser takes
//! on any terminal a state has no clause for.
//!
//! yecc collects, for each state and terminal, the candidate actions of the
//! state's items and sorts them in Erlang's term order of its records:
//! `accept` first, then shifts by (target, position, precedence, rule
//! pointer), then reductions by rule pointer, which grows with the rules'
//! order. A shift's position is `z` when the terminal is the item's last
//! symbol and `a` otherwise. Its precedence is the terminal's, or the
//! rule's head's when the terminal is last and the head has one. A
//! reduction's precedence is that of the last of its symbols that has one,
//! the head counted after the body.

use crate::lalr::Automaton;
use crate::yrl::{Assoc, Grammar, NO_PREC, Prec, Symbol};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Action {
    Accept,
    Shift(usize),
    Reduce(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Candidate {
    Accept,
    /// target, position (`a` before `z`), precedence, rule, dot
    Shift(usize, bool, Prec, usize, usize),
    /// rule, precedence
    Reduce(usize, Prec),
}

#[derive(Debug, Default)]
pub struct StateTable {
    /// Actions by terminal, without the default reduction's terminals.
    pub actions: BTreeMap<usize, Action>,
    /// The rule reduced on any terminal without an action.
    pub default: Option<usize>,
    pub gotos: BTreeMap<usize, usize>,
}

#[derive(Debug, Default)]
pub struct Tables {
    pub states: Vec<StateTable>,
    /// Shift/reduce conflicts resolved by shifting for lack of precedence,
    /// which the grammar's `Expect` counts.
    pub default_shifts: usize,
    /// Conflicts resolved by precedence or associativity.
    pub resolved: usize,
    /// Conflicts between nonassociative operators, which leave no action.
    pub nonassociative: usize,
    /// Conflicts yecc reports as errors, with the choice it makes anyway.
    pub errors: Vec<String>,
}

/// The precedence of the last of `symbols` that has one.
fn last_prec(grammar: &Grammar, symbols: impl IntoIterator<Item = Symbol>) -> Prec {
    symbols
        .into_iter()
        .filter_map(|s| grammar.precedence.get(&s).copied())
        .last()
        .unwrap_or(NO_PREC)
}

enum Resolved {
    Action(Candidate),
    /// Equal precedence, both nonassociative: no action, an error.
    Nonassoc,
}

impl Tables {
    pub fn new(grammar: &Grammar, automaton: &Automaton) -> Tables {
        let mut tables = Tables::default();
        for (s, state) in automaton.states.iter().enumerate() {
            let mut candidates: BTreeMap<usize, Vec<Candidate>> = BTreeMap::new();
            for (item, &lookahead) in state.items.iter().zip(&state.lookaheads) {
                let rule = &grammar.rules[item.rule];
                match item.next(grammar) {
                    None => {
                        let candidate = if item.rule == 0 {
                            Candidate::Accept
                        } else {
                            let symbols = rule.body.iter().copied();
                            let head = Symbol::Nonterminal(rule.head);
                            Candidate::Reduce(item.rule, last_prec(grammar, symbols.chain([head])))
                        };
                        for t in (0..grammar.terminals.len()).filter(|t| lookahead >> t & 1 == 1) {
                            candidates.entry(t).or_default().push(candidate);
                        }
                    }
                    Some(Symbol::Terminal(t)) => {
                        let last = item.dot + 1 == rule.body.len();
                        let terminal = Symbol::Terminal(t);
                        let prec = if last {
                            last_prec(grammar, [terminal, Symbol::Nonterminal(rule.head)])
                        } else {
                            grammar.prec(terminal)
                        };
                        let target = state.transitions[&terminal];
                        let shift = Candidate::Shift(target, last, prec, item.rule, item.dot);
                        candidates.entry(t).or_default().push(shift);
                    }
                    Some(Symbol::Nonterminal(_)) => {}
                }
            }
            let mut table = StateTable::default();
            let mut nonassoc = false;
            let mut reductions: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
            for (t, mut list) in candidates {
                list.sort();
                list.dedup();
                let context = || format!("state {s}, terminal {}", grammar.terminals[t]);
                match tables.resolve(&list, &context) {
                    Resolved::Nonassoc => {
                        nonassoc = true;
                        tables.nonassociative += 1;
                    }
                    Resolved::Action(Candidate::Accept) => {
                        table.actions.insert(t, Action::Accept);
                    }
                    Resolved::Action(Candidate::Shift(target, ..)) => {
                        table.actions.insert(t, Action::Shift(target));
                    }
                    Resolved::Action(Candidate::Reduce(rule, _)) => {
                        table.actions.insert(t, Action::Reduce(rule));
                        reductions.entry(rule).or_default().push(t);
                    }
                }
            }
            // yecc groups a state's resolved actions with their terminals,
            // sorts the groups by their sorted terminal lists in Erlang's
            // order, puts the reductions after the shifts, and writes the
            // last reduction as a clause for any terminal; not when a
            // nonassociative conflict removed an action, as that group goes
            // after every reduction.
            let last = reductions.iter().max_by_key(|(_, terminals)| {
                let mut names: Vec<&str> = terminals
                    .iter()
                    .map(|&t| grammar.terminals[t].as_str())
                    .collect();
                names.sort_unstable();
                names
            });
            if !nonassoc && let Some((&rule, terminals)) = last {
                for t in terminals {
                    table.actions.remove(t);
                }
                table.default = Some(rule);
            }
            for (&symbol, &target) in &state.transitions {
                if let Symbol::Nonterminal(n) = symbol {
                    table.gotos.insert(n, target);
                }
            }
            tables.states.push(table);
        }
        tables
    }

    // SPDX-SnippetBegin
    // SPDX-License-Identifier: Apache-2.0
    // SPDX-SnippetCopyrightText: Copyright Ericsson AB 1996-2025. All Rights Reserved.
    //
    // `resolve` and `reduce_reduce` are adapted into Rust by ExNative from
    // `find_action_conflicts2` and `find_reduce_reduce` in OTP's
    // lib/parsetools/src/yecc.erl (decision 0013).

    /// yecc's `find_action_conflicts2` over one terminal's sorted actions.
    fn resolve(&mut self, list: &[Candidate], context: &dyn Fn() -> String) -> Resolved {
        match list {
            [only] => Resolved::Action(*only),
            [
                Candidate::Shift(target, last, prec, ..),
                second @ Candidate::Shift(other, ..),
                rest @ ..,
            ] if target == other && (!*last || *prec == NO_PREC) => {
                let list: Vec<Candidate> = std::iter::once(*second)
                    .chain(rest.iter().copied())
                    .collect();
                self.resolve(&list, context)
            }
            [
                first @ Candidate::Shift(target, true, ..),
                Candidate::Shift(other, ..),
                ..,
            ] if target == other => {
                self.errors.push(format!("{}: two final shifts", context()));
                Resolved::Action(*first)
            }
            [
                shift @ Candidate::Shift(_, _, (p1, a1), ..),
                reductions @ ..,
            ] => {
                let reduce = self.reduce_reduce(reductions, context);
                let Candidate::Reduce(_, (p2, a2)) = reduce else {
                    self.errors
                        .push(format!("{}: shift against accept", context()));
                    return Resolved::Action(*shift);
                };
                let (p1, p2) = (*p1, p2);
                let by_assoc = matches!(
                    (*a1, a2),
                    (Assoc::Left, Assoc::Left) | (Assoc::Right, Assoc::Right)
                );
                if p1 != p2 || by_assoc {
                    self.resolved += 1;
                }
                match (p1.cmp(&p2), *a1, a2) {
                    (std::cmp::Ordering::Greater, ..) => Resolved::Action(*shift),
                    (std::cmp::Ordering::Less, ..) => Resolved::Action(reduce),
                    (_, Assoc::Left, Assoc::Left) => Resolved::Action(reduce),
                    (_, Assoc::Right, Assoc::Right) => Resolved::Action(*shift),
                    (_, Assoc::Nonassoc, Assoc::Nonassoc) => Resolved::Nonassoc,
                    _ if p1 == 0 => {
                        self.default_shifts += 1;
                        Resolved::Action(*shift)
                    }
                    _ => {
                        self.errors
                            .push(format!("{}: shift/reduce at one precedence", context()));
                        Resolved::Action(*shift)
                    }
                }
            }
            reductions => Resolved::Action(self.reduce_reduce(reductions, context)),
        }
    }

    /// yecc's `find_reduce_reduce`: the higher precedence wins; at equal
    /// precedence the earlier rule does, as a reported error.
    fn reduce_reduce(&mut self, list: &[Candidate], context: &dyn Fn() -> String) -> Candidate {
        let mut chosen = list[0];
        for &next in &list[1..] {
            chosen = match (chosen, next) {
                (Candidate::Accept, reduce) => {
                    self.errors
                        .push(format!("{}: accept against a reduction", context()));
                    reduce
                }
                (Candidate::Reduce(_, (p1, _)), Candidate::Reduce(_, (p2, _))) if p1 != p2 => {
                    self.resolved += 1;
                    if p1 > p2 { chosen } else { next }
                }
                (first, _) => {
                    self.errors.push(format!("{}: reduce/reduce", context()));
                    first
                }
            };
        }
        chosen
    }
    // SPDX-SnippetEnd
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::yrl::read;

    fn tables(text: &str) -> (Grammar, Tables) {
        let grammar = read(text).unwrap();
        let automaton = Automaton::new(&grammar);
        let tables = Tables::new(&grammar, &automaton);
        (grammar, tables)
    }

    const ARITHMETIC: &str = "
Nonterminals e.
Terminals int '+' '*' '^' '<'.
Rootsymbol e.
Left 100 '+'.
Left 200 '*'.
Right 300 '^'.
Nonassoc 50 '<'.
e -> e '+' e : x.
e -> e '*' e : x.
e -> e '^' e : x.
e -> e '<' e : x.
e -> int : '$1'.
";

    /// The state after `e OP e`, where the reduction by OP's rule competes
    /// with shifting the next operator.
    fn after(grammar: &Grammar, automaton: &Automaton, rule: usize) -> usize {
        automaton
            .states
            .iter()
            .position(|s| s.items.iter().any(|i| i.rule == rule && i.dot == 3))
            .unwrap_or_else(|| {
                panic!(
                    "no state completes {}",
                    grammar.name(Symbol::Nonterminal(1))
                )
            })
    }

    #[test]
    fn resolves_by_precedence_and_associativity() {
        let (grammar, t) = tables(ARITHMETIC);
        let automaton = Automaton::new(&grammar);
        let terminal = |name: &str| grammar.terminals.iter().position(|t| t == name).unwrap();
        let plus = &t.states[after(&grammar, &automaton, 1)];
        // After `e + e`: `*` binds tighter (shift); `+` is left-associative
        // (reduce, here the default reduction).
        assert!(matches!(plus.actions[&terminal("*")], Action::Shift(_)));
        assert_eq!(plus.default, Some(1));
        assert!(!plus.actions.contains_key(&terminal("+")));
        // After `e ^ e`: right-associative, so `^` shifts.
        let power = &t.states[after(&grammar, &automaton, 3)];
        assert!(matches!(power.actions[&terminal("^")], Action::Shift(_)));
        // After `e < e`: `<` is nonassociative, so it has no action, and
        // the state then has no default reduction either; `+` binds
        // tighter and shifts; the end reduces.
        let less = &t.states[after(&grammar, &automaton, 4)];
        assert!(!less.actions.contains_key(&terminal("<")));
        assert_eq!(less.default, None);
        assert!(matches!(less.actions[&terminal("+")], Action::Shift(_)));
        assert_eq!(less.actions[&0], Action::Reduce(4));
        assert_eq!(t.default_shifts, 0);
        assert!(t.errors.is_empty(), "{:?}", t.errors);
    }

    #[test]
    fn shifts_without_precedence_and_counts_it() {
        // The dangling else: `if c s else s` shifts `else`.
        let (_, t) = tables(
            "Nonterminals s. Terminals 'if' 'else' c x. Rootsymbol s.
             s -> 'if' c s : x. s -> 'if' c s 'else' s : x. s -> x : x.",
        );
        assert_eq!(t.default_shifts, 1);
        assert!(t.errors.is_empty());
    }

    #[test]
    fn defaults_to_the_reduction_whose_terminals_sort_last() {
        // After `x`, `a -> x` reduces on `z` and `b -> x` on `y`: the
        // earlier rule's terminals sort last, so it is the default.
        let (grammar, t) = tables(
            "Nonterminals s a b. Terminals x y z. Rootsymbol s.
             s -> a z : x. s -> b y : x. a -> x : x. b -> x : x.",
        );
        let y = grammar.terminals.iter().position(|t| t == "y").unwrap();
        let state = t.states.iter().find(|s| s.default == Some(3)).unwrap();
        assert_eq!(state.actions[&y], Action::Reduce(4));
        assert_eq!(state.actions.len(), 1);
    }

    #[test]
    fn prefers_the_earlier_rule_at_equal_precedence_as_an_error() {
        let (_, t) = tables(
            "Nonterminals s a b. Terminals x. Rootsymbol s.
             s -> a : x. s -> b : x. a -> x : x. b -> x : x.",
        );
        assert_eq!(t.errors.len(), 1, "{:?}", t.errors);
        let state = t
            .states
            .iter()
            .find(|s| s.default.is_some_and(|r| r == 3 || r == 4));
        assert_eq!(state.unwrap().default, Some(3));
    }
}
