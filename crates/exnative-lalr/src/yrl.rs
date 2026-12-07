//! Reads a grammar in yecc's notation: its declarations, its operator
//! precedence table and its productions. These are a specification, not
//! code. A production's action is Erlang code; it is only skipped. The
//! line of the `:` before it identifies the production in a comparison
//! with yecc's tables: yecc keeps every token after the `:`, white space
//! included, and labels the action's code with the first one's line.

use std::collections::HashMap;

/// Associativity, ordered as Erlang orders the atoms yecc compares
/// (`left < nonassoc < none < right < unary`), since yecc's choices among
/// actions follow that order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Assoc {
    Left,
    Nonassoc,
    None,
    Right,
    Unary,
}

/// A precedence level and associativity; `(0, None)` is no precedence.
pub type Prec = (u32, Assoc);

pub const NO_PREC: Prec = (0, Assoc::None);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Symbol {
    Terminal(usize),
    Nonterminal(usize),
}

#[derive(Debug, Clone)]
pub struct Rule {
    /// A nonterminal.
    pub head: usize,
    /// The symbols, without yecc's `'$empty'`.
    pub body: Vec<Symbol>,
    /// The line of the `:` before the action, 0 for the start rule.
    pub action_line: usize,
}

#[derive(Debug)]
pub struct Grammar {
    /// Terminal names; the first is the end symbol.
    pub terminals: Vec<String>,
    /// Nonterminal names; the first is yecc's `'$accept'`.
    pub nonterminals: Vec<String>,
    /// The productions in their order; the first is `'$accept' -> root`.
    pub rules: Vec<Rule>,
    pub precedence: HashMap<Symbol, Prec>,
    /// The number of shift/reduce conflicts the grammar expects yecc to
    /// resolve by shifting.
    pub expect: usize,
}

impl Grammar {
    pub fn prec(&self, symbol: Symbol) -> Prec {
        self.precedence.get(&symbol).copied().unwrap_or(NO_PREC)
    }

    pub fn name(&self, symbol: Symbol) -> &str {
        match symbol {
            Symbol::Terminal(t) => &self.terminals[t],
            Symbol::Nonterminal(n) => &self.nonterminals[n],
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Atom(String),
    Var(String),
    Integer(u32),
    Str,
    Arrow,
    Colon,
    Dot,
}

struct Scanner<'a> {
    text: &'a [u8],
    at: usize,
    line: usize,
}

impl<'a> Scanner<'a> {
    fn peek(&self, offset: usize) -> Option<u8> {
        self.text.get(self.at + offset).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let c = self.peek(0)?;
        self.at += 1;
        if c == b'\n' {
            self.line += 1;
        }
        Some(c)
    }

    fn skip_space(&mut self) {
        while let Some(c) = self.peek(0) {
            if c == b'%' {
                while self.peek(0).is_some_and(|c| c != b'\n') {
                    self.bump();
                }
            } else if c.is_ascii_whitespace() {
                self.bump();
            } else {
                break;
            }
        }
    }

    /// A `.` that ends a form: followed by white space, a comment or the end.
    fn at_dot(&self) -> bool {
        self.peek(0) == Some(b'.')
            && self
                .peek(1)
                .is_none_or(|c| c.is_ascii_whitespace() || c == b'%')
    }

    /// Reads past a quoted atom or a string opened by `quote`, returning
    /// its content with escapes taken literally.
    fn quoted(&mut self, quote: u8) -> Result<String, String> {
        let line = self.line;
        self.bump();
        let mut content = Vec::new();
        loop {
            match self.bump() {
                None => return Err(format!("line {line}: unterminated quote")),
                Some(c) if c == quote => break,
                Some(b'\\') => content.extend(self.bump()),
                Some(c) => content.push(c),
            }
        }
        String::from_utf8(content).map_err(|_| format!("line {line}: invalid UTF-8"))
    }

    fn word(&mut self) -> String {
        let start = self.at;
        while self
            .peek(0)
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'@')
        {
            self.bump();
        }
        String::from_utf8_lossy(&self.text[start..self.at]).into_owned()
    }

    fn next(&mut self) -> Result<Option<(Token, usize)>, String> {
        self.skip_space();
        let line = self.line;
        let Some(c) = self.peek(0) else {
            return Ok(None);
        };
        let token = match c {
            b'\'' => Token::Atom(self.quoted(b'\'')?),
            b'"' => {
                self.quoted(b'"')?;
                Token::Str
            }
            b'-' if self.peek(1) == Some(b'>') => {
                self.at += 2;
                Token::Arrow
            }
            b':' => {
                self.bump();
                Token::Colon
            }
            b'.' if self.at_dot() => {
                self.bump();
                Token::Dot
            }
            b'0'..=b'9' => {
                let digits = self.word();
                Token::Integer(
                    digits
                        .parse()
                        .map_err(|_| format!("line {line}: bad integer {digits}"))?,
                )
            }
            b'a'..=b'z' => Token::Atom(self.word()),
            b'A'..=b'Z' | b'_' => Token::Var(self.word()),
            other => return Err(format!("line {line}: unexpected {:?}", other as char)),
        };
        Ok(Some((token, line)))
    }

