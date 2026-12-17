//! Lower the Rust expander's module payloads directly to the analyzer's
//! input. This build has no fallback to the Elixir frontend.
mod patterns;
use crate::analysis::Reachability;
use crate::diagnostic::{Diagnostic, Span};
use crate::wire::{Expr, Function, Implementation, Node};
use exnative_expander::meta::{atom, get, list, triple};
use exnative_expander::{
    Diagnostic as ExpansionError, Expansion, Stop, definitions::expand_file_from,
};
use exnative_syntax::aliases::{Role, references, table::Table};
use exnative_syntax::parse::{Options, ParseError, string_to_quoted_with_warnings};
use exnative_syntax::term::{Integer, Term};
use serde_json::json;
use std::collections::BTreeSet;
use std::env;
use std::fmt::Write;
use std::fs;
use std::path::Path;

#[derive(Default)]
pub(crate) struct References {
    source: Table,
    // Keep the raw module atom. Removing the Elixir prefix here would
    // conflate distinct atoms. A macro may generate calls at the same site.
    calls: BTreeSet<(u32, u32, String)>,
}

pub(crate) fn explain(program: &Reachability, refs: &References) -> serde_json::Result<String> {
    let mut report = serde_json::to_value(program)?;
    let mut occurrences = Vec::new();
    for (module, facts) in &refs.source.modules {
        for fact in facts {
            let role = match fact.role {
                Role::Definition => "definition",
                Role::Call => "call",
                Role::Struct => "struct",
                Role::Behaviour => "behaviour",
                Role::Use => "use",
                Role::Directive => "directive",
                Role::Name => "name",
                Role::Config(_) => "config",
                Role::Value => "value",
            };
            let confirmed = fact.role == Role::Call
                && !fact.assumed
                && fact.site.is_some_and(|(line, column)| {
                    refs.calls
                        .contains(&(line as u32, column as u32, module.clone()))
                });
            occurrences.push(json!({
                "file":refs.source.files[fact.file], "line":fact.line, "column":fact.column,
                "atom":module, "role":role, "confirmed_call":confirmed, "assumed":fact.assumed
            }));
        }
    }
    report["source_aliases"] = occurrences.into();
    serde_json::to_string_pretty(&report)
}

fn expansion_error(file: &str, diagnostic: ExpansionError) -> String {
    let message = diagnostic.message.unwrap_or(diagnostic.reason);
    format!(
        "{file}:{}:{}: {message}",
        diagnostic.line,
        diagnostic.column.unwrap_or(1)
    )
}

fn stopped(file: &str, reason: Stop) -> String {
    match reason {
        Stop::Unsupported(feature) => format!("{file}: unsupported {feature}"),
        Stop::Error(error) => expansion_error(file, error),
        Stop::Raised(name) => format!("{file}: {name} raised during expansion"),
    }
}

fn warning(file: &str, line: u32, column: Option<u32>, message: String) -> Diagnostic {
    let span = Span {
        file: file.to_owned(),
        line,
        column: column.unwrap_or(1),
        end_line: None,
        end_column: None,
    };
    let mut diagnostic = Diagnostic::error("EXN-FRONTEND", message).at(&span);
    diagnostic.severity = "warning".into();
    diagnostic
}

pub(crate) struct Compilation {
    pub functions: Vec<Function>,
    pub references: References,
    pub warnings: Vec<Diagnostic>,
}

