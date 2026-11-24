use crate::analysis::{Adapter, ExprKind, FunctionId, Program, Type, TypedExpr, puts_types};
use crate::compare::Comparison;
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
const BIGINT_DEPENDENCY: &str = "\n[dependencies]\nibig = { version = \"=0.3.6\", default-features = false, features = [\"std\"] }\n";

#[derive(Clone, Copy)]
struct Representation {
    owned_binary: bool,
    bigint: bool,
    integer_runtime: bool,
}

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
    let bigint = program.uses_bigint();
    let representation = Representation {
        owned_binary: argv || join,
        bigint,
        integer_runtime: bigint
            || program
                .reachability
                .capabilities
                .contains_key("integer-arithmetic"),
    };
    if representation.owned_binary {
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
    if representation.integer_runtime {
        rust.push_str(include_str!("runtime/int_error.rs"));
        rust.push_str("\nmod int_checked {\n");
        rust.push_str(include_str!("runtime/int_checked.rs"));
        rust.push_str("\n}\nuse int_checked::{BinaryOp, CheckedError, Unary};\n");
        if bigint {
            rust.push_str(include_str!("runtime/int_big.rs"));
        } else {
            rust.push_str(include_str!("runtime/int_small.rs"));
        }
        rust.push('\n');
    }
    if has_mixed_numeric_comparison(program) {
        rust.push_str(include_str!("runtime/compare_float.rs"));
        rust.push('\n');
        if bigint {
            rust.push_str(include_str!("runtime/compare_big_float.rs"));
            rust.push('\n');
        }
    }
    for ty in puts_types(program) {
        if ty == Type::Integer && bigint {
            rust.push_str(
                r#"fn puts_integer(value: Integer) -> std::io::Result<&'static str> {
    use std::io::Write;
    writeln!(std::io::stdout().lock(), "{value}")?;
    Ok("ok")
}

"#,
            );
            continue;
        }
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
            Type::BinaryList | Type::Float => {
                unreachable!("unsupported output type rejected during analysis")
            }
        });
    }
    for (id, function) in &program.functions {
        let line = rust.lines().count() + 1;
        let params = function
            .params
            .iter()
            .map(|(version, ty)| format!("v{version}: {}", type_name(*ty, representation)))
            .collect::<Vec<_>>()
            .join(", ");
        let index = indices[id];
        let body_type = type_name(function.body.ty, representation);
        let result = if representation.integer_runtime {
            format!("Result<{body_type}, RuntimeError>")
        } else {
            format!("std::io::Result<{body_type}>")
        };
        writeln!(rust, "fn exn_{index}({params}) -> {result} {{").unwrap();
        write!(rust, "    Ok(").unwrap();
        expression(
            &function.body,
            indices,
            &mut rust,
            line + 1,
            &mut mappings,
            representation,
        );
        rust.push_str(")\n}\n\n");
        mappings.push(Mapping {
            generated_line: line,
            node: &function.body.id,
            source: &function.span,
        });
    }
    let entry = indices[&program.entry];
    if representation.integer_runtime {
        writeln!(
            rust,
            "fn main() -> std::process::ExitCode {{\n    match exn_{entry}() {{\n        Ok(_) => std::process::ExitCode::SUCCESS,\n        Err(error) => {{\n            eprintln!(\"{{error}}\");\n            std::process::ExitCode::FAILURE\n        }}\n    }}\n}}"
        ).unwrap();
    } else {
        writeln!(
            rust,
            "fn main() -> std::io::Result<()> {{\n    let _ = exn_{entry}()?;\n    Ok(())\n}}"
        )
        .unwrap();
    }
    let source_map = serde_json::to_vec_pretty(&mappings)?;
    let report = serde_json::to_vec_pretty(&program.reachability)?;

    fs::create_dir(directory.join("src"))?;
    fs::write(directory.join("src/main.rs"), rust)?;
    let dependencies = if bigint { BIGINT_DEPENDENCY } else { "" };
    let lock = if bigint {
        include_str!("runtime/Cargo.bigint.lock")
    } else {
        LOCK
    };
    fs::write(
        directory.join("Cargo.toml"),
        [MANIFEST, WORKSPACE, dependencies].concat(),
    )?;
    fs::write(directory.join("Cargo.lock"), lock)?;
    fs::write(directory.join("source-map.json"), source_map)?;
    fs::write(directory.join("reachability.json"), report)
}

fn type_name(ty: Type, representation: Representation) -> &'static str {
    match ty {
        Type::Binary if representation.owned_binary => "Binary",
        Type::Binary => "&'static [u8]",
        Type::BinaryList => "std::rc::Rc<[Binary]>",
        Type::Atom => "&'static str",
        Type::Integer if representation.integer_runtime => "Integer",
        Type::Integer => "i64",
        Type::Float => "f64",
    }
}

fn has_mixed_numeric_comparison(program: &Program) -> bool {
    let mut found = false;
    for function in program.functions.values() {
        function.body.walk(&mut |expr| {
            if let ExprKind::Compare(operation, left, right) = &expr.kind {
                found |= !operation.exact()
                    && matches!(
                        (left.ty, right.ty),
                        (Type::Integer, Type::Float) | (Type::Float, Type::Integer)
                    );
            }
        });
    }
    found
}