    /// Skips an action through the `.` that ends its form. Strings, quoted
    /// atoms, character literals and comments may hold a `.`.
    fn action(&mut self) -> Result<(), String> {
        let first_line = self.line;
        loop {
            self.skip_space();
            match self.peek(0) {
                None => return Err(format!("line {first_line}: action without an end")),
                Some(b'.') if self.at_dot() => {
                    self.bump();
                    break;
                }
                Some(q @ (b'\'' | b'"')) => {
                    self.quoted(q)?;
                }
                Some(b'$') => {
                    self.bump();
                    if self.bump() == Some(b'\\') {
                        self.bump();
                    }
                }
                Some(_) => {
                    self.bump();
                }
            }
        }
        Ok(())
    }
}

fn atoms(tokens: &[(Token, usize)]) -> Result<Vec<String>, String> {
    tokens
        .iter()
        .map(|(token, line)| match token {
            Token::Atom(name) => Ok(name.clone()),
            other => Err(format!("line {line}: expected a symbol, found {other:?}")),
        })
        .collect()
}

/// The parts of a form before its action, or before its `.` if it has none.
fn form(scanner: &mut Scanner) -> Result<Option<Vec<(Token, usize)>>, String> {
    let mut tokens = Vec::new();
    loop {
        match scanner.next()? {
            None if tokens.is_empty() => return Ok(None),
            None => return Err("a form without an ending `.`".into()),
            Some((Token::Dot, _)) => return Ok(Some(tokens)),
            Some((Token::Colon, line)) => {
                tokens.push((Token::Colon, line));
                return Ok(Some(tokens));
            }
            Some(token) => tokens.push(token),
        }
    }
}

pub fn read(text: &str) -> Result<Grammar, String> {
    let mut scanner = Scanner {
        text: text.as_bytes(),
        at: 0,
        line: 1,
    };
    let (mut nonterminals, mut terminals) = (Vec::new(), Vec::new());
    let (mut root, mut end, mut expect) = (None, "$end".to_string(), 0);
    let mut precedence = Vec::new();
    // (head, body, action line, line)
    let mut productions = Vec::new();
    while let Some(tokens) = form(&mut scanner)? {
        let line = tokens[0].1;
        match &tokens[0].0 {
            Token::Var(word) => match word.as_str() {
                "Nonterminals" => nonterminals.extend(atoms(&tokens[1..])?),
                "Terminals" => terminals.extend(atoms(&tokens[1..])?),
                "Rootsymbol" => root = atoms(&tokens[1..])?.pop(),
                "Endsymbol" => end = atoms(&tokens[1..])?.pop().unwrap_or(end),
                "Expect" => match tokens.get(1) {
                    Some((Token::Integer(n), _)) => expect = *n as usize,
                    _ => return Err(format!("line {line}: Expect without a number")),
                },
                "Header" => {}
                "Erlang" => break,
                "Left" | "Right" | "Nonassoc" | "Unary" => {
                    let assoc = match word.as_str() {
                        "Left" => Assoc::Left,
                        "Right" => Assoc::Right,
                        "Nonassoc" => Assoc::Nonassoc,
                        _ => Assoc::Unary,
                    };
                    let Some((Token::Integer(level), _)) = tokens.get(1) else {
                        return Err(format!("line {line}: {word} without a level"));
                    };
                    for name in atoms(&tokens[2..])? {
                        precedence.push((name, (*level, assoc), line));
                    }
                }
                other => return Err(format!("line {line}: unknown declaration {other}")),
            },
            Token::Atom(head) => {
                if tokens.get(1).map(|t| &t.0) != Some(&Token::Arrow) {
                    return Err(format!("line {line}: expected `->` after {head}"));
                }
                let has_action = tokens.last().map(|t| &t.0) == Some(&Token::Colon);
                let body_end = tokens.len() - usize::from(has_action);
                let body = atoms(&tokens[2..body_end])?;
                let action_line = match tokens.last() {
                    Some((Token::Colon, colon)) => {
                        scanner.action()?;
                        *colon
                    }
                    _ => line,
                };
                productions.push((head.clone(), body, action_line, line));
            }
            other => return Err(format!("line {line}: unexpected {other:?}")),
        }
    }
    build(
        nonterminals,
        terminals,
        root,
        end,
        expect,
        precedence,
        productions,
    )
}

type Production = (String, Vec<String>, usize, usize);

