//! Check user-written branches before expansion. An expanded if already
//! has a nil fallback, and generated cases need not look like source cases.

use exnative_syntax::term::{Integer, Term};

pub(crate) struct Missing {
    pub line: i64,
    pub column: Option<i64>,
    pub message: String,
}

fn list(term: &Term) -> Option<&[Term]> {
    match term {
        Term::List { items, tail: None } => Some(items),
        _ => None,
    }
}

fn triple(term: &Term) -> Option<(&Term, &Term, &Term)> {
    let Term::Tuple(parts) = term else {
        return None;
    };
    let [head, meta, args] = parts.as_slice() else {
        return None;
    };
    Some((head, meta, args))
}

fn keyword<'a>(term: &'a Term, key: &str) -> Option<&'a Term> {
    list(term)?.iter().find_map(|pair| {
        let Term::Tuple(parts) = pair else {
            return None;
        };
        match parts.as_slice() {
            [Term::Atom(name), value] if name == key => Some(value),
            _ => None,
        }
    })
}

fn kernel(receiver: &Term) -> bool {
    if let Term::Atom(name) = receiver {
        return name == "Elixir.Kernel";
    }
    let Some((Term::Atom(name), _, path)) = triple(receiver) else {
        return false;
    };
    name == "__aliases__"
        && match list(path) {
            Some([Term::Atom(module)]) => module == "Kernel",
            Some([Term::Atom(root), Term::Atom(module)]) => root == "Elixir" && module == "Kernel",
            _ => false,
        }
}

fn form(head: &Term) -> Option<&str> {
    if let Term::Atom(local) = head {
        return Some(local);
    }
    let (Term::Atom(dot), _, target) = triple(head)? else {
        return None;
    };
    let [receiver, Term::Atom(name)] = list(target)? else {
        return None;
    };
    (dot == "." && matches!(name.as_str(), "if" | "unless") && kernel(receiver)).then_some(name)
}

fn ends_in_wildcard(body: &Term) -> bool {
    let Some(last) = list(body).and_then(|clauses| clauses.last()) else {
        return false;
    };
    let Some((Term::Atom(arrow), _, args)) = triple(last) else {
        return false;
    };
    let Some([patterns, _]) = list(args) else {
        return false;
    };
    let Some([pattern]) = list(patterns) else {
        return false;
    };
    arrow == "->"
        && matches!(triple(pattern),
        Some((Term::Atom(name), _, Term::Atom(context))) if name == "_" && context == "nil")
}

fn missing(term: &Term) -> Option<Missing> {
    let (head, meta, args) = triple(term)?;
    let name = form(head)?;
    let args = list(args)?;
    // A pipe can supply the subject, leaving just the keyword list.
    match name {
        "if" | "unless" | "case" if matches!(args.len(), 1 | 2) => {}
        "with" => {}
        _ => return None,
    }
    let options = args.last()?;
    let body = keyword(options, "do")?;
    let requirement = match name {
        "case" if ends_in_wildcard(body) => return None,
        "case" => "a final unguarded `_ -> ...` clause",
        _ if keyword(options, "else").is_some() => return None,
        "with" => "an explicit `else` with matching clauses",
        _ => "an explicit `else` (use `else: nil` for nil)",
    };
    let position = |key| match keyword(meta, key)? {
        Term::Integer(Integer::Small(value)) => Some(*value),
        _ => None,
    };
    Some(Missing {
        line: position("line")?,
        column: position("column"),
        message: format!(
            "ExNative requires {requirement} for `{name}`. Set EXN_ALLOW_MISSING_ELSE=1 to allow Elixir's implicit behavior."
        ),
    })
}

/// Visit quoted code in source order, including branches nested in
/// arguments, keyword values, interpolation and literal containers.
pub(crate) fn check(tree: &Term) -> Result<(), Missing> {
    let mut pending = vec![tree];
    while let Some(term) = pending.pop() {
        if let Some(error) = missing(term) {
            return Err(error);
        }
        match term {
            Term::Tuple(parts) => match parts.as_slice() {
                // Only calls and variables are raw triples in quoted code.
                [head, _, args] => pending.extend([args, head]),
                _ => pending.extend(parts.iter().rev()),
            },
            Term::List { items, tail } => {
                pending.extend(tail.as_deref());
                pending.extend(items.iter().rev());
            }
            Term::Map(entries) => {
                for (key, value) in entries.iter().rev() {
                    pending.extend([value, key]);
                }
            }
            Term::Atom(_)
            | Term::Integer(_)
            | Term::Float(_)
            | Term::Binary(_)
            | Term::BitBinary { .. } => {}
        }
    }
    Ok(())
}

/// Apply the same source policy when Rust owns the whole frontend.
#[cfg(feature = "independent")]
pub(crate) fn check_source(file: &str, forms: &Term) -> Result<(), String> {
    if std::env::var_os("EXN_ALLOW_MISSING_ELSE").as_deref() == Some(std::ffi::OsStr::new("1")) {
        return Ok(());
    }
    check(forms).map_err(|error| {
        format!(
            "{file}:{}:{}: {}",
            error.line,
            error.column.unwrap_or(1),
            error.message
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use exnative_syntax::parse::{Options, string_to_quoted_with_warnings};

    fn validate(source: &str) -> Result<(), Missing> {
        let options = Options {
            columns: true,
            token_metadata: true,
        };
        let (tree, _) = string_to_quoted_with_warnings(source, "test.ex", options);
        check(&tree.unwrap_or_else(|error| panic!("{source}: {error:?}")))
    }

    #[test]
    fn requires_each_explicit_branch() {
        for source in [
            "if flag, do: :ok",
            "unless flag do :ok end",
            "Kernel.if(flag, do: :ok)",
            "Elixir.Kernel.unless(flag, do: :ok)",
            "flag |> if(do: :ok)",
            "with :ok <- action(), do: :ok",
            "with a <- x, b <- y do {a, b} end",
            "case x do true -> 1; false -> 0 end",
            "case x do other -> other end",
            "case x do _ when true -> 1 end",
            "case x do _ -> 1; :x -> 2 end",
            "case x do :_ -> 1 end",
            "case x do {_} -> 1 end",
            "case x do _ignored -> 1 end",
            "if flag, do: [else: true]",
            r##""#{if flag, do: :ok}""##,
        ] {
            assert!(validate(source).is_err(), "accepted {source}");
        }
    }

    #[test]
    fn reports_the_nested_form_at_its_own_position() {
        let Err(error) = validate("if x do\n  %{key: [unless(y, do: z)]}\nelse\n  nil\nend") else {
            panic!("accepted nested unless")
        };
        assert_eq!((error.line, error.column), (2, Some(11)));
        assert!(error.message.contains("`unless`"));
    }

    #[test]
    fn accepts_explicit_nil_and_does_not_confuse_unrelated_calls_or_data() {
        for source in [
            "if flag, do: :ok, else: nil",
            "unless flag do :ok else nil end",
            "with :ok <- action() do 1 else :error -> 0 end",
            "case flag do true -> 1; _ -> nil end",
            "case(flag, do: (_ -> nil))",
            "Other.if(flag, do: :ok)",
            "if(x)",
            "[:if, :unless, :case, :with, {:do, :else}]",
            "cond do x -> 1; true -> 0 end",
        ] {
            if let Err(error) = validate(source) {
                panic!("{source}: {}", error.message)
            }
        }
    }
}