fn scalar_order(
    operation: Comparison,
    left: Type,
    right: Type,
    representation: Representation,
) -> &'static str {
    use Type::{Atom, Binary, BinaryList, Float, Integer};

    // Both operands have already been evaluated in source order.
    if operation.exact() && left != right {
        return "std::cmp::Ordering::Less";
    }
    match (left, right) {
        (Float, Float) if operation.exact() => "_left.to_bits().cmp(&_right.to_bits())",
        (Float, Float) => "_left.partial_cmp(&_right).expect(\"finite floats\")",
        (Integer, Integer) if representation.bigint => {
            "match (&_left, &_right) { (Integer::Small(left), Integer::Small(right)) => left.cmp(right), _ => _left.as_big().cmp(&_right.as_big()) }"
        }
        (Atom, Atom) | (Integer, Integer) => "_left.cmp(&_right)",
        (Binary, Binary) if representation.owned_binary => {
            "_left.as_bytes().cmp(_right.as_bytes())"
        }
        (Binary, Binary) => "_left.cmp(_right)",
        (Integer, Float) if representation.bigint => "compare_big_float(&_left, _right)",
        (Integer, Float) => "compare_small_float(_left, _right)",
        (Float, Integer) if representation.bigint => "compare_big_float(&_right, _left).reverse()",
        (Float, Integer) => "compare_small_float(_right, _left).reverse()",
        (BinaryList, _) | (_, BinaryList) => {
            unreachable!("nonscalar comparison rejected during analysis")
        }
        _ if left.comparison_rank() < right.comparison_rank() => "std::cmp::Ordering::Less",
        _ => "std::cmp::Ordering::Greater",
    }
}

fn expression<'a>(
    expr: &'a TypedExpr,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation,
) {
    mappings.push(Mapping {
        generated_line: line,
        node: &expr.id,
        source: &expr.span,
    });
    match &expr.kind {
        ExprKind::Binary(bytes) if representation.owned_binary => {
            write!(rust, "Binary::Literal(&{bytes:?})").unwrap()
        }
        ExprKind::Binary(bytes) => write!(rust, "&{bytes:?}").unwrap(),
        ExprKind::Atom(atom) => write!(rust, "{atom:?}").unwrap(),
        ExprKind::Integer(value) if representation.bigint => {
            write!(rust, "Integer::Small({value}i64)").unwrap()
        }
        ExprKind::Integer(value) => write!(rust, "{value}i64").unwrap(),
        ExprKind::LargeInteger(decimal) => {
            assert!(representation.bigint, "large integer requires bigint");
            write!(rust, "Integer::from_decimal({decimal:?})?").unwrap();
        }
        ExprKind::Float(bits) => write!(rust, "f64::from_bits({bits}u64)").unwrap(),
        ExprKind::IntegerUnary(operation, value) => {
            write!(rust, "integer_unary(Unary::{operation:?}, ").unwrap();
            expression(value, indices, rust, line, mappings, representation);
            rust.push_str(")?");
        }
        ExprKind::IntegerBinary(operation, left, right) => {
            write!(rust, "integer_binary(BinaryOp::{operation:?}, ").unwrap();
            expression(left, indices, rust, line, mappings, representation);
            rust.push_str(", ");
            expression(right, indices, rust, line, mappings, representation);
            rust.push_str(")?");
        }
        ExprKind::Compare(operation, left, right) => {
            write!(
                rust,
                "{{ let _left: {} = ",
                type_name(left.ty, representation)
            )
            .unwrap();
            expression(left, indices, rust, line, mappings, representation);
            write!(
                rust,
                "; let _right: {} = ",
                type_name(right.ty, representation)
            )
            .unwrap();
            expression(right, indices, rust, line, mappings, representation);
            let ordering = scalar_order(*operation, left.ty, right.ty, representation);
            let test = operation.ordering_test();
            write!(
                rust,
                "; if ({ordering}).{test}() {{ \"true\" }} else {{ \"false\" }} }}"
            )
            .unwrap();
        }
        ExprKind::Variable(binding) => {
            write!(rust, "v{binding}").unwrap();
            if (representation.owned_binary && matches!(expr.ty, Type::Binary | Type::BinaryList))
                || (representation.bigint && expr.ty == Type::Integer)
            {
                rust.push_str(".clone()");
            }
        }
        ExprKind::Block(items) => {
            rust.push_str("{ ");
            if let Some((last, prefix)) = items.split_last() {
                for item in prefix {
                    rust.push_str("let _ = ");
                    expression(item, indices, rust, line, mappings, representation);
                    rust.push_str("; ");
                }
                expression(last, indices, rust, line, mappings, representation);
            } else {
                rust.push_str("\"nil\"");
            }
            rust.push_str(" }");
        }
        ExprKind::Call(id, args) => {
            write!(rust, "exn_{}(", indices[id]).unwrap();
            for arg in args {
                expression(arg, indices, rust, line, mappings, representation);
                rust.push_str(", ");
            }
            rust.push_str(")?");
        }
        ExprKind::Puts(value) => {
            rust.push_str(match value.ty {
                Type::Binary => "puts_binary(",
                Type::Atom => "puts_atom(",
                Type::Integer => "puts_integer(",
                Type::BinaryList | Type::Float => {
                    unreachable!("unsupported output type rejected during analysis")
                }
            });
            expression(value, indices, rust, line, mappings, representation);
            if representation.owned_binary && value.ty == Type::Binary {
                rust.push_str(".as_bytes()");
            }
            rust.push_str(")?");
        }
        ExprKind::Argv => rust.push_str("system_argv()"),
        ExprKind::Join { items, separator } => {
            rust.push_str("join_binaries(");
            expression(items, indices, rust, line, mappings, representation);
            rust.push_str(", ");
            expression(separator, indices, rust, line, mappings, representation);
            rust.push(')');
        }
    }
}
