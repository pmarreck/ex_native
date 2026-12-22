//! Lower the value reports produced by the independent Kernel. Keep
//! evaluation order and the hygienic bindings, but format quoted source
//! at compile time. No syntax tree is needed in the executable.
use super::variable;
use exnative_expander::meta::{atom, list, triple};
use exnative_syntax::term::Term;

fn arguments<'a>(term: &'a Term, name: &str) -> Option<&'a [Term]> {
    let (head, _, args) = triple(term)?;
    (atom(head)? == name).then_some(())?;
    list(args)
}

fn source(term: &Term) -> Option<Term> {
    match term {
        Term::Tuple(pair) if pair.len() == 2 => {
            Some(Term::tuple(vec![source(&pair[0])?, source(&pair[1])?]))
        }
        Term::Tuple(_) => Some(Term::tuple(
            arguments(term, "{}")?
                .iter()
                .map(source)
                .collect::<Option<_>>()?,
        )),
        Term::List { items, tail: None } => {
            Some(Term::list(items.iter().map(source).collect::<Option<_>>()?))
        }
        Term::Integer(_) | Term::Float(_) | Term::Atom(_) | Term::Binary(_) => Some(term.clone()),
        _ => None,
    }
}

fn binding(left: &Term, right: &Term, name: &str) -> Option<()> {
    let (id, _, context) = triple(left)?;
    (atom(id)? == name && atom(context)? == "Elixir.Macro" && variable(left)? == variable(right)?)
        .then_some(())
}

// Drop only the literal switches consumed by dbg itself. Any option
// expression that reaches inspect still evaluates before the value.
fn settings(options: &Term) -> Option<(Term, bool, bool)> {
    let mut show = None;
    let mut colors = None;
    let mut rest = Vec::new();
    for option in list(options)? {
        let Term::Tuple(fields) = option else {
            return None;
        };
        let [key, value] = fields.as_slice() else {
            return None;
        };
        match atom(key)? {
            "print_location" => {
                let flag = match atom(value)? {
                    "true" => true,
                    "false" => false,
                    _ => return None,
                };
                show.get_or_insert(flag);
            }
            "syntax_colors" => {
                if !list(value)?.is_empty() {
                    return None;
                }
                colors = Some(false);
            }
            _ => rest.push(option.clone()),
        }
    }
    Some((
        Term::list(rest),
        show.unwrap_or(true),
        colors.unwrap_or(true),
    ))
}

pub(super) fn value(items: &[Term]) -> Result<Option<Vec<Term>>, String> {
    let Some(parts) = report_parts(items) else {
        return Ok(None);
    };
    let [setup, capture, report] = parts;
    render(setup, capture, report).map(Some).ok_or_else(|| "unsupported dbg value report: expected a printable expression and literal inspection options (custom syntax colors are not supported)".to_owned())
}

fn report_parts(items: &[Term]) -> Option<&[Term; 3]> {
    let parts: &[Term; 3] = items.try_into().ok()?;
    let [setup, capture, report] = parts;
    let (dot, _, args) = triple(report)?;
    let [module, function] = arguments(dot, ".")? else {
        return None;
    };
    if atom(module)? != "Elixir.Macro" || atom(function)? != "__dbg__" {
        return None;
    }
    let [result, _, options] = list(args)? else {
        return None;
    };
    let [opts, _] = arguments(setup, "=")? else {
        return None;
    };
    let [dest, _] = arguments(capture, "=")? else {
        return None;
    };
    binding(opts, options, "options")?;
    binding(dest, result, "to_debug")?;
    Some(parts)
}

fn render(setup: &Term, capture: &Term, report: &Term) -> Option<Vec<Term>> {
    let (_, meta, args) = triple(report)?;
    let [result, Term::Binary(location), options] = list(args)? else {
        return None;
    };
    let [opts, original] = arguments(setup, "=")? else {
        return None;
    };
    let [dest, tuple] = arguments(capture, "=")? else {
        return None;
    };
    let [tag, display, expr] = arguments(tuple, "{}")? else {
        return None;
    };
    if atom(tag)? != "value" {
        return None;
    }
    let code = exnative_expander::quoted::to_string(&source(display)?)?;
    let location = std::str::from_utf8(location).ok()?;
    let call = |head, args| Term::call(head, meta.clone(), Term::list(args));
    let remote = |module, name, args| {
        let target = call(Term::atom("."), vec![Term::atom(module), Term::atom(name)]);
        call(target, args)
    };
    let rendered = remote(
        "Elixir.Kernel",
        "inspect",
        vec![result.clone(), options.clone()],
    );
    let (inspect, show, colors) = settings(original)?;
    let heading = match (show, colors) {
        (false, _) => String::new(),
        (true, false) => format!("{location}\n"),
        (true, true) => format!("\x1b[36m\x1b[3m{location}\x1b[0m\n\x1b[0m"),
    };
    let (arrow, end) = if colors {
        ("\x1b[2m #=>\x1b[0m ", "\n\n\x1b[0m")
    } else {
        (" #=> ", "\n\n")
    };
    let prefix = format!("{heading}{code}{arrow}");
    let output = Term::list(vec![Term::binary(&prefix), rendered, Term::binary(end)]);
    Some(vec![
        call(Term::atom("="), vec![opts.clone(), inspect]),
        call(Term::atom("="), vec![dest.clone(), expr.clone()]),
        remote("Elixir.IO", "write", vec![output]),
        result.clone(),
    ])
}
