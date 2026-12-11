//! Parse-time warnings as pinned Elixir reports them, and their comparison
//! with the oracle's recording (docs/plan_context/native-frontend.md).
//!
//! Elixir's tokenizer and parser collect warnings as `{location, message}`
//! pairs, which `:elixir.string_to_quoted/5` emits in order: the
//! tokenizer's once tokenizing succeeds, even when parsing then fails, and
//! the parser's only when parsing succeeds. tests/parser/oracle.exs records
//! each input's emitted warnings as a list of `{line, column or nil,
//! message}`, the message as a binary whether Elixir built it as a binary
//! or a charlist, since a user never sees the difference.

use crate::term::Term;

/// One warning: where Elixir places it and its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warning {
    pub line: usize,
    /// The column, when Elixir names one.
    pub column: Option<usize>,
    pub message: String,
}

impl Warning {
    pub fn new(line: usize, column: Option<usize>, message: impl Into<String>) -> Warning {
        Warning {
            line,
            column,
            message: message.into(),
        }
    }

    /// The warning as the oracle records it: `{line, column or nil, message}`.
    pub fn to_term(&self) -> Term {
        let column = match self.column {
            Some(column) => Term::int(column as i64),
            None => Term::atom("nil"),
        };
        Term::tuple(vec![
            Term::int(self.line as i64),
            column,
            Term::binary(&self.message),
        ])
    }
}

/// Warnings in the order Elixir emits them, as the oracle records them.
pub fn to_term(warnings: &[Warning]) -> Term {
    Term::list(warnings.iter().map(Warning::to_term).collect())
}

/// How the parser's warnings for one input compare with Elixir's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The same warnings, in the same order.
    Same,
    /// Some of Elixir's warnings, in Elixir's order, and no other: a
    /// warning the parser does not reproduce yet.
    Missing,
    /// A warning Elixir does not report there, or out of Elixir's order.
    Spurious,
}

/// Compares the parser's warnings with Elixir's recorded list.
pub fn compare(expected: &Term, ours: &[Warning]) -> Outcome {
    let Term::List { items, tail: None } = expected else {
        return Outcome::Spurious;
    };
    let ours: Vec<Term> = ours.iter().map(Warning::to_term).collect();
    if ours == *items {
        return Outcome::Same;
    }
    // Ours must be a subsequence of Elixir's to count as only missing some.
    let mut theirs = items.iter();
    if ours
        .iter()
        .all(|warning| theirs.any(|item| item == warning))
    {
        Outcome::Missing
    } else {
        Outcome::Spurious
    }
}

#[cfg(test)]
mod tests {
    use super::{Outcome, Warning, compare, to_term};

    fn recorded(warnings: &[Warning]) -> crate::term::Term {
        to_term(warnings)
    }

    #[test]
    fn same_missing_and_spurious() {
        let first = Warning::new(1, Some(3), "first");
        let second = Warning::new(2, None, "second");
        let both = recorded(&[first.clone(), second.clone()]);
        assert_eq!(
            compare(&both, &[first.clone(), second.clone()]),
            Outcome::Same
        );
        assert_eq!(compare(&recorded(&[]), &[]), Outcome::Same);
        assert_eq!(compare(&both, &[]), Outcome::Missing);
        assert_eq!(
            compare(&both, std::slice::from_ref(&second)),
            Outcome::Missing
        );
        assert_eq!(
            compare(&both, &[second.clone(), first.clone()]),
            Outcome::Spurious
        );
        assert_eq!(
            compare(&recorded(&[]), std::slice::from_ref(&first)),
            Outcome::Spurious
        );
        let moved = Warning::new(1, Some(4), "first");
        assert_eq!(compare(&both, &[moved]), Outcome::Spurious);
    }

    #[test]
    fn records_a_missing_column_as_nil() {
        let term = Warning::new(7, None, "text").to_term();
        assert_eq!(
            format!("{term:?}"),
            format!(
                "{:?}",
                crate::term::Term::tuple(vec![
                    crate::term::Term::int(7),
                    crate::term::Term::atom("nil"),
                    crate::term::Term::binary("text"),
                ])
            )
        );
    }
}
