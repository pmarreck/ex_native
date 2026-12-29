//! Application environment cells and their reads and writes.
//!
//! Each cell holds `None` until first use, then the configured starting value
//! or the last stored value. Native programs keep cells in thread-local
//! storage. Actor programs share the application environment, and each
//! actor owns its process dictionary.

use crate::analysis::Capability;
mod controller;
mod lifecycle;
pub(super) use controller::controlled;
pub(super) use lifecycle::transition;

use super::{Mapping, Representation, expression};
use crate::analysis::{DictAction, EnvKey, FunctionId, Program, Type, TypedExpr};
use crate::shapes::Repr;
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
    let writer = representation.actor_context
        && (program
            .reachability
            .capabilities
            .contains_key(&Capability::APPLICATION_ENVIRONMENT_BATCH)
            || !program.application_lifecycle.is_empty());
    if representation.actor_context {
        actor_dictionary(program, rust, representation);
    }
    if writer {
        rust.push_str("static EXN_APPLICATION_ENV_WRITER: std::sync::Mutex<()> = std::sync::Mutex::new(());\n");
    }
    if program
        .reachability
        .adapters
        .contains_key("exnative_bif.logger_primary_transaction/1")
    {
        rust.push_str(
            "static EXN_LOGGER_PRIMARY_WRITER: std::sync::Mutex<()> = std::sync::Mutex::new(());\n",
        );
    }
    let error = if runtime_errors {
        "RuntimeError"
    } else {
        "std::io::Error"
    };
    if representation.actor_context
        && program
            .application_env
            .iter()
            .any(|cell| matches!(cell.name, EnvKey::PersistentTerm(_)))
    {
        rust.push_str("static EXN_PERSISTENT_TERM_WRITER: std::sync::Mutex<()> = std::sync::Mutex::new(());\n");
    }
    for (index, cell) in program.application_env.iter().enumerate() {
        let layout = representation.rust_type(cell.layout);
        match &cell.name {
            EnvKey::Application(app, key) => {
                writeln!(rust, "// Application environment :{app} :{key}").unwrap();
            }
            EnvKey::PersistentTerm(key) => {
                writeln!(rust, "// Persistent term {key:?}").unwrap();
                super::persistent_term::cell(
                    index,
                    &layout,
                    representation.actor_context,
                    error,
                    rust,
                );
                continue;
            }
            EnvKey::LoggerPrimary => writeln!(rust, "// Logger primary configuration").unwrap(),
            EnvKey::LoggerModuleLevels => writeln!(rust, "// Logger module levels").unwrap(),
            EnvKey::LoggerHandlers => writeln!(rust, "// Logger handlers").unwrap(),
            EnvKey::Dictionary(_) if representation.actor_context => continue,
            EnvKey::Dictionary(key) => writeln!(rust, "// Process dictionary {key:?}").unwrap(),
        }
        let retained = program
            .application_lifecycle
            .iter()
            .any(|app| app.cells.contains(&index));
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
        initializer(
            "initial",
            index,
            cell.initial.as_ref(),
            cell.layout,
            error,
            indices,
            rust,
            mappings,
            representation,
        );
        let persist_write = if retained {
            lifecycle::retained_cell(index, cell, error, indices, rust, mappings, representation);
            format!("if _persistent {{ exn_env_persist_{index}(value.clone()); }} ")
        } else {
            String::new()
        };
        if representation.actor_context {
            let coordinated = writer && matches!(cell.name, EnvKey::Application(..));
            let store = if coordinated { "store" } else { "write" };
            writeln!(
                rust,
                "fn exn_env_read_{index}() -> Result<Option<{layout}>, {error}> {{\n    let mut _cell = EXN_ENV_{index}.lock().unwrap_or_else(|poisoned| poisoned.into_inner());\n    if _cell.is_none() {{ *_cell = Some(exn_env_initial_{index}()?); }}\n    Ok(_cell.clone().flatten())\n}}\nfn exn_env_{store}_{index}(value: Option<{layout}>, _persistent: bool) {{\n    {persist_write}*EXN_ENV_{index}.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(value);\n}}\n"
            )
            .unwrap();
            if coordinated {
                write!(
                    rust,
                    "fn exn_env_write_{index}(value: Option<{layout}>, persistent: bool) {{ "
                )
                .unwrap();
                writer_lock(rust);
                writeln!(rust, "exn_env_store_{index}(value, persistent); }}").unwrap();
            }
        } else {
            writeln!(
                rust,
                "fn exn_env_read_{index}() -> Result<Option<{layout}>, {error}> {{\n    if let Some(_value) = EXN_ENV_{index}.with(|_cell| _cell.borrow().clone()) {{ return Ok(_value); }}\n    let _initial = exn_env_initial_{index}()?;\n    EXN_ENV_{index}.with(|_cell| *_cell.borrow_mut() = Some(_initial.clone()));\n    Ok(_initial)\n}}\nfn exn_env_write_{index}(value: Option<{layout}>, _persistent: bool) {{\n    {persist_write}EXN_ENV_{index}.with(|_cell| *_cell.borrow_mut() = Some(value));\n}}\n"
            )
            .unwrap();
        }
    }
    lifecycle::functions(program, error, rust, representation);
}

