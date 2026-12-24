//! Pure Rust `EEx` compile-time tokenizer and SmartEngine compiler.

use exnative_eval::{Evaluated, Value, unsupported};
use exnative_syntax::parse::{Options, string_to_quoted};
use exnative_syntax::term::Term;

use crate::state::Loader;

pub(crate) fn call(
    function: &str,
    args: &[Value],
    loader: Option<&Loader>,
) -> Option<Evaluated<Value>> {
    match (function, args) {
        ("__compile_file__", [Value::Binary(path), opts, env]) => {
            Some(compile_file(path, opts, Some(env), loader))
        }
        ("__compile_string__", [Value::Binary(source), opts, _env]) => {
            Some(compile_string(source, opts))
        }
        ("compile_file", [Value::Binary(path)]) => {
            Some(compile_file(path, &Value::list(vec![]), None, loader))
        }
        ("compile_file", [Value::Binary(path), opts]) => {
            Some(compile_file(path, opts, None, loader))
        }
        ("compile_string", [Value::Binary(source)]) => {
            Some(compile_string(source, &Value::list(vec![])))
        }
        ("compile_string", [Value::Binary(source), opts]) => Some(compile_string(source, opts)),
        ("tokenize", [Value::Binary(source)]) => {
            Some(super::eex_tokenize::tokenize_api(source, None))
        }
        ("tokenize", [Value::Binary(source), opts]) => {
            Some(super::eex_tokenize::tokenize_api(source, Some(opts)))
        }
        _ => None,
    }
}

fn caller_file(env: Option<&Value>) -> Option<String> {
    match env? {
        Value::Binary(bytes) => std::str::from_utf8(bytes).ok().map(str::to_owned),
        Value::Map(entries) => entries.iter().find_map(|(k, v)| match (k, v) {
            (Value::Atom(name), Value::Binary(bytes)) if name == "file" => {
                std::str::from_utf8(bytes).ok().map(str::to_owned)
            }
            _ => None,
        }),
        _ => None,
    }
}

fn load_template(path: &str, caller: Option<&str>, loader: &Loader) -> Option<String> {
    if let Some(text) = (loader.0)(path) {
        return Some(text);
    }
    if let Some(caller_path) = caller {
        if let Some((pkg_root, _)) = caller_path.rsplit_once("/lib/") {
            let candidate = format!("{pkg_root}/{path}");
            if let Some(text) = (loader.0)(&candidate) {
                return Some(text);
            }
        }
        if let Some((dir, _)) = caller_path.rsplit_once('/') {
            let candidate = format!("{dir}/{path}");
            if let Some(text) = (loader.0)(&candidate) {
                return Some(text);
            }
        }
    }
    None
}

fn compile_file(
    path_bytes: &[u8],
    opts: &Value,
    env: Option<&Value>,
    loader: Option<&Loader>,
) -> Evaluated<Value> {
    let Some(loader) = loader else {
        return unsupported("EEx.compile_file requires a project file loader");
    };
    let Ok(path) = std::str::from_utf8(path_bytes) else {
        return unsupported("EEx.compile_file with non-UTF-8 path");
    };
    let caller = caller_file(env);
    let Some(source) = load_template(path, caller.as_deref(), loader) else {
        return unsupported(format!("EEx.compile_file could not read {path}"));
    };
    compile_source(&source, path, opts)
}

fn compile_string(source_bytes: &[u8], opts: &Value) -> Evaluated<Value> {
    let Ok(source) = std::str::from_utf8(source_bytes) else {
        return unsupported("EEx.compile_string with non-UTF-8 source");
    };
    compile_source(source, "nofile", opts)
}

#[derive(Debug)]
enum Token {
    Text(String),
    Expr { marker: char, body: String },
}

