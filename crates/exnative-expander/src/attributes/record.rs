//! Compile-time host support for `Elixir.Record` macros (`defrecord`,
//! `defrecordp`, and `Record.extract/2`).

use exnative_eval::{Evaluated, Value, unsupported};
use exnative_syntax::term::Term;

use crate::state::Loader;

pub(crate) fn call(
    function: &str,
    args: &[Value],
    loader: Option<&Loader>,
) -> Option<Evaluated<Value>> {
    match (function, args) {
        ("__fields__", [kv]) => Some(normalize_fields(kv)),
        ("__record__", [Value::Atom(mode), Value::Atom(tag), fields, arg, caller])
            if mode == "build" =>
        {
            Some(build(tag, fields, arg, caller))
        }
        (
            "__record__",
            [
                Value::Atom(mode),
                Value::Atom(tag),
                fields,
                record,
                arg,
                _caller,
            ],
        ) if mode == "access" => Some(access(tag, fields, record, arg)),
        ("extract", [Value::Atom(name), opts]) => Some(extract(name, opts, loader)),
        _ => None,
    }
}

fn normalize_fields(kv: &Value) -> Evaluated<Value> {
    let Value::List { items, tail: None } = kv else {
        return unsupported("Record fields must be a proper list");
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        match item {
            Value::Atom(name) => out.push(Value::tuple(vec![Value::atom(name), Value::nil()])),
            Value::Tuple(pair) if pair.len() == 2 && matches!(&pair[0], Value::Atom(_)) => {
                out.push(item.clone());
            }
            _ => return unsupported("Record field entry must be an atom or {atom, default}"),
        }
    }
    Ok(Value::list(out))
}

fn parse_fields(fields: &Value) -> Evaluated<Vec<(String, Value)>> {
    let Value::List { items, tail: None } = fields else {
        return unsupported("invalid Record fields list");
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let Value::Tuple(pair) = item else {
            return unsupported("invalid Record field pair");
        };
        let [Value::Atom(name), default] = pair.as_slice() else {
            return unsupported("invalid Record field pair");
        };
        out.push((name.clone(), default.clone()));
    }
    Ok(out)
}

fn caller_is_match_or_guard(caller: &Value) -> bool {
    let Value::Map(entries) = caller else {
        return false;
    };
    entries.iter().any(|(k, v)| {
        matches!(k, Value::Atom(key) if key == "context")
            && matches!(v, Value::Atom(ctx) if ctx == "match" || ctx == "guard")
    })
}

fn keyword_ast(arg: &Value) -> Option<Vec<(String, Term)>> {
    let Value::List { items, tail: None } = arg else {
        return None;
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let Value::Tuple(pair) = item else {
            return None;
        };
        let [Value::Atom(key), val] = pair.as_slice() else {
            return None;
        };
        out.push((key.clone(), val.to_term()?));
    }
    Some(out)
}

fn escape_value(value: &Value) -> Evaluated<Term> {
    let Some(term) = value.to_term() else {
        return unsupported("a Record default holding a function");
    };
    crate::attributes::quote(&term)
        .map_err(|_| exnative_eval::Stop::Unsupported("unescapable Record default".into()))
}

fn build(tag: &str, fields: &Value, arg: &Value, caller: &Value) -> Evaluated<Value> {
    let fields = parse_fields(fields)?;
    if let Value::Atom(field_name) = arg {
        let Some(pos) = fields.iter().position(|(name, _)| name == field_name) else {
            return unsupported(format!("unknown record field :{field_name} for :{tag}"));
        };
        return Ok(Value::Int((pos + 1) as i64));
    }
    if let Some(given) = keyword_ast(arg) {
        let in_pattern = caller_is_match_or_guard(caller);
        for (key, _) in &given {
            if !fields.iter().any(|(name, _)| name == key) {
                return unsupported(format!("unknown record field :{key} for :{tag}"));
            }
        }
        let mut tuple_elems = Vec::with_capacity(fields.len() + 1);
        tuple_elems.push(Term::atom(tag));
        for (name, default) in &fields {
            if let Some((_, val_ast)) = given.iter().rev().find(|(k, _)| k == name) {
                tuple_elems.push(val_ast.clone());
            } else if in_pattern {
                tuple_elems.push(Term::call(
                    Term::atom("_"),
                    Term::list(vec![]),
                    Term::atom("Elixir"),
                ));
            } else {
                tuple_elems.push(escape_value(default)?);
            }
        }
        let ast = Term::call(
            Term::atom("{}"),
            Term::list(vec![]),
            Term::list(tuple_elems),
        );
        return Value::from_term(&ast)
            .ok_or_else(|| exnative_eval::Stop::Unsupported("invalid Record tuple AST".into()));
    }
    // `record_name(record_expr)` -> convert record tuple to keyword list.
    let Some(record_ast) = arg.to_term() else {
        return unsupported("Record conversion with non-AST expression");
    };
    let mut vars = Vec::with_capacity(fields.len());
    let mut pat_elems = vec![Term::atom(tag)];
    let mut kw_pairs = Vec::with_capacity(fields.len());
    for (idx, (name, _)) in fields.iter().enumerate() {
        let var = Term::call(
            Term::atom(&format!("rec_field_{idx}")),
            Term::list(vec![]),
            Term::atom("Elixir.Record"),
        );
        vars.push(var.clone());
        pat_elems.push(var.clone());
        kw_pairs.push(Term::tuple(vec![Term::atom(name), var]));
    }
    let pattern = Term::call(Term::atom("{}"), Term::list(vec![]), Term::list(pat_elems));
    let clause = Term::call(
        Term::atom("->"),
        Term::list(vec![]),
        Term::list(vec![Term::list(vec![pattern]), Term::list(kw_pairs)]),
    );
    let ast = Term::call(
        Term::atom("case"),
        Term::list(vec![]),
        Term::list(vec![
            record_ast,
            Term::keywords(vec![("do", Term::list(vec![clause]))]),
        ]),
    );
    Value::from_term(&ast)
        .ok_or_else(|| exnative_eval::Stop::Unsupported("invalid Record keyword AST".into()))
}

