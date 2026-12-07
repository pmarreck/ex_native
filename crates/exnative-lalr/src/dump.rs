//! A parser's tables in a form two generators can be compared on: for each
//! state, the action on each terminal, the action on any other terminal and
//! the gotos. A reduction is named by its head, its length and the line of
//! its action, which identifies the rule. A reduction of an empty rule is named by its action and the state its
//! goto reaches, which is where yecc's code jumps.
//!
//! ```text
//! state N
//! on TERMINAL shift N | reduce HEAD LENGTH ACTION | reduce0 ACTION N | accept
//! else reduce HEAD LENGTH ACTION | reduce0 ACTION N | error
//! goto NONTERMINAL N
//! ```
//!
//! States are numbered by each generator in its own order; `compare` pairs
//! them from state 0 by following transitions.

use crate::table::{Action, Tables};
use crate::yrl::Grammar;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::fmt::Write;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    Shift(usize),
    Reduce(String, usize, String),
    Reduce0(String, usize),
    Accept,
    Error,
}

#[derive(Debug, Default)]
pub struct State {
    pub actions: BTreeMap<String, Act>,
    pub default: Option<Act>,
    pub gotos: BTreeMap<String, usize>,
}

#[derive(Debug, Default)]
pub struct Dump {
    pub states: BTreeMap<usize, State>,
}

fn reduction(grammar: &Grammar, tables: &Tables, state: usize, rule: usize) -> Act {
    let r = &grammar.rules[rule];
    let action = r.action_line.to_string();
    if r.body.is_empty() {
        Act::Reduce0(action, tables.states[state].gotos[&r.head])
    } else {
        Act::Reduce(grammar.nonterminals[r.head].clone(), r.body.len(), action)
    }
}

impl Dump {
    pub fn from_tables(grammar: &Grammar, tables: &Tables) -> Dump {
        let mut dump = Dump::default();
        for (s, table) in tables.states.iter().enumerate() {
            let mut state = State::default();
            for (&t, &action) in &table.actions {
                let act = match action {
                    Action::Accept => Act::Accept,
                    Action::Shift(target) => Act::Shift(target),
                    Action::Reduce(rule) => reduction(grammar, tables, s, rule),
                };
                state.actions.insert(grammar.terminals[t].clone(), act);
            }
            state.default = Some(match table.default {
                Some(rule) => reduction(grammar, tables, s, rule),
                None => Act::Error,
            });
            for (&n, &target) in &table.gotos {
                state.gotos.insert(grammar.nonterminals[n].clone(), target);
            }
            dump.states.insert(s, state);
        }
        dump
    }

    pub fn write(&self) -> String {
        let mut out = String::new();
        for (n, state) in &self.states {
            writeln!(out, "state {n}").unwrap();
            for (terminal, act) in &state.actions {
                writeln!(out, "on {terminal} {}", show(act)).unwrap();
            }
            if let Some(act) = &state.default {
                writeln!(out, "else {}", show(act)).unwrap();
            }
            for (nonterminal, target) in &state.gotos {
                writeln!(out, "goto {nonterminal} {target}").unwrap();
            }
        }
        out
    }

    pub fn parse(text: &str) -> Result<Dump, String> {
        let mut dump = Dump::default();
        let mut current = None;
        for (i, line) in text.lines().enumerate() {
            let words: Vec<&str> = line.split(' ').collect();
            let bad = || format!("line {}: {line}", i + 1);
            let number = |w: &str| w.parse::<usize>().map_err(|_| bad());
            match words.as_slice() {
                ["state", n] => {
                    let n = number(n)?;
                    if dump.states.insert(n, State::default()).is_some() {
                        return Err(format!("{}: state {n} twice", bad()));
                    }
                    current = Some(n);
                }
                ["on", terminal, rest @ ..] => {
                    let state = dump.states.get_mut(&current.ok_or_else(bad)?).unwrap();
                    let act = parse_act(rest).ok_or_else(bad)?;
                    if state.actions.insert(terminal.to_string(), act).is_some() {
                        return Err(format!("{}: a second action", bad()));
                    }
                }
                ["else", rest @ ..] => {
                    let state = dump.states.get_mut(&current.ok_or_else(bad)?).unwrap();
                    state.default = Some(parse_act(rest).ok_or_else(bad)?);
                }
                ["goto", nonterminal, target] => {
                    let state = dump.states.get_mut(&current.ok_or_else(bad)?).unwrap();
                    state.gotos.insert(nonterminal.to_string(), number(target)?);
                }
                _ => return Err(bad()),
            }
        }
        Ok(dump)
    }
}

fn show(act: &Act) -> String {
    match act {
        Act::Shift(n) => format!("shift {n}"),
        Act::Reduce(head, length, action) => format!("reduce {head} {length} {action}"),
        Act::Reduce0(action, n) => format!("reduce0 {action} {n}"),
        Act::Accept => "accept".into(),
        Act::Error => "error".into(),
    }
}

fn parse_act(words: &[&str]) -> Option<Act> {
    Some(match words {
        ["shift", n] => Act::Shift(n.parse().ok()?),
        ["reduce", head, length, action] => {
            Act::Reduce(head.to_string(), length.parse().ok()?, action.to_string())
        }
        ["reduce0", action, n] => Act::Reduce0(action.to_string(), n.parse().ok()?),
        ["accept"] => Act::Accept,
        ["error"] => Act::Error,
        _ => return None,
    })
}

