//! The first difference between a recorded expansion and the expander's,
//! with the owner's allowance for counter values (2026-12-15).
//!
//! Elixir stamps a variable, alias or directive a macro's code brings with
//! the module's counter, `counter: {Module, n}` in its metadata, taking
//! the next one each time a macro expands. The counter only tells such
//! names apart from the caller's and from other expansions' names: Elixir
//! compares counters for equality alone, never for order, so which
//! numbers they are cannot change what a program does, only whether two
//! are the same. The comparison therefore accepts the expander's counters
//! where they rename Elixir's one to one, within the module's payload:
//! each of Elixir's counters pairs with one of the expander's, of the
//! same module, and no two of Elixir's pair with the same one. Anywhere
//! else, an integer, and a `{:counter, ...}` tuple that is not metadata,
//! compares as it is.
//!
//! A regular expression's literal, `~r` of plain text, holds the pattern
//! PCRE2 compiled as Elixir expanded it, exported:
//! `:re.import({:re_exported_pattern, version, source, options, code})`.
//! OTP's version and compiled code are specific to its build of PCRE2.
//! ExNative's exchange reads such a pattern by its source and options
//! alone, so within that call the comparison accepts any binaries for
//! those two and compares the rest as it is (2026-12-15).

use exnative_syntax::term::Term;

/// The path to the first differing subterm and both subterms there, or
/// `None` when the terms are equal but for counters renamed one to one.
/// It descends into maps of the same keys, `.key` naming each value, and
/// compares floats by their bits.
pub fn difference(expected: &Term, actual: &Term) -> Option<(String, Term, Term)> {
    Walk::default().walk(expected, actual)
}

#[derive(Default)]
struct Walk {
    path: String,
    /// Elixir's counters, each paired with the expander's.
    counters: Vec<(Term, Term)>,
}

impl Walk {
    fn here(&self, expected: &Term, actual: &Term) -> Option<(String, Term, Term)> {
        let at = if self.path.is_empty() {
            "root".to_owned()
        } else {
            self.path.clone()
        };
        Some((at, expected.clone(), actual.clone()))
    }

    fn descend(&mut self, step: String, left: &Term, right: &Term) -> Option<(String, Term, Term)> {
        let length = self.path.len();
        self.path.push_str(&step);
        let found = self.walk(left, right);
        self.path.truncate(length);
        found
    }

    fn walk(&mut self, expected: &Term, actual: &Term) -> Option<(String, Term, Term)> {
        match (
            without_compiled_code(expected),
            without_compiled_code(actual),
        ) {
            (Some(elixir), Some(ours)) => self.compare(&elixir, &ours),
            _ => self.compare(expected, actual),
        }
    }

    fn compare(&mut self, expected: &Term, actual: &Term) -> Option<(String, Term, Term)> {
        match (expected, actual) {
            (Term::Tuple(left), Term::Tuple(right)) if left.len() == right.len() => {
                // A node of code, `{name, metadata, arguments}`, whose
                // middle is its metadata.
                let node = left.len() == 3 && is_list(&left[1]) && is_list(&right[1]);
                for (index, (l, r)) in left.iter().zip(right).enumerate() {
                    let found = if node && index == 1 {
                        self.metadata(l, r)
                    } else {
                        self.descend(format!("[{index}]"), l, r)
                    };
                    if found.is_some() {
                        return found;
                    }
                }
                None
            }
            (
                Term::List {
                    items: left,
                    tail: left_tail,
                },
                Term::List {
                    items: right,
                    tail: right_tail,
                },
            ) if left.len() == right.len() => {
                for (index, (l, r)) in left.iter().zip(right).enumerate() {
                    let found = self.descend(format!("[{index}]"), l, r);
                    if found.is_some() {
                        return found;
                    }
                }
                match (left_tail, right_tail) {
                    (None, None) => None,
                    (Some(l), Some(r)) => self.descend(".tail".into(), l, r),
                    _ => self.here(expected, actual),
                }
            }
            (Term::Map(left), Term::Map(right))
                if left.len() == right.len()
                    && left.iter().zip(right).all(|((a, _), (b, _))| a == b) =>
            {
                for ((key, l), (_, r)) in left.iter().zip(right) {
                    let name = match key {
                        Term::Atom(name) => name.clone(),
                        other => exnative_syntax::diff::elixir_like(other),
                    };
                    let found = self.descend(format!(".{name}"), l, r);
                    if found.is_some() {
                        return found;
                    }
                }
                None
            }
            (Term::Float(left), Term::Float(right)) if left.to_bits() == right.to_bits() => None,
            (Term::Float(_), _) | (_, Term::Float(_)) => self.here(expected, actual),
            _ if expected == actual => None,
            _ => self.here(expected, actual),
        }
    }

