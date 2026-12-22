//! Kernel marks the case it expands from an if. Only diagnose a definite
//! predicate in that position. Leave both branches and all effects intact.
use super::{Diagnostic, Span};
use crate::direct::{location, tuple};
use exnative_eval::Value;
use exnative_expander::{
    meta::{self, atom, get, is_true, list, triple},
    quoted,
};
use exnative_syntax::term::Term;

use crate::direct::variable;
use std::collections::BTreeMap;

pub(in crate::direct) struct BoundLiteral {
    pub(in crate::direct) value: Value,
    // Only an actual literal assignment justifies printing an origin.
    // An alias may carry the same value through a different expression.
    pub(in crate::direct) origin: Option<(Span, String)>,
}
type Bindings = BTreeMap<u32, BoundLiteral>;

fn bound_predicate(
    operand: &Term,
    bindings: &Bindings,
    file: Option<&str>,
    span: &Span,
) -> Option<(Value, String)> {
    let (name, at, _) = triple(operand)?;
    if is_true(at, "generated") {
        return None;
    }
    let name = atom(name)?;
    let binding = bindings.get(&variable(operand)?)?;
    let (site, source) = binding.origin.as_ref()?;
    let ty = match &binding.value {
        Value::Atom(_) => source.as_str(),
        Value::Int(_) | Value::Big(_) => "integer()",
        Value::Float(_) => "float()",
        Value::Binary(_) => "binary()",
        _ => return None,
    };
    let file = file
        .filter(|_| site.file == span.file)
        .unwrap_or(&site.file);
    Some((
        binding.value.clone(),
        format!(
            "\nwhere \"{name}\" was given the type:\n\n    # type: {ty}\n    # from: {file}:{}:{}\n    {name} = {source}\n",
            site.line, site.column
        ),
    ))
}

fn predicate(
    expr: &Term,
    bindings: &Bindings,
    file: Option<&str>,
    span: &Span,
) -> Option<(bool, String, String)> {
    let (head, at, args) = triple(expr)?;
    let (dot, _, target) = triple(head)?;
    let [module, name] = list(target)? else {
        return None;
    };
    let [operand] = list(args)? else { return None };
    if atom(dot)? != "." || atom(module)? != "erlang" || is_true(at, "generated") {
        return None;
    }
    let name = atom(name)?;
    if name == "not" {
        let (result, text, note) = predicate(operand, bindings, file, span)?;
        return Some((!result, format!("not {text}"), note));
    }
    if !name.starts_with("is_") {
        return None;
    }
    let mut origin = String::new();
    if variable(operand).is_none() && !literal(operand) {
        return None;
    }
    // For unary type tests only the outer constructor matters. Never
    // evaluate an expression inside a container, or mistake a call's
    // three-element syntax tuple for a runtime tuple.
    let value = match operand {
        term if variable(term).is_some() => {
            let (value, note) = bound_predicate(term, bindings, file, span)?;
            origin = note;
            value
        }
        term if meta::is_literal(term) => Value::from_term(term)?,
        Term::List { .. } => Value::list(vec![]),
        Term::Tuple(pair) if pair.len() == 2 => Value::tuple(vec![]),
        term => match atom(triple(term)?.0)? {
            "%{}" => Value::map(vec![]),
            "{}" => Value::tuple(vec![]),
            _ => return None,
        },
    };
    let result = exnative_eval::erlang::call(name, vec![value])
        .ok()?
        .as_boolean()?;
    Some((
        result,
        format!("{name}({})", quoted::to_string(operand)?),
        origin,
    ))
}

fn literal(term: &Term) -> bool {
    match term {
        Term::List { items, tail: None } => items.iter().all(literal),
        Term::Tuple(pair) if pair.len() == 2 => pair.iter().all(literal),
        _ if meta::is_literal(term) => true,
        _ => matches!(triple(term), Some((head, _, args))
            if matches!(atom(head), Some("{}" | "%{}"))
                && list(args).is_some_and(|items| items.iter().all(literal))),
    }
}

