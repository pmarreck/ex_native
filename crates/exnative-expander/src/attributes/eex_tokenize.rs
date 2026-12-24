//! Pure Rust `EEx.tokenize/1,2` matching Elixir's EEx tokenizer output
//! (`{:ok, tokens}`) for `Phoenix.LiveView.TagEngine`.

use exnative_eval::{Evaluated, Value, unsupported};

pub(super) fn tokenize_api(source_bytes: &[u8], opts: Option<&Value>) -> Evaluated<Value> {
    let Ok(source) = std::str::from_utf8(source_bytes) else {
        return unsupported("EEx.tokenize on non-UTF-8 source");
    };
    let mut line: i64 = 1;
    let mut col: i64 = 1;
    let mut indentation: i64 = 0;
    if let Some(Value::List { items, tail: None }) = opts {
        for item in items {
            if let Value::Tuple(parts) = item
                && parts.len() == 2
                && let (Value::Atom(k), Value::Int(v)) = (&parts[0], &parts[1])
            {
                match k.as_str() {
                    "line" => line = *v,
                    "column" => col = *v,
                    "indentation" => indentation = *v,
                    _ => {}
                }
            }
        }
    }

    let bytes = source.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut text_start = 0usize;
    let mut text_line = line;
    let mut text_col = col;
    let mut text_buf = String::new();

    while i < bytes.len() {
        if i + 1 < bytes.len() && bytes[i] == b'<' && bytes[i + 1] == b'%' {
            if i + 2 < bytes.len() && bytes[i + 2] == b'%' {
                text_buf.push_str(&source[text_start..i]);
                text_buf.push_str("<%");
                advance(&source[text_start..i + 3], indentation, &mut line, &mut col);
                i += 3;
                text_start = i;
                continue;
            }
            if i > text_start || !text_buf.is_empty() {
                text_buf.push_str(&source[text_start..i]);
                out.push(text_token(&text_buf, text_line, text_col));
                text_buf.clear();
            }
            advance(&source[text_start..i], indentation, &mut line, &mut col);
            let tag_line = line;
            let tag_col = col;
            if source[i..].starts_with("<%!--") {
                let Some(rel_end) = source[i + 5..].find("--%>") else {
                    return unsupported("unclosed EEx comment <%!--");
                };
                let body = &source[i + 5..i + 5 + rel_end];
                let full_tag = &source[i..i + 5 + rel_end + 4];
                advance(full_tag, indentation, &mut line, &mut col);
                i = i + 5 + rel_end + 4;
                text_start = i;
                text_line = line;
                text_col = col;
                out.push(Value::tuple(vec![
                    Value::atom("comment"),
                    charlist(body),
                    meta_map(tag_line, tag_col),
                ]));
                continue;
            }
            let Some(rel_end) = source[i + 2..].find("%>") else {
                return unsupported("unclosed EEx tag <%");
            };
            let inner = &source[i + 2..i + 2 + rel_end];
            let full_tag = &source[i..i + 2 + rel_end + 2];
            advance(full_tag, indentation, &mut line, &mut col);
            i = i + 2 + rel_end + 2;
            text_start = i;
            text_line = line;
            text_col = col;

            if inner.starts_with('#') {
                continue;
            }
            let (opt, expr) = if let Some(rest) = inner.strip_prefix('=') {
                ("=", rest)
            } else if let Some(rest) = inner.strip_prefix('/') {
                ("/", rest)
            } else if let Some(rest) = inner.strip_prefix('|') {
                ("|", rest)
            } else {
                ("", inner)
            };
            let kind = classify_expr(expr);
            out.push(Value::tuple(vec![
                Value::atom(kind),
                charlist(opt),
                charlist(expr),
                meta_map(tag_line, tag_col),
            ]));
            continue;
        }
        let ch = source[i..].chars().next().unwrap();
        i += ch.len_utf8();
    }

    if text_start < bytes.len() || !text_buf.is_empty() {
        text_buf.push_str(&source[text_start..]);
        out.push(text_token(&text_buf, text_line, text_col));
    }
    advance(&source[text_start..], indentation, &mut line, &mut col);
    out.push(Value::tuple(vec![Value::atom("eof"), meta_map(line, col)]));
    Ok(Value::tuple(vec![Value::atom("ok"), Value::list(out)]))
}

fn advance(slice: &str, indentation: i64, line: &mut i64, col: &mut i64) {
    for ch in slice.chars() {
        if ch == '\n' {
            *line += 1;
            *col = 1 + indentation;
        } else {
            *col += 1;
        }
    }
}

fn charlist(text: &str) -> Value {
    Value::list(
        text.chars()
            .map(|ch| Value::Int(i64::from(ch as u32)))
            .collect(),
    )
}

fn meta_map(line: i64, col: i64) -> Value {
    Value::map(vec![
        (Value::atom("column"), Value::Int(col)),
        (Value::atom("line"), Value::Int(line)),
    ])
}

fn text_token(text: &str, line: i64, col: i64) -> Value {
    Value::tuple(vec![
        Value::atom("text"),
        charlist(text),
        meta_map(line, col),
    ])
}

fn classify_expr(expr: &str) -> &'static str {
    let trimmed = expr.trim();
    if trimmed == "end" || trimmed.starts_with("end ") || trimmed.starts_with("end\n") {
        return "end_expr";
    }
    if matches!(trimmed, "else" | "catch" | "rescue" | "after")
        || trimmed.starts_with("else ")
        || trimmed.starts_with("catch ")
        || trimmed.starts_with("rescue ")
        || trimmed.starts_with("after ")
    {
        return "middle_expr";
    }
    if ends_with_keyword(trimmed, "do") {
        return "start_expr";
    }
    if ends_with_arrow(trimmed) {
        if trimmed.starts_with("fn ") || trimmed.starts_with("fn\n") || trimmed == "fn ->" {
            return "start_expr";
        }
        return "middle_expr";
    }
    "expr"
}

fn ends_with_keyword(trimmed: &str, kw: &str) -> bool {
    let Some(before) = trimmed.strip_suffix(kw) else {
        return false;
    };
    before.is_empty()
        || before
            .chars()
            .last()
            .is_some_and(|ch| !ch.is_ascii_alphanumeric() && ch != '_' && ch != ':')
}

fn ends_with_arrow(trimmed: &str) -> bool {
    trimmed.ends_with("->")
}
