//! Runs a grammar's tables over a sequence of terminals, as yecc's
//! generated parser runs its own, without actions: it shifts, reduces
//! (taking a state's default reduction on a terminal it has no action for)
//! and accepts, or stops at the first terminal for which there is no
//! action. Where it stops is where yecc's parser reports a syntax error.

use crate::table::{Action, Tables};
use crate::yrl::Grammar;

/// `Ok` when the input is accepted, or the index of the terminal with no
/// action, `terminals.len()` for the end.
pub fn run(grammar: &Grammar, tables: &Tables, terminals: &[usize]) -> Result<(), usize> {
    let mut stack = vec![0usize];
    let mut at = 0;
    loop {
        let state = &tables.states[*stack.last().unwrap()];
        // The end symbol is terminal 0.
        let lookahead = terminals.get(at).copied().unwrap_or(0);
        let action = match state.actions.get(&lookahead) {
            Some(&action) => action,
            None => match state.default {
                Some(rule) => Action::Reduce(rule),
                None => return Err(at),
            },
        };
        match action {
            Action::Accept => return Ok(()),
            Action::Shift(target) => {
                stack.push(target);
                at += 1;
            }
            Action::Reduce(rule) => {
                let rule = &grammar.rules[rule];
                stack.truncate(stack.len() - rule.body.len());
                let from = &tables.states[*stack.last().unwrap()];
                stack.push(from.gotos[&rule.head]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lalr::Automaton;
    use crate::yrl::read;

    const ARITHMETIC: &str = "
Nonterminals e.
Terminals int '+' '*' '<'.
Rootsymbol e.
Nonassoc 50 '<'.
Left 100 '+'.
Left 200 '*'.
e -> e '+' e : x.
e -> e '*' e : x.
e -> e '<' e : x.
e -> int : x.
";

    fn parse(input: &str) -> Result<(), usize> {
        let grammar = read(ARITHMETIC).unwrap();
        let tables = Tables::new(&grammar, &Automaton::new(&grammar));
        let terminals: Vec<usize> = input
            .split(' ')
            .map(|name| grammar.terminals.iter().position(|t| t == name).unwrap())
            .collect();
        run(&grammar, &tables, &terminals)
    }

    #[test]
    fn accepts_and_stops_where_no_action_exists() {
        assert_eq!(parse("int + int * int"), Ok(()));
        assert_eq!(parse("int + + int"), Err(2));
        assert_eq!(parse("int +"), Err(2));
        // Nonassociative: the second `<` has no action.
        assert_eq!(parse("int < int < int"), Err(3));
        assert_eq!(parse("int < int + int"), Ok(()));
    }
}