pub(crate) fn compile(path: &Path) -> Result<Compilation, String> {
    let file = path.to_str().ok_or("source path must be UTF-8")?;
    if !path.is_file() {
        return Err("the independent frontend requires a single file".into());
    }
    let text = fs::read_to_string(path).map_err(|e| format!("{file}: {e}"))?;
    let options = Options {
        columns: true,
        token_metadata: true,
    };
    let (parsed, warnings) = string_to_quoted_with_warnings(&text, file, options);
    let forms = parsed.map_err(|error| match error {
        ParseError::Unsupported(reason) => format!("{file}: unsupported syntax: {reason}"),
        ParseError::Syntax(reason) => format!("{file}: syntax error: {reason}"),
    })?;
    let mut diagnostics: Vec<_> = warnings
        .into_iter()
        .map(|w| warning(file, w.line as u32, w.column.map(|c| c as u32), w.message))
        .collect();
    let mut refs = References::default();
    refs.source.files.push(file.to_owned());
    refs.source.add(0, references(&forms));
    let mut functions = Vec::new();
    let cwd = env::current_dir().map_err(|error| error.to_string())?;
    let result = expand_file_from(&forms, file, &cwd).map_err(|e| stopped(file, e))?;
    let (modules, warnings) = match result {
        Expansion::Modules { modules, warnings } => (modules, warnings),
        Expansion::Rejected(reason) => {
            let mut errors: Vec<_> = reason
                .errors
                .into_iter()
                .map(|e| expansion_error(file, e))
                .collect();
            if let Some(name) = reason.raised {
                errors.push(format!("{file}: {name} raised during expansion"));
            }
            return Err(errors.join("\n"));
        }
    };
    if let Some(reason) = warnings.unsupported {
        return Err(format!("{file}: unsupported warning: {reason}"));
    }
    for w in warnings.list {
        diagnostics.push(warning(
            &w.file,
            w.line as u32,
            w.column.map(|c| c as u32),
            w.message,
        ));
    }
    for w in warnings.missing_require {
        diagnostics.push(warning(
            file,
            w.line as u32,
            w.column.map(|c| c as u32),
            w.message,
        ));
    }
    for module in modules {
        let payload = module.payload.map_err(|e| stopped(file, e))?;
        let Some((kind, Term::Map(info), specs)) = triple(&payload) else {
            return Err("invalid expansion".into());
        };
        if atom(kind) != Some("elixir_v1") {
            return Err("unknown module format".into());
        }
        if list(specs) != Some(&[]) {
            return Err(format!("unsupported specifications: {specs:?}"));
        }
        let definitions = info
            .iter()
            .find(|(key, _)| atom(key) == Some("definitions"))
            .and_then(|(_, v)| list(v))
            .ok_or("missing definitions")?;
        for definition in definitions {
            let [signature, kind, meta, clauses] = tuple(definition) else {
                return Err("invalid definition".into());
            };
            let public = match atom(kind) {
                Some("def") => true,
                Some("defp") => false,
                Some("defmacro" | "defmacrop") => continue,
                _ => return Err("unsupported definition".into()),
            };
            let [name, arity] = tuple(signature) else {
                return Err("invalid signature".into());
            };
            let name = atom(name).ok_or("missing function name")?;
            let arity = number(arity).ok_or("invalid arity")? as usize;
            let module_atom = &module.name;
            let module = module_name(module_atom);
            let id = format!("{module}.{name}/{arity}");
            let Some([clause]) = list(clauses) else {
                return Err(format!("{id}: expected one clause"));
            };
            let [_, args, guards, body] = tuple(clause) else {
                return Err("invalid clause".into());
            };
            if list(guards) != Some(&[]) {
                return Err(format!("{id}: unsupported guards"));
            }
            let mut params = Vec::new();
            for arg in list(args).ok_or("invalid parameters")? {
                let version =
                    variable(arg).ok_or_else(|| format!("{id}: expected a variable parameter"))?;
                if params.contains(&version) {
                    return Err(format!("{id}: repeated parameter"));
                }
                params.push(version);
            }
            if arity != params.len() {
                return Err(format!("{id}: inconsistent arity"));
            }
            let origin = Span {
                file: file.into(),
                line: 1,
                column: 1,
                end_line: None,
                end_column: None,
            };
            let span = location(meta, &origin);
            let body = expression(body, id, &span, &mut refs)?;
            functions.push(Function {
                module: module.into(),
                module_atom: Some(module_atom.clone()),
                name: name.into(),
                arity,
                public,
                span,
                implementation: Some(Implementation::Direct { params, body }),
                entry_source: None,
                function_mfa: None,
                inspect_ignores_options: false,
                adapter_fallback: false,
                native_helper: false,
                provenance: None,
                original_macro_expansions: None,
                direct_float_frame: None,
                native_frame_file: None,
                lifted: false,
                stack_origin: None,
                enumerable_source: None,
                enumerable_reduce_wrapper: false,
                enumerable_completion: None,
                enumerable_origin: None,
                module_params: vec![],
                struct_constructor: None,
                specs: vec![],
            });
        }
    }
    Ok(Compilation {
        functions,
        references: refs,
        warnings: diagnostics,
    })
}

fn tuple(term: &Term) -> &[Term] {
    match term {
        Term::Tuple(items) => items,
        _ => &[],
    }
}

fn number(term: &Term) -> Option<u32> {
    match term {
        Term::Integer(Integer::Small(n)) => u32::try_from(*n).ok(),
        _ => None,
    }
}

fn variable(term: &Term) -> Option<u32> {
    let (name, meta, context) = triple(term)?;
    atom(name)?;
    atom(context)?;
    get(meta, "version").and_then(number)
}