#[allow(clippy::too_many_arguments)]
fn initializer<'a>(
    name: &str,
    index: usize,
    value: Option<&'a TypedExpr>,
    layout: Type,
    error: &str,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let layout_name = representation.rust_type(layout);
    writeln!(
        rust,
        "fn exn_env_{name}_{index}() -> Result<Option<{layout_name}>, {error}> {{"
    )
    .unwrap();
    match value {
        Some(value) => {
            let line = rust.lines().count() + 1;
            rust.push_str("    let _initial = ");
            expression(value, indices, rust, line, mappings, representation);
            let value = representation.shapes.convert("_initial", value.ty, layout);
            writeln!(rust, ";\n    Ok(Some({value}))\n}}").unwrap();
        }
        None => rust.push_str("    Ok(None)\n}\n"),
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
        let layout = representation.rust_type(cell.layout);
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
    let found = representation
        .shapes
        .convert("_env_present", present.ty, expr.ty);
    write!(rust, "; {found} }}, None => ").unwrap();
    match absent {
        // A raise diverges, so it needs no conversion to the result layout.
        Some(absent) if absent.diverges() => {
            expression(absent, indices, rust, line, mappings, representation);
        }
        Some(absent) => {
            rust.push_str("{ let _env_absent = ");
            expression(absent, indices, rust, line, mappings, representation);
            let value = representation
                .shapes
                .convert("_env_absent", absent.ty, expr.ty);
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
    value: Option<&'a TypedExpr>,
    persistent: crate::analysis::EnvironmentPersistence,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let persistent = persistence(persistent);
    let Some(value) = value else {
        write!(
            rust,
            "{{ exn_env_write_{cell}(None, {persistent}); \"ok\" }}"
        )
        .unwrap();
        return;
    };
    rust.push_str("{ let _env_store = ");
    expression(value, indices, rust, line, mappings, representation);
    let stored = representation
        .shapes
        .convert("_env_store", value.ty, layout);
    write!(
        rust,
        "; exn_env_write_{cell}(Some({stored}), {persistent}); \"ok\" }}"
    )
    .unwrap();
}

#[allow(clippy::too_many_arguments)]
pub(super) fn batch_write<'a>(
    cells: &[(usize, Type)],
    values: &'a [TypedExpr],
    persistent: crate::analysis::EnvironmentPersistence,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let persistent = persistence(persistent);
    if cells.is_empty() {
        rust.push_str("\"ok\"");
        return;
    }
    rust.push_str("{ ");
    for (index, value) in values.iter().enumerate() {
        write!(rust, "let _env_store_{index} = ").unwrap();
        expression(value, indices, rust, line, mappings, representation);
        rust.push_str("; ");
    }
    let store = if representation.actor_context {
        writer_lock(rust);
        "store"
    } else {
        "write"
    };
    for (index, (&(cell, layout), value)) in cells.iter().zip(values).enumerate() {
        let stored =
            representation
                .shapes
                .convert(&format!("_env_store_{index}"), value.ty, layout);
        write!(
            rust,
            "exn_env_{store}_{cell}(Some({stored}), {persistent}); "
        )
        .unwrap();
    }
    rust.push_str("\"ok\" }");
}

fn persistence(value: crate::analysis::EnvironmentPersistence) -> &'static str {
    use crate::analysis::EnvironmentPersistence::{Literal, Selected};
    match value {
        Literal(false) => "false",
        Literal(true) => "true",
        Selected => "_env_persistent",
    }
}

fn writer_lock(rust: &mut String) {
    rust.push_str("let _env_writer = EXN_APPLICATION_ENV_WRITER.lock().unwrap_or_else(|poisoned| poisoned.into_inner()); ");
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
    let missing = shapes.convert("_env_absent", absent.ty, expr.ty);
    let stored = if let DictAction::Store(value) = action {
        rust.push_str("; let _env_store = ");
        expression(value, indices, rust, line, mappings, representation);
        Some(shapes.convert("_env_store", value.ty, layout))
    } else {
        None
    };
    if representation.reading_process_dictionary {
        assert!(matches!(action, DictAction::Read));
        write!(rust, "; let _env_old = _entry_{cell}.clone();").unwrap();
    } else if representation.actor_context {
        let operation = match (action, stored) {
            (DictAction::Store(_), Some(stored)) => format!("replace({stored})"),
            (DictAction::Erase, _) => "take()".into(),
            (DictAction::Read, _) => "clone()".into(),
            (DictAction::Store(_), None) => unreachable!("a dictionary write has a value"),
        };
        write!(rust, "; let _env_old = _actor.own_dictionary().cell_{cell}.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).{operation};").unwrap();
    } else {
        write!(rust, "; let _env_old = exn_env_read_{cell}()?;").unwrap();
        if let Some(stored) = stored {
            write!(rust, " exn_env_write_{cell}(Some({stored}), false);").unwrap();
        } else if matches!(action, DictAction::Erase) {
            write!(rust, " exn_env_write_{cell}(None, false);").unwrap();
        }
    }
    rust.push_str(" match _env_old { ");
    if undefined_is_absent {
        match shapes.layout(layout) {
            (Repr::Atom, _) => write!(rust, "Some(\"undefined\") => {missing}, ").unwrap(),
            (Repr::Shape(id), Some(Shape::Union(members))) => {
                if let Some(index) = members.iter().position(|&ty| ty.is_atom()) {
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
    let found = shapes.convert("_env_present", present.ty, expr.ty);
    write!(rust, "; {found} }}, None => {missing} }} }}").unwrap();
}