fn warning(at: &Term, span: &Span, message: String) -> Diagnostic {
    let mut warning = Diagnostic::error("EXN-SOURCE", message).at(&location(at, span));
    warning.severity = "warning".into();
    warning
}

pub(in crate::direct) fn check(
    meta: &Term,
    subject: &Term,
    forms: &[Term],
    span: &Span,
    relative_file: Option<&str>,
    bindings: &Bindings,
    out: &mut Vec<Diagnostic>,
) {
    if is_true(meta, "generated") {
        return;
    }
    let Some((result, expression, note)) = predicate(subject, bindings, relative_file, span) else {
        return;
    };
    if let Some(marker) = get(meta, "type_check") {
        if matches!(tuple(marker), [kind, source] if atom(kind) == Some("case") && atom(source) == Some("if"))
            && let Some((_, at, _)) = triple(subject)
        {
            out.push(warning(at, span, format!(
                "the following conditional expression:\n\n    {expression}\n\nwill always evaluate to:\n\n    {result}\n{note}"
            )));
        }
        return;
    }
    // An explicit case over a singleton boolean can contain both an
    // impossible pattern and a catch-all after the only possible value.
    if meta::line(meta) <= 0 {
        return;
    }
    let mut covered = false;
    for form in forms {
        let Some((arrow, at, args)) = triple(form) else {
            break;
        };
        if atom(arrow) != Some("->") || is_true(at, "generated") {
            break;
        }
        let Some([head, _]) = list(args) else { break };
        let Some([pattern]) = list(head) else { break };
        if let Some(value) = atom(pattern) {
            if value == if result { "true" } else { "false" } {
                covered = true;
            } else if let Some(text) = quoted::to_string(pattern) {
                out.push(warning(at, span, format!(
                    "the following clause will never match:\n\n    {text} ->\n\nbecause it attempts to match on the result of:\n\n    {expression}\n\nwhich has type:\n\n    {result}\n"
                )));
            }
        } else {
            // A bare variable, including an ignored binding, accepts
            // everything. A guard or a pin has a list of arguments
            // instead of a variable context and needs a separate proof.
            if covered
                && let Some((Term::Atom(name), binding, Term::Atom(_))) = triple(pattern)
                && !is_true(binding, "generated")
            {
                let mut message = format!(
                    "the following clause cannot match because the previous clauses already matched all possible values:\n\n    {name} ->\n\nit attempts to match on the result of:\n\n    {expression}\n\nwhich has the already matched type:\n\n    {result}\n"
                );
                if !name.starts_with('_') {
                    let site = location(binding, span);
                    let file = relative_file
                        .filter(|_| site.file == span.file)
                        .unwrap_or(&site.file);
                    message.push_str(&format!(
                        "\nwhere \"{name}\" was given the type:\n\n    # type: {result}\n    # from: {file}:{}:{}\n    {name}\n",
                        site.line, site.column
                    ));
                }
                out.push(warning(at, span, message));
            }
            break;
        }
    }
}

