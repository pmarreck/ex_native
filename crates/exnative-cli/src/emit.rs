use crate::analysis::{Adapter, ExprKind, FunctionId, Program, Type, TypedExpr, puts_types};
use crate::diagnostic::Span;
use serde::Serialize;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::Path;

const MANIFEST: &str = r#"[package]
name = "exnative-application"
version = "0.0.0"
edition = "2024"
publish = false

[profile.release]
opt-level = "s"
lto = "fat"
codegen-units = 1
panic = "abort"
strip = "symbols"
"#;

const LOCK: &str = r#"version = 4

[[package]]
name = "exnative-application"
version = "0.0.0"
"#;

// A separate application package keeps the compiler's Cargo workspace and
// feature resolution out of the application build.
const WORKSPACE: &str = "\n[workspace]\n";

#[derive(Serialize)]
struct Mapping<'a> {
    generated_line: usize,
    node: &'a str,
    source: &'a Span,
}

pub fn package(program: &Program, directory: &Path) -> io::Result<()> {
    let indices: BTreeMap<_, _> = program
        .functions
        .keys()
        .enumerate()
        .map(|(index, id)| (id, index))
        .collect();
    let indices = &indices;
    let mut rust = String::new();
    let mut mappings = Vec::new();
    let argv = program
        .reachability
        .adapters
        .contains_key(Adapter::Argv.name());
    let join = program
        .reachability
        .adapters
        .contains_key(Adapter::Join.name());
    let owned_binary = argv || join;
    if owned_binary {
        rust.push_str(include_str!("runtime/binary.rs"));
        rust.push('\n');
    }
    if argv {
        rust.push_str(
            r#"fn system_argv() -> std::rc::Rc<[Binary]> {
    std::env::args_os()
        .skip(1)
        .map(|argument| Binary::Owned(argument.into_encoded_bytes().into()))
        .collect::<Vec<_>>()
        .into()
}

"#,
        );
    }
    if join {
        rust.push_str(
            r#"fn join_binaries(items: std::rc::Rc<[Binary]>, separator: Binary) -> Binary {
    let mut combined = Vec::new();
    if let Some((first, rest)) = items.split_first() {
        combined.extend_from_slice(first.as_bytes());
        for item in rest {
            combined.extend_from_slice(separator.as_bytes());
            combined.extend_from_slice(item.as_bytes());
        }
    }
    Binary::Owned(combined.into())
}

"#,
        );
    }
    for ty in puts_types(program) {
        rust.push_str(match ty {
            Type::Binary => {
                r#"fn puts_binary(value: &[u8]) -> std::io::Result<&'static str> {
    use std::io::Write;
    let mut stdout = std::io::stdout().lock();
    stdout.write_all(value)?;
    stdout.write_all(b"\n")?;
    Ok("ok")
}

"#
            }
            Type::Atom => {
                r#"fn puts_atom(value: &str) -> std::io::Result<&'static str> {
    use std::io::Write;
    let text = if value == "nil" { "" } else { value };
    writeln!(std::io::stdout().lock(), "{text}")?;
    Ok("ok")
}

"#
            }
            Type::Integer => {
                r#"fn puts_integer(value: i64) -> std::io::Result<&'static str> {
    use std::io::Write;
    writeln!(std::io::stdout().lock(), "{value}")?;
    Ok("ok")
}

"#
            }
            Type::BinaryList => unreachable!("list argument rejected during analysis"),
        });
    }
    for (id, function) in &program.functions {
        let line = rust.lines().count() + 1;
        let params = function
            .params
            .iter()
            .map(|(version, ty)| format!("v{version}: {}", type_name(*ty, owned_binary)))
            .collect::<Vec<_>>()
            .join(", ");
        let index = indices[id];
        let body_type = type_name(function.body.ty, owned_binary);
        writeln!(
            rust,
            "fn exn_{index}({params}) -> std::io::Result<{body_type}> {{"
        )
        .unwrap();
        write!(rust, "    Ok(").unwrap();
        expression(
            &function.body,
            indices,
            &mut rust,
            line + 1,
            &mut mappings,
            owned_binary,
        );
        rust.push_str(")\n}\n\n");
        mappings.push(Mapping {
            generated_line: line,
            node: &function.body.id,
            source: &function.span,
        });
    }
    writeln!(
        rust,
        "fn main() -> std::io::Result<()> {{\n    let _ = exn_{}()?;\n    Ok(())\n}}",
        indices[&program.entry]
    )
    .unwrap();
    let source_map = serde_json::to_vec_pretty(&mappings)?;
    let report = serde_json::to_vec_pretty(&program.reachability)?;

    fs::create_dir(directory.join("src"))?;
    fs::write(directory.join("src/main.rs"), rust)?;
    fs::write(directory.join("Cargo.toml"), [MANIFEST, WORKSPACE].concat())?;
    fs::write(directory.join("Cargo.lock"), LOCK)?;
    fs::write(directory.join("source-map.json"), source_map)?;
    fs::write(directory.join("reachability.json"), report)
}