/// Pairs the states of `ours` and `theirs` from state 0 through equal
/// transitions and returns the number of pairs, or the first difference.
/// Every state of either must be paired, each with exactly one.
struct Pairing {
    pairs: HashMap<usize, usize>,
    back: HashMap<usize, usize>,
    queue: VecDeque<usize>,
}

impl Pairing {
    fn link(&mut self, a: usize, b: usize) -> Result<(), String> {
        match (self.pairs.get(&a), self.back.get(&b)) {
            (Some(&pb), _) if pb != b => {
                Err(format!("our state {a} pairs with yecc's {pb} and {b}"))
            }
            (_, Some(&pa)) if pa != a => {
                Err(format!("yecc's state {b} pairs with our {pa} and {a}"))
            }
            (Some(_), _) => Ok(()),
            _ => {
                self.pairs.insert(a, b);
                self.back.insert(b, a);
                self.queue.push_back(a);
                Ok(())
            }
        }
    }
}

pub fn compare(ours: &Dump, theirs: &Dump) -> Result<usize, String> {
    let mut pairing = Pairing {
        pairs: HashMap::from([(0, 0)]),
        back: HashMap::from([(0, 0)]),
        queue: VecDeque::from([0]),
    };
    let mut paired = 0;
    while let Some(a) = pairing.queue.pop_front() {
        paired += 1;
        let b = pairing.pairs[&a];
        let mine = ours
            .states
            .get(&a)
            .ok_or(format!("our state {a} is missing"))?;
        let yours = theirs
            .states
            .get(&b)
            .ok_or(format!("yecc's state {b} is missing"))?;
        let at = |what: &str| format!("our state {a}, yecc's {b}, {what}");
        let terminals: BTreeSet<&String> =
            mine.actions.keys().chain(yours.actions.keys()).collect();
        let mut acts: Vec<(String, Option<&Act>, Option<&Act>)> = terminals
            .into_iter()
            .map(|t| (format!("on {t}"), mine.actions.get(t), yours.actions.get(t)))
            .collect();
        acts.push(("else".into(), mine.default.as_ref(), yours.default.as_ref()));
        for (what, x, y) in acts {
            match (x, y) {
                (Some(Act::Shift(p)), Some(Act::Shift(q))) => pairing.link(*p, *q)?,
                (Some(Act::Reduce0(r, p)), Some(Act::Reduce0(s, q))) if r == s => {
                    pairing.link(*p, *q)?
                }
                (Some(x), Some(y)) if !matches!(x, Act::Shift(_) | Act::Reduce0(..)) && x == y => {}
                _ => {
                    let show = |a: Option<&Act>| a.map_or("nothing".into(), show);
                    return Err(format!(
                        "{}: ours {}, yecc's {}",
                        at(&what),
                        show(x),
                        show(y)
                    ));
                }
            }
        }
        let nonterminals: BTreeSet<&String> = mine.gotos.keys().chain(yours.gotos.keys()).collect();
        for n in nonterminals {
            match (mine.gotos.get(n), yours.gotos.get(n)) {
                (Some(p), Some(q)) => pairing.link(*p, *q)?,
                (p, q) => {
                    return Err(format!(
                        "{}: ours {p:?}, yecc's {q:?}",
                        at(&format!("goto {n}"))
                    ));
                }
            }
        }
    }
    if paired != ours.states.len() || paired != theirs.states.len() {
        return Err(format!(
            "{paired} states paired of our {} and yecc's {}",
            ours.states.len(),
            theirs.states.len()
        ));
    }
    Ok(paired)
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "state 0\non x shift 1\nelse error\ngoto e 2\nstate 1\nelse reduce e 1 id\nstate 2\non $end accept\nelse error\n";

    #[test]
    fn writes_what_it_parses() {
        assert_eq!(Dump::parse(A).unwrap().write(), A);
    }

    #[test]
    fn pairs_states_numbered_differently() {
        let b = A
            .replace("shift 1", "shift 7")
            .replace("state 1", "state 7");
        assert_eq!(
            compare(&Dump::parse(A).unwrap(), &Dump::parse(&b).unwrap()),
            Ok(3)
        );
    }

    #[test]
    fn reports_a_different_action_or_an_unpaired_state() {
        let a = Dump::parse(A).unwrap();
        let reduce = A.replace("reduce e 1 id", "reduce e 1 12");
        let err = compare(&a, &Dump::parse(&reduce).unwrap()).unwrap_err();
        assert!(
            err.contains("else: ours reduce e 1 id, yecc's reduce e 1 12"),
            "{err}"
        );
        let extra = format!("{A}state 9\nelse error\n");
        let err = compare(&a, &Dump::parse(&extra).unwrap()).unwrap_err();
        assert!(
            err.contains("3 states paired of our 3 and yecc's 4"),
            "{err}"
        );
        let merged = A.replace("goto e 2", "goto e 1");
        assert!(compare(&a, &Dump::parse(&merged).unwrap()).is_err());
    }
}