#[test]
fn literal_predicates_warn_only_in_condition_position() {
    let source = r#"defmodule Predicate do
  def test(input) do
    a = if is_integer(:ok), do: :bad, else: :ok
    b = if is_integer(input), do: :yes, else: :no
    c = if is_map(%{value: 1}), do: 1, else: 2
    d = if true, do: :yes, else: :no
    {a, b, c, d, is_integer(:ok)}
  end
end"#;
    let program = crate::direct::lower("predicate.ex", source, Some(Default::default())).unwrap();
    let warnings = program
        .warnings
        .iter()
        .filter(|w| w.code == "EXN-SOURCE")
        .map(|w| {
            let span = w.span.as_ref().unwrap();
            (
                span.line,
                span.column,
                w.message.trim_end().ends_with("true"),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(warnings, [(3, 12, false), (5, 12, true)]);
}

#[test]
fn case_reports_impossible_and_exhausted_patterns_separately() {
    let source = r#"defmodule Predicate do
  def test do
    case is_integer(:ok) do
      true -> :never
      false -> :always
      _ -> :covered
    end
  end
end"#;
    let program = crate::direct::lower("predicate.ex", source, Some(Default::default())).unwrap();
    let lines: Vec<_> = program
        .warnings
        .iter()
        .filter(|w| w.code == "EXN-SOURCE")
        .map(|w| {
            (
                w.span.as_ref().unwrap().line,
                w.message.contains("already matched type"),
            )
        })
        .collect();
    assert_eq!(lines, [(4, false), (6, true)]);
}

#[test]
fn exhausted_bindings_trace_the_pattern_and_exclude_guards() {
    let source = r#"defmodule Labels do
  def named do
    case is_integer(:ok) do
      false -> :ok
      other -> other
      _ -> :fallback
    end
  end
  def ignored do
    case is_integer(:ok) do
      false -> :ok
      _other -> :never
      _ -> :fallback
    end
  end
  def guarded(input) do
    case is_integer(:ok) do
      false when input -> :maybe
      other -> other
      _ -> :fallback
    end
  end
  def unknown(input) do
    case is_integer(input) do
      false -> :ok
      other -> other
      _ -> :fallback
    end
  end
end"#;
    let p = crate::direct::lower("labels.ex", source, Some(Default::default())).unwrap();
    let warnings: Vec<_> = p
        .warnings
        .iter()
        .filter(|w| w.code == "EXN-SOURCE")
        .collect();
    assert_eq!(warnings.len(), 2);
    let find = |line| {
        warnings
            .iter()
            .find(|w| w.span.as_ref().unwrap().line == line)
            .unwrap()
            .message
            .as_str()
    };
    assert!(find(5).contains("\n    other ->\n"));
    assert!(find(5).ends_with("    # type: false\n    # from: labels.ex:5:7\n    other\n"));
    assert!(find(12).contains("\n    _other ->\n"));
    assert!(!find(12).contains("# from:"));
}

#[test]
fn report_the_assignment_of_the_tested_version_only() {
    let source = r#"defmodule Bound do
  def test(input) do
    value = :ok
    first = if is_integer(value), do: :bad, else: :ok
    value = input
    second = if is_integer(value), do: :yes, else: :no
    {first,second}
  end
  def other(value), do: if(is_atom(value), do: :yes, else: :no)
  def changed(input) do
    value = input
    first = if is_integer(value), do: :yes, else: :no
    value = 7
    {first, if(not is_integer(value), do: :bad, else: :ok)}
  end
end"#;
    let program = crate::direct::lower("bound.ex", source, Some(Default::default())).unwrap();
    let mut warnings = program
        .warnings
        .iter()
        .filter(|w| w.code == "EXN-SOURCE")
        .collect::<Vec<_>>();
    warnings.sort_by_key(|w| w.span.as_ref().unwrap().line);
    assert_eq!(warnings.len(), 2);
    assert_eq!(warnings[0].span.as_ref().unwrap().line, 4);
    assert_eq!(
        warnings[0].message,
        "the following conditional expression:\n\n    is_integer(value)\n\nwill always evaluate to:\n\n    false\n\nwhere \"value\" was given the type:\n\n    # type: :ok\n    # from: bound.ex:3:11\n    value = :ok\n"
    );
    assert_eq!(warnings[1].span.as_ref().unwrap().line, 14);
    assert!(
        warnings[1]
            .message
            .contains("not is_integer(value)\n\nwill always evaluate to:\n\n    false")
    );
    assert!(
        warnings[1]
            .message
            .ends_with("# type: integer()\n    # from: bound.ex:13:11\n    value = 7\n")
    );
}
