//! What `@derive {Inspect, options}` lets an inspector show of a struct.
//!
//! The options hide fields, which can hold passwords or tokens, so an
//! option that is not understood stops the expander. As in Elixir, the
//! derives set before `defstruct` count, `only` and `except` select the
//! shown fields, and an `optional` field is shown if it differs from its
//! default. `optional` does not show a field the others leave out.

use exnative_syntax::term::Term;

use crate::defstruct::Field;
use crate::meta::list;
use crate::state::Env;
use crate::{Expanded, unsupported};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DerivedInspect {
    /// The fields to show, in declared order.
    pub shown: Vec<String>,
    /// Those of `shown` left out while they have their default.
    pub optional: Vec<String>,
    /// Whether the options leave out a field, optional ones aside. The
    /// struct then prints as `#Name<..., ...>`.
    pub partial: bool,
}

/// The pending derive of Inspect for a struct of `fields`: `None` if it
/// shows every field, as without a derive.
pub(crate) fn read(e: &Env, fields: &[Field]) -> Expanded<Option<DerivedInspect>> {
    let attributes = e.attributes.borrow();
    if attributes.is_single("derive") {
        return unsupported("@derive set as an attribute that does not accumulate");
    }
    let mut derives = Vec::new();
    for value in attributes.accumulated_values("derive") {
        match list(value) {
            Some(items) => derives.extend(items),
            None => derives.push(value),
        }
    }
    let options = match derives.as_slice() {
        [] => return Ok(None),
        [Term::Atom(protocol)] if protocol == "Elixir.Inspect" => return Ok(None),
        [Term::Tuple(pair)] if let [Term::Atom(protocol), options] = pair.as_slice() => {
            if protocol != "Elixir.Inspect" {
                return unsupported(format!("@derive for protocol {protocol}"));
            }
            options
        }
        _ => return unsupported("more than one @derive for a struct"),
    };
    let names: Vec<&str> = fields
        .iter()
        .map(|(name, ..)| name.as_str())
        .filter(|name| *name != "__exception__")
        .collect();
    select(options, &names)
}

fn select(options: &Term, names: &[&str]) -> Expanded<Option<DerivedInspect>> {
    let Some(options) = list(options) else {
        return unsupported("@derive options of Inspect that are not a list");
    };
    let mut only = None;
    let mut except = None;
    let mut optional = None;
    for option in options {
        let Term::Tuple(pair) = option else {
            return unsupported("@derive options of Inspect that are not a keyword list");
        };
        let [Term::Atom(key), value] = pair.as_slice() else {
            return unsupported("@derive options of Inspect that are not a keyword list");
        };
        let chosen = match key.as_str() {
            "only" => &mut only,
            "except" => &mut except,
            "optional" => &mut optional,
            _ => return unsupported(format!("the option {key} of a derived Inspect")),
        };
        if chosen.is_some() {
            return unsupported(format!("a repeated option {key} of a derived Inspect"));
        }
        *chosen = Some(match value {
            Term::Atom(all) if key == "optional" && all == "all" => names.to_vec(),
            _ => selected(key, value, names)?,
        });
    }
    let except = except.unwrap_or_default();
    let optional = optional.unwrap_or_default();
    let shown: Vec<&str> = names
        .iter()
        .copied()
        .filter(|name| !except.contains(name))
        .filter(|name| only.as_ref().is_none_or(|only| only.contains(name)))
        .collect();
    let partial = shown.len() < names.len();
    let optional: Vec<_> = shown
        .iter()
        .filter(|name| optional.contains(name))
        .map(|name| (*name).to_owned())
        .collect();
    Ok((partial || !optional.is_empty()).then(|| DerivedInspect {
        shown: shown.into_iter().map(str::to_owned).collect(),
        optional,
        partial,
    }))
}

/// The fields a list names, each of the struct and named once.
fn selected<'a>(key: &str, value: &Term, names: &[&'a str]) -> Expanded<Vec<&'a str>> {
    let Some(items) = list(value) else {
        return unsupported(format!(
            "the option {key} of a derived Inspect without a list, which raises"
        ));
    };
    let mut chosen: Vec<&'a str> = Vec::with_capacity(items.len());
    for item in items {
        let name = names
            .iter()
            .find(|name| matches!(item, Term::Atom(field) if field == *name))
            .filter(|name| !chosen.contains(name));
        let Some(name) = name else {
            return unsupported(format!(
                "the option {key} of a derived Inspect with a field the struct lacks or a \
                 repeated one, which raises"
            ));
        };
        chosen.push(name);
    }
    Ok(chosen)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMES: [&str; 3] = ["b", "c", "a"];

    fn fields(names: &[&str]) -> Term {
        Term::list(names.iter().map(|name| Term::atom(name)).collect())
    }

    fn derived(options: Vec<(&str, Term)>) -> Expanded<Option<DerivedInspect>> {
        select(&Term::keywords(options), &NAMES)
    }

    fn shows(options: Vec<(&str, Term)>, shown: &[&str], optional: &[&str], partial: bool) {
        let owned = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
        assert_eq!(
            derived(options).expect("understood"),
            Some(DerivedInspect {
                shown: owned(shown),
                optional: owned(optional),
                partial,
            })
        );
    }

    #[test]
    fn options_select_fields_in_declared_order() {
        shows(vec![("only", fields(&["a", "c"]))], &["c", "a"], &[], true);
        shows(vec![("except", fields(&["b"]))], &["c", "a"], &[], true);
        shows(vec![("only", fields(&[]))], &[], &[], true);
        shows(
            vec![("except", fields(&["b"])), ("only", fields(&["b", "c"]))],
            &["c"],
            &[],
            true,
        );
        for all in [
            vec![],
            vec![("only", fields(&["a", "b", "c"]))],
            vec![("except", fields(&[]))],
        ] {
            assert_eq!(derived(all).expect("understood"), None);
        }
    }

    #[test]
    fn optional_fields_do_not_return_hidden_ones() {
        shows(
            vec![("optional", fields(&["a", "b"]))],
            &["b", "c", "a"],
            &["b", "a"],
            false,
        );
        shows(
            vec![
                ("except", fields(&["b"])),
                ("optional", fields(&["b", "a"])),
            ],
            &["c", "a"],
            &["a"],
            true,
        );
        shows(vec![("optional", Term::atom("all"))], &NAMES, &NAMES, false);
    }

    #[test]
    fn options_not_understood_stop_the_expander() {
        for wrong in [
            vec![("only", Term::atom("nil"))],
            vec![("only", Term::atom("all"))],
            vec![("except", fields(&["password"]))],
            vec![("except", fields(&["a", "a"]))],
            vec![("excpet", fields(&["a"]))],
            vec![("only", fields(&["a"])), ("only", fields(&["b"]))],
        ] {
            assert!(derived(wrong.clone()).is_err(), "{wrong:?}");
        }
        assert!(select(&Term::atom("only"), &NAMES).is_err());
    }
}
