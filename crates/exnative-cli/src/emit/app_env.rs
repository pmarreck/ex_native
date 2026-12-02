//! Application environment cells and their reads and writes.
//!
//! Each cell holds `None` until first use, then the configured starting value
//! or the last stored value. Native programs keep cells in thread-local
//! storage. Actor programs share the application environment, and each
//! actor owns its process dictionary.

use super::{Mapping, Representation, coerce, expression, type_name};
use crate::analysis::{DictAction, EnvKey, FunctionId, Program, Type, TypedExpr};
use crate::shapes::Shape;
use std::collections::BTreeMap;
use std::fmt::Write as _;

pub(super) fn cells<'a>(
    program: &'a Program,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
    runtime_errors: bool,
) {
    if representation.actor_context {
        actor_dictionary(program, rust, representation);
    }
    let error = if runtime_errors {
        "RuntimeError"
    } else {
        "std::io::Error"
    };
    for (index, cell) in program.application_env.iter().enumerate() {
        let layout = type_name(cell.layout, representation);
        match &cell.name {
            EnvKey::Application(app, key) => {
                writeln!(rust, "// Application environment :{app} :{key}").unwrap();
            }
            EnvKey::Dictionary(_) if representation.actor_context => continue,
            EnvKey::Dictionary(key) => writeln!(rust, "// Process dictionary {key}").unwrap(),
        }
        if representation.actor_context {
            writeln!(
                rust,
                "static EXN_ENV_{index}: std::sync::Mutex<Option<Option<{layout}>>> = std::sync::Mutex::new(None);"
            )
            .unwrap();
        } else {
            writeln!(
                rust,
                "thread_local! {{ static EXN_ENV_{index}: std::cell::RefCell<Option<Option<{layout}>>> = const {{ std::cell::RefCell::new(None) }}; }}"
            )
            .unwrap();
        }
        writeln!(
            rust,
            "fn exn_env_initial_{index}() -> Result<Option<{layout}>, {error}> {{"
        )
        .unwrap();
        match &cell.initial {
            Some(initial) => {
                let line = rust.lines().count() + 1;
                rust.push_str("    let _initial = ");
                expression(initial, indices, rust, line, mappings, representation);
                let value = coerce("_initial", initial.ty, cell.layout, representation.shapes);
                writeln!(rust, ";\n    Ok(Some({value}))\n}}").unwrap();
            }
            None => rust.push_str("    Ok(None)\n}\n"),
        }
        if matches!(cell.name, EnvKey::Dictionary(_)) {
            writeln!(
                rust,
                "fn exn_env_clear_{index}() {{\n    EXN_ENV_{index}.with(|_cell| *_cell.borrow_mut() = Some(None));\n}}"
            )
            .unwrap();
        }
        if representation.actor_context {
            writeln!(
                rust,
                "fn exn_env_read_{index}() -> Result<Option<{layout}>, {error}> {{\n    let mut _cell = EXN_ENV_{index}.lock().unwrap_or_else(|poisoned| poisoned.into_inner());\n    if _cell.is_none() {{ *_cell = Some(exn_env_initial_{index}()?); }}\n    Ok(_cell.clone().flatten())\n}}\nfn exn_env_write_{index}(value: {layout}) {{\n    *EXN_ENV_{index}.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Some(value));\n}}\n"
            )
            .unwrap();
        } else {
            writeln!(
                rust,
                "fn exn_env_read_{index}() -> Result<Option<{layout}>, {error}> {{\n    if let Some(_value) = EXN_ENV_{index}.with(|_cell| _cell.borrow().clone()) {{ return Ok(_value); }}\n    let _initial = exn_env_initial_{index}()?;\n    EXN_ENV_{index}.with(|_cell| *_cell.borrow_mut() = Some(_initial.clone()));\n    Ok(_initial)\n}}\nfn exn_env_write_{index}(value: {layout}) {{\n    EXN_ENV_{index}.with(|_cell| *_cell.borrow_mut() = Some(Some(value)));\n}}\n"
            )
            .unwrap();
        }
    }
}

fn actor_dictionary(program: &Program, rust: &mut String, representation: Representation<'_>) {
    let mut cells = program
        .application_env
        .iter()
        .enumerate()
        .filter(|(_, cell)| matches!(cell.name, EnvKey::Dictionary(_)))
        .peekable();
    if cells.peek().is_none() {
        rust.push_str("type ActorDictionary = ();\n");
        return;
    }
    rust.push_str("#[derive(Default)]\nstruct ActorDictionary {\n");
    for (index, cell) in cells {
        let layout = type_name(cell.layout, representation);
        writeln!(
            rust,
            "    cell_{index}: std::sync::Mutex<Option<{layout}>>,"
        )
        .unwrap();
    }
    rust.push_str("}\n");
}