    /// A node's metadata, whose `counter` entries may rename Elixir's.
    fn metadata(&mut self, expected: &Term, actual: &Term) -> Option<(String, Term, Term)> {
        let length = self.path.len();
        self.path.push_str("[1]");
        let found = match (expected, actual) {
            (
                Term::List {
                    items: left,
                    tail: None,
                },
                Term::List {
                    items: right,
                    tail: None,
                },
            ) if left.len() == right.len() => {
                let mut found = None;
                for (index, (l, r)) in left.iter().zip(right).enumerate() {
                    found = match (counter(l), counter(r)) {
                        (Some(elixir), Some(ours)) if self.pairs(elixir, ours) => None,
                        (Some(_), Some(_)) => {
                            let at = format!("{}[{index}]", self.path);
                            Some((at, l.clone(), r.clone()))
                        }
                        _ => self.descend(format!("[{index}]"), l, r),
                    };
                    if found.is_some() {
                        break;
                    }
                }
                found
            }
            _ => self.walk(expected, actual),
        };
        self.path.truncate(length);
        found
    }

    /// Whether Elixir's counter pairs with the expander's: of the same
    /// module, and neither paired with another before.
    fn pairs(&mut self, elixir: &Term, ours: &Term) -> bool {
        let module = |counter: &Term| match counter {
            Term::Tuple(parts) => parts.first().cloned(),
            _ => None,
        };
        if module(elixir) != module(ours) {
            return false;
        }
        for (paired_elixir, paired_ours) in &self.counters {
            if paired_elixir == elixir || paired_ours == ours {
                return paired_elixir == elixir && paired_ours == ours;
            }
        }
        self.counters.push((elixir.clone(), ours.clone()));
        true
    }
}

fn is_list(term: &Term) -> bool {
    matches!(term, Term::List { .. })
}

/// A call `:re.import({:re_exported_pattern, version, source, options,
/// code})` with its version and code left empty, or `None` for any other
/// term.
fn without_compiled_code(term: &Term) -> Option<Term> {
    let Term::Tuple(call) = term else {
        return None;
    };
    let [dot, meta, Term::List { items, tail: None }] = call.as_slice() else {
        return None;
    };
    let ([Term::Tuple(pattern)], true) = (items.as_slice(), is_remote(dot, "re", "import")) else {
        return None;
    };
    let [
        braces,
        pattern_meta,
        Term::List {
            items: fields,
            tail: None,
        },
    ] = pattern.as_slice()
    else {
        return None;
    };
    let [tag, Term::Binary(_), source, options, Term::Binary(_)] = fields.as_slice() else {
        return None;
    };
    if *braces != Term::atom("{}") || *tag != Term::atom("re_exported_pattern") {
        return None;
    }
    let empty = || Term::Binary(Vec::new());
    let fields = vec![
        tag.clone(),
        empty(),
        source.clone(),
        options.clone(),
        empty(),
    ];
    let pattern = Term::Tuple(vec![
        braces.clone(),
        pattern_meta.clone(),
        Term::list(fields),
    ]);
    Some(Term::Tuple(vec![
        dot.clone(),
        meta.clone(),
        Term::list(vec![pattern]),
    ]))
}

/// Whether a call's head is `{:., _, [module, function]}`.
fn is_remote(dot: &Term, module: &str, function: &str) -> bool {
    let Term::Tuple(parts) = dot else {
        return false;
    };
    match parts.as_slice() {
        [Term::Atom(name), _, Term::List { items, tail: None }] if name == "." => matches!(
            items.as_slice(),
            [Term::Atom(m), Term::Atom(f)] if m == module && f == function
        ),
        _ => false,
    }
}