fn access(tag: &str, fields: &Value, record: &Value, arg: &Value) -> Evaluated<Value> {
    let fields = parse_fields(fields)?;
    let Some(record_ast) = record.to_term() else {
        return unsupported("Record access with non-AST expression");
    };
    let erlang_call = |func: &str, call_args: Vec<Term>| {
        let dot = Term::call(
            Term::atom("."),
            Term::list(vec![]),
            Term::list(vec![Term::atom("erlang"), Term::atom(func)]),
        );
        Term::call(dot, Term::list(vec![]), Term::list(call_args))
    };
    if let Value::Atom(field_name) = arg {
        let Some(pos) = fields.iter().position(|(name, _)| name == field_name) else {
            return unsupported(format!("unknown record field :{field_name} for :{tag}"));
        };
        let ast = erlang_call("element", vec![Term::int((pos + 2) as i64), record_ast]);
        return Value::from_term(&ast)
            .ok_or_else(|| exnative_eval::Stop::Unsupported("invalid Record element AST".into()));
    }
    let Some(updates) = keyword_ast(arg) else {
        return unsupported("Record access requires a field atom or keyword list");
    };
    let mut acc = record_ast;
    for (key, val_ast) in updates {
        let Some(pos) = fields.iter().position(|(name, _)| name == &key) else {
            return unsupported(format!("unknown record field :{key} for :{tag}"));
        };
        acc = erlang_call(
            "setelement",
            vec![Term::int((pos + 2) as i64), acc, val_ast],
        );
    }
    Value::from_term(&acc)
        .ok_or_else(|| exnative_eval::Stop::Unsupported("invalid Record update AST".into()))
}

fn extract(name: &str, opts: &Value, loader: Option<&Loader>) -> Evaluated<Value> {
    let Some(loader) = loader else {
        return unsupported("Record.extract/2 requires a project header loader");
    };
    let Value::List { items, tail: None } = opts else {
        return unsupported("Record.extract/2 options must be a keyword list");
    };
    let mut from_lib = None;
    let mut from = None;
    for item in items {
        let Value::Tuple(pair) = item else { continue };
        if let [Value::Atom(key), Value::Binary(path)] = pair.as_slice()
            && let Ok(text) = std::str::from_utf8(path)
        {
            match key.as_str() {
                "from_lib" => from_lib = Some(text.to_owned()),
                "from" => from = Some(text.to_owned()),
                _ => {}
            }
        }
    }
    let (header_key, header_text) = if let Some(lib_path) = from_lib {
        let key = format!("otp_lib:{lib_path}");
        let Some(text) = (loader.0)(&key) else {
            return unsupported(format!(
                "Record.extract/2 could not load from_lib: {lib_path}"
            ));
        };
        (lib_path, text)
    } else if let Some(file_path) = from {
        let Some(text) = (loader.0)(&file_path) else {
            return unsupported(format!("Record.extract/2 could not load from: {file_path}"));
        };
        (file_path, text)
    } else {
        return unsupported("Record.extract/2 requires :from_lib or :from");
    };
    let fields = exnative_syntax::erlang::extract_record(
        &header_text,
        Some(&header_key),
        name,
        |parent, req, is_lib| {
            let parent_clean = parent
                .map(|p| p.trim_matches('"'))
                .or(Some(header_key.as_str()));
            let resolved = if is_lib {
                req.to_owned()
            } else if let Some(parent_path) = parent_clean
                && let Some((dir, _)) = parent_path.rsplit_once('/')
            {
                format!("{dir}/{req}")
            } else {
                req.to_owned()
            };
            let otp_lookup = format!("otp_lib:{resolved}");
            (loader.0)(&otp_lookup)
                .or_else(|| (loader.0)(&resolved))
                .map(|body| (resolved, body))
                .ok_or_else(|| format!("missing Erlang header {req}"))
        },
    )
    .map_err(|err| exnative_eval::Stop::Unsupported(format!("Record.extract/2: {err}")))?;
    let Some(fields) = fields else {
        return unsupported(format!("Record.extract/2 did not find record :{name}"));
    };
    let mut out = Vec::with_capacity(fields.len());
    for (field_name, default_term) in fields {
        let default_val = eval_record_default(&default_term);
        out.push(Value::tuple(vec![Value::atom(&field_name), default_val]));
    }
    Ok(Value::list(out))
}

fn eval_record_default(term: &Term) -> Value {
    match term {
        Term::Tuple(parts) => match parts.as_slice() {
            [Term::Atom(op), _, Term::List { items, tail: None }] if op == "{}" => {
                Value::tuple(items.iter().map(eval_record_default).collect())
            }
            [Term::Atom(op), _, Term::List { items, tail: None }]
                if op == "<<>>" && items.is_empty() =>
            {
                Value::Binary(Vec::new())
            }
            _ => Value::from_term(term).unwrap_or_else(Value::nil),
        },
        _ => Value::from_term(term).unwrap_or_else(Value::nil),
    }
}
