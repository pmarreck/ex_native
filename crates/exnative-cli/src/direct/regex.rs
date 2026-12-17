//! Lower the exact form produced for literal regexes. The expansion
//! validates with the frontend PCRE2. Generated programs compile the
//! pattern with the runtime PCRE2 and preserve explicit export semantics.
use super::{Lowering, expression, tuple};
use crate::diagnostic::Span;
use crate::wire::{Expr, Node, RegexOption};
use exnative_expander::meta::{atom, list, triple};
use exnative_syntax::term::Term;

fn export(term: &Term, source: &Term) -> Option<bool> {
    let (head, _, args) = triple(term)?;
    match list(args)? {
        [tag, Term::Binary(_), original, _, Term::Binary(_)]
            if atom(head) == Some("{}")
                && atom(tag) == Some("re_exported_pattern")
                && original == source =>
        {
            Some(true)
        }
        [pattern] => {
            let (dot, _, path) = triple(head)?;
            let [owner, method] = list(path)? else {
                return None;
            };
            if atom(dot) != Some(".") || atom(owner) != Some("re") || atom(method) != Some("import")
            {
                return None;
            }
            (export(pattern, source) == Some(true)).then_some(false)
        }
        _ => None,
    }
}

pub(super) fn literal(
    entries: &[Term],
    id: &str,
    span: &Span,
    refs: &mut Lowering,
) -> Result<Option<Node>, String> {
    let [tag, pattern, source, opts] = entries else {
        return Ok(None);
    };
    let field = |entry: &Term, key: &str| match tuple(entry) {
        [name, _] => atom(name) == Some(key),
        _ => false,
    };
    if !(field(tag, "__struct__")
        && atom(&tuple(tag)[1]) == Some("Elixir.Regex")
        && field(pattern, "re_pattern")
        && field(source, "source")
        && field(opts, "opts"))
    {
        return Ok(None);
    }
    let source = &tuple(source)[1];
    let options = &tuple(opts)[1];
    let (Term::Binary(bytes), Some(opts), Some(exported)) =
        (source, list(options), export(&tuple(pattern)[1], source))
    else {
        return Ok(None);
    };
    let mut flags = vec![];
    for option in opts {
        let flag = match tuple(option) {
            [key, value] if atom(key) == Some("newline") && atom(value) == Some("anycrlf") => {
                RegexOption::NewlineAnyCrlf
            }
            _ => atom(option)
                .and_then(RegexOption::from_atom)
                .ok_or("unsupported regex literal option")?,
        };
        if !matches!(flag, RegexOption::Export) {
            flags.push(flag)
        }
    }
    let program = Expr {
        id: format!("{id}.re_pattern"),
        span: span.clone(),
        node: Node::RegexProgram {
            source: super::bits::hex(bytes),
            options: flags,
            exported,
        },
    };
    let fields = vec![
        ("re_pattern".into(), program),
        (
            "source".into(),
            expression(source, format!("{id}.source"), span, refs)?,
        ),
        (
            "opts".into(),
            expression(options, format!("{id}.opts"), span, refs)?,
        ),
    ];
    Ok(Some(Node::Struct {
        module: "Elixir.Regex".into(),
        declared: vec!["re_pattern".into(), "source".into(), "opts".into()],
        fields,
        inspection: None,
    }))
}