/// The value of a `{:counter, {module, n}}` entry.
fn counter(entry: &Term) -> Option<&Term> {
    let Term::Tuple(pair) = entry else {
        return None;
    };
    match pair.as_slice() {
        [Term::Atom(key), value @ Term::Tuple(parts)] if key == "counter" => match parts.as_slice()
        {
            [Term::Atom(_), Term::Integer(_)] => Some(value),
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A variable `x` of `Kernel`'s context, with the counter `{M, n}`.
    fn var(n: i64) -> Term {
        let counter = Term::tuple(vec![Term::atom("Elixir.M"), Term::int(n)]);
        Term::call(
            Term::atom("x"),
            Term::keywords(vec![("counter", counter)]),
            Term::atom("Elixir.Kernel"),
        )
    }

    fn pair(left: Term, right: Term) -> Term {
        Term::tuple(vec![left, right])
    }

    #[test]
    fn counters_renamed_one_to_one_match() {
        let elixir = pair(pair(var(40), var(41)), var(40));
        let ours = pair(pair(var(41), var(7)), var(41));
        assert_eq!(difference(&elixir, &ours), None);
    }

    #[test]
    fn two_counters_merged_or_one_split_differ() {
        let merged = difference(&pair(var(1), var(2)), &pair(var(5), var(5)));
        assert_eq!(merged.map(|(at, ..)| at), Some("[1][1][0]".to_owned()));
        let split = difference(&pair(var(1), var(1)), &pair(var(5), var(6)));
        assert_eq!(split.map(|(at, ..)| at), Some("[1][1][0]".to_owned()));
    }

    #[test]
    fn a_counter_of_another_module_differs() {
        let other = Term::call(
            Term::atom("x"),
            Term::keywords(vec![(
                "counter",
                Term::tuple(vec![Term::atom("Elixir.N"), Term::int(40)]),
            )]),
            Term::atom("Elixir.Kernel"),
        );
        assert!(difference(&var(40), &other).is_some());
    }

    /// `:module.import(...)` of an exported pattern, or the same pattern
    /// bare when `module` is `None`.
    fn regex(
        version: &[u8],
        source: &str,
        option: &str,
        code: &[u8],
        module: Option<&str>,
    ) -> Term {
        let meta = || Term::list(vec![]);
        let pattern = Term::call(
            Term::atom("{}"),
            meta(),
            Term::list(vec![
                Term::atom("re_exported_pattern"),
                Term::Binary(version.to_vec()),
                Term::Binary(source.as_bytes().to_vec()),
                Term::list(vec![Term::atom("export"), Term::atom(option)]),
                Term::Binary(code.to_vec()),
            ]),
        );
        let Some(module) = module else {
            return pattern;
        };
        let dot = Term::call(
            Term::atom("."),
            meta(),
            Term::list(vec![Term::atom(module), Term::atom("import")]),
        );
        Term::call(dot, meta(), Term::list(vec![pattern]))
    }

    #[test]
    fn a_regex_compiled_by_pcre2_matches_one_by_its_source_and_options() {
        let elixir = regex(
            b"re-PCRE2..",
            "^a$",
            "caseless",
            &[83, 50, 82, 80],
            Some("re"),
        );
        let ours = regex(b"", "^a$", "caseless", b"", Some("re"));
        assert_eq!(difference(&elixir, &ours), None);
    }

    #[test]
    fn a_regex_of_another_source_or_options_differs() {
        let elixir = regex(b"re-PCRE2..", "^a$", "caseless", &[83], Some("re"));
        let source = difference(&elixir, &regex(b"", "^b$", "caseless", b"", Some("re")));
        assert_eq!(source.map(|(at, ..)| at), Some("[2][0][2][2]".to_owned()));
        let options = difference(&elixir, &regex(b"", "^a$", "dotall", b"", Some("re")));
        assert_eq!(
            options.map(|(at, ..)| at),
            Some("[2][0][2][3][1]".to_owned())
        );
    }

    #[test]
    fn compiled_code_outside_re_import_compares_as_it_is() {
        for module in [None, Some("other")] {
            let elixir = regex(b"re-PCRE2..", "^a$", "caseless", &[83], module);
            let ours = regex(b"", "^a$", "caseless", b"", module);
            assert!(difference(&elixir, &ours).is_some(), "{module:?}");
        }
    }

    #[test]
    fn a_counter_that_is_not_metadata_compares_as_it_is() {
        let literal = |n| {
            Term::list(vec![pair(
                Term::atom("counter"),
                Term::tuple(vec![Term::atom("Elixir.M"), Term::int(n)]),
            )])
        };
        assert!(difference(&literal(1), &literal(2)).is_some());
        let missing = Term::call(
            Term::atom("x"),
            Term::list(vec![]),
            Term::atom("Elixir.Kernel"),
        );
        assert!(difference(&var(1), &missing).is_some());
    }
}
