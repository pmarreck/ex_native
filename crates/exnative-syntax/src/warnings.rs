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
use std::collections::{BTreeMap, BTreeSet};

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

/// The warnings comparison over a run: the inputs Elixir warns on, those
/// whose warnings the parser reproduces, and the rest.
#[derive(Debug, Default)]
pub struct Ledger {
    /// Inputs with at least one warning from Elixir.
    pub warned: usize,
    /// Of those, the inputs whose warnings the parser reproduces.
    pub same: usize,
    /// Inputs with a warning the parser does not reproduce yet.
    pub missing: BTreeSet<String>,
    /// Inputs with a warning Elixir does not report there: always a failure.
    pub spurious: Vec<String>,
}

impl Ledger {
    pub fn record(&mut self, name: &str, expected: &Term, ours: &[Warning]) {
        let warned = !matches!(expected, Term::List { items, .. } if items.is_empty());
        self.warned += usize::from(warned);
        match compare(expected, ours) {
            Outcome::Same => self.same += usize::from(warned),
            Outcome::Missing => {
                self.missing.insert(name.to_owned());
            }
            Outcome::Spurious => self.spurious.push(name.to_owned()),
        }
    }

    /// The problems with the known gaps `listed`: an input missing a
    /// warning that the list does not name, and a listed input that no
    /// longer misses one, so that the list shrinks as the parser learns.
    pub fn unlisted_and_stale(&self, listed: &BTreeSet<String>) -> Vec<String> {
        let unlisted = self.missing.difference(listed).map(|name| {
            format!("UNWARNED {name}: Elixir warns where the parser does not, and the input is not listed")
        });
        let stale = listed.difference(&self.missing).map(|name| {
            format!("WARNED {name}: listed as lacking a warning, now has Elixir's warnings; remove it from the list")
        });
        unlisted.chain(stale).collect()
    }

    /// Whether the comparison passes, its problems and its summary line.
    /// A spurious warning always fails it. A missing one passes only for
    /// an input `listed` names, or while there are at most `at_most` of
    /// them; with neither given, every missing warning fails.
    pub fn verdict(
        &self,
        listed: Option<&BTreeSet<String>>,
        at_most: Option<usize>,
    ) -> (bool, Vec<String>, String) {
        let mut problems: Vec<String> = self
            .spurious
            .iter()
            .map(|name| {
                format!("SPURIOUS {name}: the parser's warnings are not a part of Elixir's")
            })
            .collect();
        if let Some(listed) = listed {
            problems.extend(self.unlisted_and_stale(listed));
        }
        let limit = match (listed, at_most) {
            (None, None) => Some(0),
            (_, limit) => limit,
        };
        if let Some(limit) = limit
            && self.missing.len() > limit
        {
            problems.push(format!(
                "UNWARNED: {} inputs lack a warning Elixir reports, more than the {limit} allowed",
                self.missing.len()
            ));
        }
        let summary = format!(
            "warnings: {} inputs Elixir warns on, {} with the same warnings; {} inputs lack one or more, {} with a spurious one",
            self.warned,
            self.same,
            self.missing.len(),
            self.spurious.len()
        );
        (problems.is_empty(), problems, summary)
    }
}

/// The oracle's warnings frames: the warnings of each input that has any,
/// by name. Each must name one of `names`, the inputs of the tree frames,
/// and hold status 1 and a list that is not empty; an input they do not
/// name has none.
pub fn read_recorded(bytes: &[u8], names: &[&str]) -> Result<BTreeMap<String, Term>, String> {
    let inputs: BTreeSet<&str> = names.iter().copied().collect();
    let mut recorded = BTreeMap::new();
    for frame in crate::frames::read(bytes)? {
        if !inputs.contains(frame.name.as_str()) {
            return Err(format!(
                "{}: warnings recorded for an input with no tree frame",
                frame.name
            ));
        }
        let warnings = crate::etf::decode(&frame.payload).map_err(|error| {
            format!("{}: recorded warnings do not decode: {error:?}", frame.name)
        })?;
        let listed = matches!(&warnings, Term::List { items, tail: None } if !items.is_empty());
        if frame.status != 1 || !listed {
            return Err(format!(
                "{}: a warnings frame must hold status 1 and a list that is not empty",
                frame.name
            ));
        }
        if recorded.insert(frame.name.clone(), warnings).is_some() {
            return Err(format!("{}: warnings recorded twice", frame.name));
        }
    }
    Ok(recorded)
}

/// The recorded warnings of the input `name`: `none` unless the oracle
/// recorded some.
pub fn recorded_for<'a>(
    recorded: &'a BTreeMap<String, Term>,
    name: &str,
    none: &'a Term,
) -> &'a Term {
    recorded.get(name).unwrap_or(none)
}

#[cfg(test)]
mod tests {
    use super::{Ledger, Outcome, Warning, compare, to_term};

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
    fn ledger_counts_and_checks_the_known_gaps() {
        let warning = Warning::new(1, Some(1), "w");
        let mut ledger = Ledger::default();
        ledger.record("quiet", &recorded(&[]), &[]);
        ledger.record(
            "reproduced",
            &recorded(std::slice::from_ref(&warning)),
            std::slice::from_ref(&warning),
        );
        ledger.record("lacking", &recorded(std::slice::from_ref(&warning)), &[]);
        ledger.record("invented", &recorded(&[]), std::slice::from_ref(&warning));
        assert_eq!((ledger.warned, ledger.same), (2, 1));
        assert_eq!(ledger.spurious, vec!["invented".to_owned()]);
        let listed = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
        assert!(ledger.unlisted_and_stale(&listed(&["lacking"])).is_empty());
        let problems = ledger.unlisted_and_stale(&listed(&["reproduced"]));
        assert_eq!(problems.len(), 2);
        assert!(problems[0].starts_with("UNWARNED lacking:"));
        assert!(problems[1].starts_with("WARNED reproduced:"));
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