fn module_name(name: &str) -> &str {
    name.strip_prefix("Elixir.").unwrap_or(name)
}

fn location(meta: &Term, parent: &Span) -> Span {
    let pos = |key| get(meta, key).and_then(number);
    let closing = |key| {
        get(meta, "closing")
            .and_then(|m| get(m, key))
            .and_then(number)
    };
    let line = pos("line").unwrap_or(parent.line);
    Span {
        file: parent.file.clone(),
        line,
        column: pos("column").unwrap_or(if line == parent.line {
            parent.column
        } else {
            1
        }),
        end_line: closing("line"),
        end_column: closing("column"),
    }
}

fn expression(
    term: &Term,
    id: String,
    parent: &Span,
    refs: &mut References,
) -> Result<Expr, String> {
    let span = triple(term).map_or_else(|| parent.clone(), |(_, meta, _)| location(meta, parent));
    let mut children = |args: &[Term]| -> Result<Vec<Expr>, String> {
        args.iter()
            .enumerate()
            .map(|(index, arg)| expression(arg, format!("{id}.{index}"), &span, refs))
            .collect()
    };
    if let Some(version) = variable(term) {
        return Ok(Expr {
            id,
            span,
            node: Node::Variable { version },
        });
    }
    let node = match term {
        Term::Binary(bytes) => {
            let mut hex = String::with_capacity(bytes.len() * 2);
            for b in bytes {
                write!(&mut hex, "{b:02x}").unwrap();
            }
            Node::Binary { hex }
        }
        Term::Integer(Integer::Small(value)) => Node::Integer {
            decimal: value.to_string(),
        },
        Term::Atom(value) => Node::Atom {
            value: value.clone(),
            inspected: None,
            ansi: None,
        },
        Term::Tuple(pair) if pair.len() == 2 => Node::Tuple {
            items: children(pair)?,
        },

        _ => {
            let Some((head, meta, args)) = triple(term) else {
                return Err(format!("{id}: unsupported expression {term:?}"));
            };
            let args = list(args).ok_or_else(|| format!("{id}: invalid call"))?;
            match atom(head) {
                Some("super") => {
                    let [kind, Term::Atom(name)] =
                        tuple(get(meta, "super").ok_or("missing super target")?)
                    else {
                        return Err("invalid super target".into());
                    };
                    if !matches!(atom(kind), Some("def" | "defp")) {
                        return Err("unsupported super call".into());
                    }
                    Node::Call {
                        module: None,
                        name: name.clone(),
                        args: children(args)?,
                    }
                }
                Some("=") => {
                    let [left, right] = args else {
                        return Err("invalid assignment".into());
                    };
                    Node::Assignment {
                        pattern: Box::new(patterns::pattern(
                            left,
                            format!("{id}.pattern"),
                            &span,
                            refs,
                        )?),
                        value: Box::new(expression(right, format!("{id}.value"), &span, refs)?),
                    }
                }
                Some("case") => {
                    let [subject, options] = args else {
                        return Err("invalid case".into());
                    };
                    let forms = get(options, "do")
                        .and_then(list)
                        .ok_or("invalid case clauses")?;
                    Node::Case {
                        subject: Box::new(expression(
                            subject,
                            format!("{id}.subject"),
                            &span,
                            refs,
                        )?),
                        clauses: patterns::cases(forms, &id, &span, refs)?,
                    }
                }
                Some("__block__") => Node::Block {
                    items: children(args)?,
                },
                Some("{}") => Node::Tuple {
                    items: children(args)?,
                },
                Some("fn" | "%" | "%{}" | "&" | "try" | "receive" | "for" | "with" | "<<>>") => {
                    return Err(format!("{id}: unsupported special form {head:?}"));
                }
                Some(name) => Node::Call {
                    module: None,
                    name: name.into(),
                    args: children(args)?,
                },
                None => {
                    let Some((dot, _, receiver)) = triple(head) else {
                        return Err(format!("{id}: invalid call"));
                    };
                    let Some([Term::Atom(module), Term::Atom(name)]) = list(receiver) else {
                        return Err(format!("{id}: unsupported dynamic call"));
                    };
                    if atom(dot) != Some(".") {
                        return Err(format!("{id}: invalid remote call"));
                    }
                    let args = children(args)?;
                    refs.calls.insert((span.line, span.column, module.clone()));
                    Node::Call {
                        module: Some(module_name(module).into()),
                        name: name.clone(),
                        args,
                    }
                }
            }
        }
    };
    Ok(Expr { id, span, node })
}