fn build(
    nonterminals: Vec<String>,
    terminals: Vec<String>,
    root: Option<String>,
    end: String,
    expect: usize,
    precedence: Vec<(String, Prec, usize)>,
    productions: Vec<Production>,
) -> Result<Grammar, String> {
    let nonterminals: Vec<String> = std::iter::once("$accept".to_string())
        .chain(nonterminals)
        .collect();
    let terminals: Vec<String> = std::iter::once(end).chain(terminals).collect();
    let mut index = HashMap::new();
    for (i, name) in terminals.iter().enumerate() {
        if index.insert(name.clone(), Symbol::Terminal(i)).is_some() {
            return Err(format!("{name} is declared twice"));
        }
    }
    for (i, name) in nonterminals.iter().enumerate() {
        if index.insert(name.clone(), Symbol::Nonterminal(i)).is_some() {
            return Err(format!("{name} is declared twice"));
        }
    }
    let lookup = |name: &str, line: usize| {
        index
            .get(name)
            .copied()
            .ok_or_else(|| format!("line {line}: undeclared symbol {name}"))
    };
    let root = root.ok_or("no Rootsymbol")?;
    let Symbol::Nonterminal(root) = lookup(&root, 0)? else {
        return Err(format!("the root symbol {root} is a terminal"));
    };
    let mut rules = vec![Rule {
        head: 0,
        body: vec![Symbol::Nonterminal(root)],
        action_line: 0,
    }];
    for (head, body, action_line, line) in productions {
        let Symbol::Nonterminal(head) = lookup(&head, line)? else {
            return Err(format!("line {line}: the head {head} is a terminal"));
        };
        let body = body
            .iter()
            .filter(|name| name.as_str() != "$empty")
            .map(|name| lookup(name, line))
            .collect::<Result<Vec<_>, _>>()?;
        rules.push(Rule {
            head,
            body,
            action_line,
        });
    }
    let mut table = HashMap::new();
    for (name, prec, line) in precedence {
        if table.insert(lookup(&name, line)?, prec).is_some() {
            return Err(format!("line {line}: a second precedence for {name}"));
        }
    }
    if terminals.len() > 128 {
        return Err(format!("{} terminals, more than 128", terminals.len()));
    }
    Ok(Grammar {
        terminals,
        nonterminals,
        rules,
        precedence: table,
        expect,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMALL: &str = r#"
Header "%% a header" "%% two lines".
Nonterminals expr list.
Terminals int '+' '*' '.' ','.
Rootsymbol list.
Expect 1.
Left 100 '+'.
Left 200 '*' '.'.

%% A comment with a '.' in it.
list -> '$empty' : [].
list -> expr ',' list : ['$1' | '$3'].
expr -> expr '+' expr : {'+', "a.b", $., '$1', '$3'}.
expr -> expr '*'
  expr :
    {'*', '$1', '$3'}.
expr -> int : '$1'.

Erlang code.
anything(Here) -> is. not. read.
"#;

    #[test]
    fn reads_declarations_rules_and_action_lines() {
        let g = read(SMALL).unwrap();
        assert_eq!(g.terminals, ["$end", "int", "+", "*", ".", ","]);
        assert_eq!(g.nonterminals, ["$accept", "expr", "list"]);
        assert_eq!(g.expect, 1);
        assert_eq!(g.rules.len(), 6);
        assert_eq!(g.rules[0].body, [Symbol::Nonterminal(2)]);
        assert!(g.rules[1].body.is_empty());
        assert_eq!(g.rules[1].action_line, 11);
        assert_eq!(g.rules[3].action_line, 13);
        // The `:` of a rule split over lines, not its action's line.
        assert_eq!(g.rules[4].action_line, 15);
        assert_eq!(g.prec(Symbol::Terminal(2)), (100, Assoc::Left));
        assert_eq!(g.prec(Symbol::Terminal(4)), (200, Assoc::Left));
        assert_eq!(g.prec(Symbol::Terminal(1)), NO_PREC);
    }

    #[test]
    fn rejects_undeclared_symbols_and_duplicates() {
        let undeclared = SMALL.replace("expr -> int", "expr -> float");
        assert!(
            read(&undeclared)
                .unwrap_err()
                .contains("undeclared symbol float")
        );
        let twice = SMALL.replace("Left 100 '+'.", "Left 100 '+'.\nRight 5 '+'.");
        assert!(read(&twice).unwrap_err().contains("a second precedence"));
    }

    #[test]
    fn orders_associativity_as_erlang_orders_atoms() {
        let mut names = ["left", "nonassoc", "none", "right", "unary"];
        names.sort();
        assert_eq!(names, ["left", "nonassoc", "none", "right", "unary"]);
        assert!(Assoc::Left < Assoc::Nonassoc && Assoc::Nonassoc < Assoc::None);
        assert!(Assoc::None < Assoc::Right && Assoc::Right < Assoc::Unary);
    }
}
