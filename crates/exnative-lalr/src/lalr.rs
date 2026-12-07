//! The LALR(1) automaton of a grammar: the LR(0) states, each an item set
//! closed under expansion of the nonterminal after its dot, and for every
//! item the terminals that may follow it (its lookahead). Lookaheads are
//! found by propagation: a closure item gets the terminals that can begin
//! what follows its nonterminal in the item that expanded it, plus that
//! item's lookahead when what follows can be empty; an item's lookahead
//! passes to the item its transition reaches. The least solution is the
//! LALR(1) lookahead, the same that merging the LR(1) states of equal
//! cores gives, which is how yecc defines its states.

use crate::yrl::{Grammar, Symbol};
use std::collections::{BTreeMap, HashMap};

/// A terminal set; `Grammar::read` refuses more than 128 terminals.
pub type Terminals = u128;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Item {
    pub rule: usize,
    pub dot: usize,
}

#[derive(Debug)]
pub struct State {
    /// The kernel items first, sorted, then the closure items in the order
    /// they were added.
    pub items: Vec<Item>,
    pub lookaheads: Vec<Terminals>,
    pub transitions: BTreeMap<Symbol, usize>,
}

pub struct Automaton {
    pub states: Vec<State>,
}

impl Item {
    pub fn next(self, grammar: &Grammar) -> Option<Symbol> {
        grammar.rules[self.rule].body.get(self.dot).copied()
    }
}

/// The terminals that can begin each nonterminal, and whether it can be
/// empty.
pub struct First {
    pub sets: Vec<Terminals>,
    pub empty: Vec<bool>,
}

impl First {
    pub fn new(grammar: &Grammar) -> First {
        let n = grammar.nonterminals.len();
        let mut first = First {
            sets: vec![0; n],
            empty: vec![false; n],
        };
        let mut changed = true;
        while changed {
            changed = false;
            for rule in &grammar.rules {
                let (set, empty) = first.of(&rule.body);
                let (old_set, old_empty) = (first.sets[rule.head], first.empty[rule.head]);
                first.sets[rule.head] |= set;
                first.empty[rule.head] |= empty;
                changed |= first.sets[rule.head] != old_set || first.empty[rule.head] != old_empty;
            }
        }
        first
    }

    /// The terminals that can begin `symbols`, and whether they can all be
    /// empty.
    pub fn of(&self, symbols: &[Symbol]) -> (Terminals, bool) {
        let mut set = 0;
        for symbol in symbols {
            match *symbol {
                Symbol::Terminal(t) => return (set | 1 << t, false),
                Symbol::Nonterminal(n) => {
                    set |= self.sets[n];
                    if !self.empty[n] {
                        return (set, false);
                    }
                }
            }
        }
        (set, true)
    }
}

fn closure(grammar: &Grammar, by_head: &[Vec<usize>], kernel: Vec<Item>) -> Vec<Item> {
    let mut items = kernel;
    let mut seen: std::collections::HashSet<Item> = items.iter().copied().collect();
    let mut at = 0;
    while at < items.len() {
        if let Some(Symbol::Nonterminal(n)) = items[at].next(grammar) {
            for &rule in &by_head[n] {
                let item = Item { rule, dot: 0 };
                if seen.insert(item) {
                    items.push(item);
                }
            }
        }
        at += 1;
    }
    items
}

impl Automaton {
    pub fn new(grammar: &Grammar) -> Automaton {
        let mut by_head = vec![Vec::new(); grammar.nonterminals.len()];
        for (i, rule) in grammar.rules.iter().enumerate() {
            by_head[rule.head].push(i);
        }
        let start = vec![Item { rule: 0, dot: 0 }];
        let mut index: HashMap<Vec<Item>, usize> = HashMap::from([(start.clone(), 0)]);
        let mut states = vec![State {
            items: closure(grammar, &by_head, start),
            lookaheads: Vec::new(),
            transitions: BTreeMap::new(),
        }];
        let mut at = 0;
        while at < states.len() {
            let mut kernels: BTreeMap<Symbol, Vec<Item>> = BTreeMap::new();
            for &item in &states[at].items {
                if let Some(symbol) = item.next(grammar) {
                    kernels.entry(symbol).or_default().push(Item {
                        rule: item.rule,
                        dot: item.dot + 1,
                    });
                }
            }
            for (symbol, mut kernel) in kernels {
                kernel.sort();
                let target = match index.get(&kernel) {
                    Some(&target) => target,
                    None => {
                        let target = states.len();
                        index.insert(kernel.clone(), target);
                        states.push(State {
                            items: closure(grammar, &by_head, kernel),
                            lookaheads: Vec::new(),
                            transitions: BTreeMap::new(),
                        });
                        target
                    }
                };
                states[at].transitions.insert(symbol, target);
            }
            at += 1;
        }
        let mut automaton = Automaton { states };
        automaton.lookaheads(grammar);
        automaton
    }