fn tokenize(source: &str, trim: bool) -> Evaluated<Vec<Token>> {
    let bytes = source.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0;
    let mut text_start = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == b'<' && bytes[i + 1] == b'%' {
            if i > text_start {
                tokens.push(Token::Text(source[text_start..i].to_owned()));
            }
            if i + 2 < bytes.len() && bytes[i + 2] == b'%' {
                tokens.push(Token::Text("<%".to_owned()));
                i += 3;
                text_start = i;
                continue;
            }
            let Some(rel_end) = source[i + 2..].find("%>") else {
                return unsupported("unclosed EEx tag <%");
            };
            let inner = &source[i + 2..i + 2 + rel_end];
            i = i + 2 + rel_end + 2;
            text_start = i;
            if inner.starts_with('#') {
                continue;
            }
            let (marker, body) = if let Some(rest) = inner.strip_prefix('=') {
                ('=', rest.trim().to_owned())
            } else if let Some(rest) = inner.strip_prefix('/') {
                ('/', rest.trim().to_owned())
            } else if let Some(rest) = inner.strip_prefix('|') {
                ('|', rest.trim().to_owned())
            } else {
                (' ', inner.trim().to_owned())
            };
            if marker == '/' || marker == '|' {
                return unsupported(format!("unsupported EEx marker <%{marker}"));
            }
            if trim {
                trim_adjacent_before(&mut tokens);
            }
            tokens.push(Token::Expr { marker, body });
            if trim && bytes.get(i) == Some(&b'\n') {
                i += 1;
                text_start = i;
            } else if trim && bytes.get(i..i + 2) == Some(b"\r\n") {
                i += 2;
                text_start = i;
            }
        } else {
            i += 1;
        }
    }
    if text_start < source.len() {
        tokens.push(Token::Text(source[text_start..].to_owned()));
    }
    Ok(tokens)
}

fn trim_adjacent_before(tokens: &mut [Token]) {
    if let Some(Token::Text(last)) = tokens.last_mut()
        && let Some(nl) = last.rfind('\n')
        && last[nl + 1..].chars().all(|c| c == ' ' || c == '\t')
    {
        last.truncate(nl + 1);
    }
}

fn parse_elixir(src: &str, file: &str) -> Option<Term> {
    string_to_quoted(
        src,
        file,
        Options {
            columns: false,
            token_metadata: false,
        },
    )
    .ok()
}

enum ExprKind {
    Complete(Term),
    Start,
    Middle,
    End,
}

fn classify(body: &str, file: &str) -> Evaluated<ExprKind> {
    if body == "end" || body.starts_with("end)") || body.starts_with("end]") {
        return Ok(ExprKind::End);
    }
    if let Some(ast) = parse_elixir(body, file) {
        return Ok(ExprKind::Complete(ast));
    }
    let as_start = format!("{body}\n:ok\nend");
    if parse_elixir(&as_start, file).is_some() {
        return Ok(ExprKind::Start);
    }
    let as_mid_if = format!("if true do\n:ok\n{body}\n:ok\nend");
    if parse_elixir(&as_mid_if, file).is_some() {
        return Ok(ExprKind::Middle);
    }
    let as_mid_case = format!("case :ok do\n_ -> :ok\n{body}\n:ok\nend");
    if parse_elixir(&as_mid_case, file).is_some() {
        return Ok(ExprKind::Middle);
    }
    let as_start_clause = format!("{body}\n_ -> :ok\nend");
    if parse_elixir(&as_start_clause, file).is_some() {
        return Ok(ExprKind::Start);
    }
    unsupported(format!("could not parse EEx expression: {body}"))
}

struct Frame {
    marker: char,
    header: String,
    branches: Vec<(Option<String>, Vec<Term>)>,
    current_mid: Option<String>,
    current_items: Vec<Term>,
}