#[allow(clippy::too_many_arguments)]
pub(super) fn read<'a>(
    expr: &'a TypedExpr,
    cell: usize,
    present: &'a TypedExpr,
    absent: Option<&'a TypedExpr>,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    write!(
        rust,
        "match exn_env_read_{cell}()? {{ Some(_env_value) => {{ let _env_present = "
    )
    .unwrap();
    expression(present, indices, rust, line, mappings, representation);
    let found = coerce("_env_present", present.ty, expr.ty, representation.shapes);
    write!(rust, "; {found} }}, None => ").unwrap();
    match absent {
        // A raise diverges, so it needs no conversion to the result layout.
        Some(absent) if absent.diverges() => {
            expression(absent, indices, rust, line, mappings, representation);
        }
        Some(absent) => {
            rust.push_str("{ let _env_absent = ");
            expression(absent, indices, rust, line, mappings, representation);
            let value = coerce("_env_absent", absent.ty, expr.ty, representation.shapes);
            write!(rust, "; {value} }}").unwrap();
        }
        None => rust.push_str("unreachable!(\"configured application environment\")"),
    }
    rust.push_str(" }");
}

#[allow(clippy::too_many_arguments)]
pub(super) fn write<'a>(
    cell: usize,
    layout: Type,
    value: &'a TypedExpr,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    rust.push_str("{ let _env_store = ");
    expression(value, indices, rust, line, mappings, representation);
    let stored = coerce("_env_store", value.ty, layout, representation.shapes);
    write!(rust, "; exn_env_write_{cell}({stored}); \"ok\" }}").unwrap();
}

/// A process dictionary operation: evaluates its arguments, reads the cell,
/// stores a value or empties the cell, and returns the value read through
/// `present`, or `absent` when the key had none.
#[allow(clippy::too_many_arguments)]
pub(super) fn dictionary<'a>(
    expr: &'a TypedExpr,
    cell: usize,
    layout: Type,
    action: &'a DictAction,
    present: &'a TypedExpr,
    absent: &'a TypedExpr,
    undefined_is_absent: bool,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let shapes = representation.shapes;
    rust.push_str("{ let _env_absent = ");
    expression(absent, indices, rust, line, mappings, representation);
    let missing = coerce("_env_absent", absent.ty, expr.ty, shapes);
    let stored = if let DictAction::Store(value) = action {
        rust.push_str("; let _env_store = ");
        expression(value, indices, rust, line, mappings, representation);
        Some(coerce("_env_store", value.ty, layout, shapes))
    } else {
        None
    };
    if representation.actor_context {
        let operation = match (action, stored) {
            (DictAction::Store(_), Some(stored)) => format!("replace({stored})"),
            (DictAction::Erase, _) => "take()".into(),
            (DictAction::Read, _) => "clone()".into(),
            (DictAction::Store(_), None) => unreachable!("a dictionary write has a value"),
        };
        write!(rust, "; let _env_old = _actor.dictionary().cell_{cell}.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).{operation};").unwrap();
    } else {
        write!(rust, "; let _env_old = exn_env_read_{cell}()?;").unwrap();
        if let Some(stored) = stored {
            write!(rust, " exn_env_write_{cell}({stored});").unwrap();
        } else if matches!(action, DictAction::Erase) {
            write!(rust, " exn_env_clear_{cell}();").unwrap();
        }
    }
    rust.push_str(" match _env_old { ");
    if undefined_is_absent {
        match (layout, shapes.get(layout)) {
            (Type::Atom, _) => write!(rust, "Some(\"undefined\") => {missing}, ").unwrap(),
            (Type::Shape(id), Some(Shape::Union(members))) => {
                if let Some(index) = members.iter().position(|&ty| ty == Type::Atom) {
                    write!(
                        rust,
                        "Some(Shape{id}::V{index}(\"undefined\")) => {missing}, "
                    )
                    .unwrap();
                }
            }
            _ => {}
        }
    }
    rust.push_str("Some(_env_value) => { let _env_present = ");
    expression(present, indices, rust, line, mappings, representation);
    let found = coerce("_env_present", present.ty, expr.ty, shapes);
    write!(rust, "; {found} }}, None => {missing} }} }}").unwrap();
}