    fn lookaheads(&mut self, grammar: &Grammar) {
        let first = First::new(grammar);
        // Nodes are (state, item index); each has its lookahead and the
        // nodes it passes it to.
        let offsets: Vec<usize> = self
            .states
            .iter()
            .scan(0, |total, state| {
                let offset = *total;
                *total += state.items.len();
                Some(offset)
            })
            .collect();
        let total = offsets
            .last()
            .map_or(0, |&o| o + self.states.last().unwrap().items.len());
        let mut lookahead: Vec<Terminals> = vec![0; total];
        let mut passes: Vec<Vec<usize>> = vec![Vec::new(); total];
        for (s, state) in self.states.iter().enumerate() {
            let position: HashMap<Item, usize> = state
                .items
                .iter()
                .enumerate()
                .map(|(i, &item)| (item, i))
                .collect();
            for (i, &item) in state.items.iter().enumerate() {
                let node = offsets[s] + i;
                let Some(symbol) = item.next(grammar) else {
                    continue;
                };
                let target = state.transitions[&symbol];
                let advanced = Item {
                    rule: item.rule,
                    dot: item.dot + 1,
                };
                let target_items = &self.states[target].items;
                let j = target_items.iter().position(|&k| k == advanced).unwrap();
                passes[node].push(offsets[target] + j);
                if let Symbol::Nonterminal(n) = symbol {
                    let rest = &grammar.rules[item.rule].body[item.dot + 1..];
                    let (set, empty) = first.of(rest);
                    for (rule, _) in grammar
                        .rules
                        .iter()
                        .enumerate()
                        .filter(|(_, r)| r.head == n)
                    {
                        let expanded = offsets[s] + position[&Item { rule, dot: 0 }];
                        lookahead[expanded] |= set;
                        if empty {
                            passes[node].push(expanded);
                        }
                    }
                }
            }
        }
        // The start item is followed by the end symbol.
        lookahead[0] |= 1;
        let mut work: Vec<usize> = (0..total).collect();
        let mut queued = vec![true; total];
        while let Some(node) = work.pop() {
            queued[node] = false;
            for &next in &passes[node] {
                let merged = lookahead[next] | lookahead[node];
                if merged != lookahead[next] {
                    lookahead[next] = merged;
                    if !queued[next] {
                        queued[next] = true;
                        work.push(next);
                    }
                }
            }
        }
        for (s, state) in self.states.iter_mut().enumerate() {
            state.lookaheads = lookahead[offsets[s]..offsets[s] + state.items.len()].to_vec();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::yrl::read;

    /// The grammar of the Dragon Book's LALR example (4.55):
    /// S -> L = R | R, L -> * R | id, R -> L.
    const DRAGON: &str = "
Nonterminals s l r.
Terminals '=' '*' id.
Rootsymbol s.
s -> l '=' r : x.
s -> r : x.
l -> '*' r : x.
l -> id : x.
r -> l : x.
";

    fn state_with(automaton: &Automaton, kernel: &[Item]) -> usize {
        automaton
            .states
            .iter()
            .position(|s| s.items.starts_with(kernel))
            .unwrap()
    }

    #[test]
    fn builds_the_dragon_book_lalr_automaton() {
        let g = read(DRAGON).unwrap();
        let a = Automaton::new(&g);
        // The book's LR(0) collection has ten states.
        assert_eq!(a.states.len(), 10);
        let terminal = |name: &str| 1u128 << g.terminals.iter().position(|t| t == name).unwrap();
        // I2 = {S -> L . = R, R -> L .}: R -> L . is followed only by $end,
        // which is how LALR(1) resolves what SLR(1) cannot.
        let i2 = state_with(&a, &[Item { rule: 1, dot: 1 }, Item { rule: 5, dot: 1 }]);
        assert_eq!(a.states[i2].lookaheads[1], 1);
        // I8 = {R -> L .}, reached after `*`, is followed by = and $end.
        let i8 = a
            .states
            .iter()
            .position(|s| s.items == [Item { rule: 5, dot: 1 }])
            .unwrap();
        assert_eq!(a.states[i8].lookaheads[0], 1 | terminal("="));
    }

    #[test]
    fn first_sets_see_through_empty_nonterminals() {
        let g = read(
            "Nonterminals a b. Terminals x y. Rootsymbol a.
             a -> b y : x. b -> '$empty' : x. b -> x : x.",
        )
        .unwrap();
        let first = First::new(&g);
        assert!(first.empty[2] && !first.empty[1]);
        assert_eq!(first.sets[1], 1 << 1 | 1 << 2);
    }
}