fn compile_source(source: &str, file: &str, opts: &Value) -> Evaluated<Value> {
    let trim = match opts {
        Value::List { items, tail: None } => items.iter().any(|item| {
            matches!(item, Value::Tuple(pair)
                if matches!(pair.as_slice(), [Value::Atom(k), Value::Atom(v)]
                    if k == "trim" && v == "true"))
        }),
        _ => false,
    };
    let tokens = tokenize(source, trim)?;
    let mut stack: Vec<Frame> = Vec::new();
    let mut top: Vec<Term> = Vec::new();
    for token in tokens {
        match token {
            Token::Text(text) => {
                if !text.is_empty() {
                    let target = current_vec(&mut stack, &mut top);
                    target.push(emit_literal(&text));
                }
            }
            Token::Expr { marker, body } => match classify(&body, file)? {
                ExprKind::Complete(ast) => {
                    let ast = rewrite_assigns(ast);
                    let target = current_vec(&mut stack, &mut top);
                    target.push(emit_expr(marker, ast));
                }
                ExprKind::Start => {
                    stack.push(Frame {
                        marker,
                        header: body,
                        branches: Vec::new(),
                        current_mid: None,
                        current_items: Vec::new(),
                    });
                }
                ExprKind::Middle => {
                    let Some(frame) = stack.last_mut() else {
                        return unsupported(format!("unexpected EEx middle expression: {body}"));
                    };
                    let prev_mid = frame.current_mid.take();
                    let prev_items = std::mem::take(&mut frame.current_items);
                    frame.branches.push((prev_mid, prev_items));
                    frame.current_mid = Some(body);
                }
                ExprKind::End => {
                    let Some(mut frame) = stack.pop() else {
                        return unsupported("unexpected EEx <% end %> without matching start");
                    };
                    frame
                        .branches
                        .push((frame.current_mid.take(), frame.current_items));
                    let mut combined = String::new();
                    combined.push_str(&frame.header);
                    combined.push('\n');
                    let mut slots = Vec::new();
                    for (idx, (mid, items)) in frame.branches.into_iter().enumerate() {
                        if let Some(mid_src) = mid {
                            combined.push_str(&mid_src);
                            combined.push('\n');
                        }
                        if idx == 0 && items.is_empty() && matches_clause_header(&frame.header) {
                            continue;
                        }
                        let slot_name = format!("__exn_eex_slot_{idx}__");
                        combined.push_str(&slot_name);
                        combined.push('\n');
                        slots.push((slot_name, finish_buffer(items)));
                    }
                    combined.push_str(&body);
                    let Some(parsed) = parse_elixir(&combined, file) else {
                        return unsupported(format!(
                            "could not parse EEx block starting with: {}",
                            frame.header
                        ));
                    };
                    let substituted = substitute_slots(rewrite_assigns(parsed), &slots);
                    let target = current_vec(&mut stack, &mut top);
                    target.push(emit_expr(frame.marker, substituted));
                }
            },
        }
    }
    if !stack.is_empty() {
        return unsupported("unclosed EEx block");
    }
    let ast = finish_buffer(top);
    Value::from_term(&ast)
        .ok_or_else(|| exnative_eval::Stop::Unsupported("invalid EEx compiled AST".into()))
}

fn matches_clause_header(header: &str) -> bool {
    let trimmed = header.trim();
    (trimmed.starts_with("case ") || trimmed.starts_with("cond ") || trimmed == "cond do")
        && trimmed.ends_with("do")
}

fn current_vec<'a>(stack: &'a mut [Frame], top: &'a mut Vec<Term>) -> &'a mut Vec<Term> {
    match stack.last_mut() {
        Some(frame) => &mut frame.current_items,
        None => top,
    }
}

fn emit_literal(text: &str) -> Term {
    Term::tuple(vec![Term::atom("__eex_lit__"), Term::binary(text)])
}

fn emit_expr(marker: char, ast: Term) -> Term {
    let tag = if marker == '=' {
        "__eex_out__"
    } else {
        "__eex_stmt__"
    };
    Term::tuple(vec![Term::atom(tag), ast])
}