fn type_name(ty: Type, owned_binary: bool) -> &'static str {
    match ty {
        Type::Binary if owned_binary => "Binary",
        Type::Binary => "&'static [u8]",
        Type::BinaryList => "std::rc::Rc<[Binary]>",
        Type::Atom => "&'static str",
        Type::Integer => "i64",
    }
}

fn expression<'a>(
    expr: &'a TypedExpr,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    owned_binary: bool,
) {
    mappings.push(Mapping {
        generated_line: line,
        node: &expr.id,
        source: &expr.span,
    });
    match &expr.kind {
        ExprKind::Binary(bytes) if owned_binary => {
            write!(rust, "Binary::Literal(&{bytes:?})").unwrap()
        }
        ExprKind::Binary(bytes) => write!(rust, "&{bytes:?}").unwrap(),
        ExprKind::Atom(atom) => write!(rust, "{atom:?}").unwrap(),
        ExprKind::Integer(value) => write!(rust, "{value}i64").unwrap(),
        ExprKind::Variable(binding) => {
            write!(rust, "v{binding}").unwrap();
            if owned_binary && matches!(expr.ty, Type::Binary | Type::BinaryList) {
                rust.push_str(".clone()");
            }
        }
        ExprKind::Block(items) => {
            rust.push_str("{ ");
            if let Some((last, prefix)) = items.split_last() {
                for item in prefix {
                    rust.push_str("let _ = ");
                    expression(item, indices, rust, line, mappings, owned_binary);
                    rust.push_str("; ");
                }
                expression(last, indices, rust, line, mappings, owned_binary);
            } else {
                rust.push_str("\"nil\"");
            }
            rust.push_str(" }");
        }
        ExprKind::Call(id, args) => {
            write!(rust, "exn_{}(", indices[id]).unwrap();
            for arg in args {
                expression(arg, indices, rust, line, mappings, owned_binary);
                rust.push_str(", ");
            }
            rust.push_str(")?");
        }
        ExprKind::Puts(value) => {
            rust.push_str(match value.ty {
                Type::Binary => "puts_binary(",
                Type::Atom => "puts_atom(",
                Type::Integer => "puts_integer(",
                Type::BinaryList => unreachable!("list argument rejected during analysis"),
            });
            expression(value, indices, rust, line, mappings, owned_binary);
            if owned_binary && value.ty == Type::Binary {
                rust.push_str(".as_bytes()");
            }
            rust.push_str(")?");
        }
        ExprKind::Argv => rust.push_str("system_argv()"),
        ExprKind::Join { items, separator } => {
            rust.push_str("join_binaries(");
            expression(items, indices, rust, line, mappings, owned_binary);
            rust.push_str(", ");
            expression(separator, indices, rust, line, mappings, owned_binary);
            rust.push(')');
        }
    }
}