fn finish_buffer(items: Vec<Term>) -> Term {
    let mut stmts: Vec<Term> = Vec::new();
    let mut parts: Vec<Term> = Vec::new();
    let mut var_counter = 0usize;
    for item in items {
        let Term::Tuple(mut pair) = item else {
            continue;
        };
        if pair.len() != 2 {
            continue;
        }
        let payload = pair.pop().unwrap();
        let Term::Atom(tag) = pair.pop().unwrap() else {
            continue;
        };
        match tag.as_str() {
            "__eex_lit__" => parts.push(payload),
            "__eex_stmt__" => stmts.push(payload),
            "__eex_out__" => {
                let var = Term::call(
                    Term::atom(&format!("__eex_v{var_counter}__")),
                    Term::list(vec![]),
                    Term::atom("Elixir.EEx.Engine"),
                );
                var_counter += 1;
                let to_str = Term::call(
                    Term::call(
                        Term::atom("."),
                        Term::list(vec![]),
                        Term::list(vec![
                            Term::atom("Elixir.String.Chars"),
                            Term::atom("to_string"),
                        ]),
                    ),
                    Term::list(vec![]),
                    Term::list(vec![payload]),
                );
                stmts.push(Term::call(
                    Term::atom("="),
                    Term::list(vec![]),
                    Term::list(vec![var.clone(), to_str]),
                ));
                parts.push(var);
            }
            _ => {}
        }
    }
    let result = if parts.is_empty() {
        Term::binary("")
    } else if parts.len() == 1 {
        parts.pop().unwrap()
    } else {
        let segs = parts
            .into_iter()
            .map(|p| {
                Term::call(
                    Term::atom("::"),
                    Term::list(vec![]),
                    Term::list(vec![
                        p,
                        Term::call(Term::atom("binary"), Term::list(vec![]), Term::atom("nil")),
                    ]),
                )
            })
            .collect();
        Term::call(Term::atom("<<>>"), Term::list(vec![]), Term::list(segs))
    };
    if stmts.is_empty() {
        result
    } else {
        stmts.push(result);
        Term::call(
            Term::atom("__block__"),
            Term::list(vec![]),
            Term::list(stmts),
        )
    }
}

fn rewrite_assigns(term: Term) -> Term {
    match term {
        Term::Tuple(parts) if parts.len() == 3 => {
            if let [
                Term::Atom(op),
                _,
                Term::List {
                    items: args,
                    tail: None,
                },
            ] = parts.as_slice()
                && op == "@"
                && let [Term::Tuple(inner)] = args.as_slice()
                && let [Term::Atom(name), _, Term::Atom(_)] = inner.as_slice()
            {
                let assigns_var =
                    Term::call(Term::atom("assigns"), Term::list(vec![]), Term::atom("nil"));
                return Term::call(
                    Term::call(
                        Term::atom("."),
                        Term::list(vec![]),
                        Term::list(vec![Term::atom("Elixir.Access"), Term::atom("get")]),
                    ),
                    Term::list(vec![]),
                    Term::list(vec![assigns_var, Term::atom(name)]),
                );
            }
            Term::Tuple(parts.into_iter().map(rewrite_assigns).collect())
        }
        Term::Tuple(parts) => Term::Tuple(parts.into_iter().map(rewrite_assigns).collect()),
        Term::List { items, tail } => Term::List {
            items: items.into_iter().map(rewrite_assigns).collect(),
            tail: tail.map(|t| Box::new(rewrite_assigns(*t))),
        },
        Term::Map(entries) => Term::Map(
            entries
                .into_iter()
                .map(|(k, v)| (rewrite_assigns(k), rewrite_assigns(v)))
                .collect(),
        ),
        other => other,
    }
}

fn substitute_slots(term: Term, slots: &[(String, Term)]) -> Term {
    match term {
        Term::Tuple(parts) if parts.len() == 3 => {
            if let [Term::Atom(name), _, Term::Atom(_)] = parts.as_slice()
                && let Some((_, replacement)) = slots.iter().find(|(k, _)| k == name)
            {
                return replacement.clone();
            }
            Term::Tuple(
                parts
                    .into_iter()
                    .map(|p| substitute_slots(p, slots))
                    .collect(),
            )
        }
        Term::Tuple(parts) => Term::Tuple(
            parts
                .into_iter()
                .map(|p| substitute_slots(p, slots))
                .collect(),
        ),
        Term::List { items, tail } => Term::List {
            items: items
                .into_iter()
                .map(|p| substitute_slots(p, slots))
                .collect(),
            tail: tail.map(|t| Box::new(substitute_slots(*t, slots))),
        },
        Term::Map(entries) => Term::Map(
            entries
                .into_iter()
                .map(|(k, v)| (substitute_slots(k, slots), substitute_slots(v, slots)))
                .collect(),
        ),
        other => other,
    }
}
