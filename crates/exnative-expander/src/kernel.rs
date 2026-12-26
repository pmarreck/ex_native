//! What expansion needs to know of modules it does not compile: Kernel's
//! functions and macros, which every module imports, Application's macros,
//! which every module requires, the functions and macros a module may
//! import from Bitwise and ExUnit.Assertions, and the special forms. Written from pinned
//! Elixir's `__info__/1`; the expanderComparison check fails when they
//! differ from it (`expander-compare --kernel-info`). Elixir's other
//! modules come from the generated table, crates/exnative-expander/src/
//! modules_table.rs.

use crate::modules_table::MODULES;

pub const KERNEL_FUNCTIONS: &[(&str, usize)] = &[
    ("!=", 2),
    ("!==", 2),
    ("*", 2),
    ("**", 2),
    ("+", 1),
    ("+", 2),
    ("++", 2),
    ("-", 1),
    ("-", 2),
    ("--", 2),
    ("/", 2),
    ("<", 2),
    ("<=", 2),
    ("==", 2),
    ("===", 2),
    ("=~", 2),
    (">", 2),
    (">=", 2),
    ("abs", 1),
    ("apply", 2),
    ("apply", 3),
    ("binary_part", 3),
    ("binary_slice", 2),
    ("binary_slice", 3),
    ("bit_size", 1),
    ("byte_size", 1),
    ("ceil", 1),
    ("div", 2),
    ("elem", 2),
    ("exit", 1),
    ("floor", 1),
    ("function_exported?", 3),
    ("get_and_update_in", 3),
    ("get_in", 2),
    ("hd", 1),
    ("inspect", 1),
    ("inspect", 2),
    ("is_atom", 1),
    ("is_binary", 1),
    ("is_bitstring", 1),
    ("is_boolean", 1),
    ("is_float", 1),
    ("is_function", 1),
    ("is_function", 2),
    ("is_integer", 1),
    ("is_list", 1),
    ("is_map", 1),
    ("is_map_key", 2),
    ("is_number", 1),
    ("is_pid", 1),
    ("is_port", 1),
    ("is_reference", 1),
    ("is_tuple", 1),
    ("length", 1),
    ("macro_exported?", 3),
    ("make_ref", 0),
    ("map_size", 1),
    ("max", 2),
    ("min", 2),
    ("node", 0),
    ("node", 1),
    ("not", 1),
    ("pop_in", 2),
    ("put_elem", 3),
    ("put_in", 3),
    ("rem", 2),
    ("round", 1),
    ("self", 0),
    ("send", 2),
    ("spawn", 1),
    ("spawn", 3),
    ("spawn_link", 1),
    ("spawn_link", 3),
    ("spawn_monitor", 1),
    ("spawn_monitor", 3),
    ("struct", 1),
    ("struct", 2),
    ("struct!", 1),
    ("struct!", 2),
    ("throw", 1),
    ("tl", 1),
    ("to_timeout", 1),
    ("trunc", 1),
    ("tuple_size", 1),
    ("update_in", 3),
];

pub const KERNEL_MACROS: &[(&str, usize)] = &[
    ("!", 1),
    ("&&", 2),
    ("..", 0),
    ("..", 2),
    ("..//", 3),
    ("<>", 2),
    ("@", 1),
    ("alias!", 1),
    ("and", 2),
    ("binding", 0),
    ("binding", 1),
    ("dbg", 0),
    ("dbg", 1),
    ("dbg", 2),
    ("def", 1),
    ("def", 2),
    ("defdelegate", 2),
    ("defexception", 1),
    ("defguard", 1),
    ("defguardp", 1),
    ("defimpl", 2),
    ("defimpl", 3),
    ("defmacro", 1),
    ("defmacro", 2),
    ("defmacrop", 1),
    ("defmacrop", 2),
    ("defmodule", 2),
    ("defoverridable", 1),
    ("defp", 1),
    ("defp", 2),
    ("defprotocol", 2),
    ("defstruct", 1),
    ("destructure", 2),
    ("get_and_update_in", 2),
    ("get_in", 1),
    ("if", 2),
    ("in", 2),
    ("is_exception", 1),
    ("is_exception", 2),
    ("is_nil", 1),
    ("is_non_struct_map", 1),
    ("is_struct", 1),
    ("is_struct", 2),
    ("match?", 2),
    ("or", 2),
    ("pop_in", 1),
    ("put_in", 2),
    ("raise", 1),
    ("raise", 2),
    ("reraise", 2),
    ("reraise", 3),
    ("sigil_C", 2),
    ("sigil_D", 2),
    ("sigil_N", 2),
    ("sigil_R", 2),
    ("sigil_S", 2),
    ("sigil_T", 2),
    ("sigil_U", 2),
    ("sigil_W", 2),
    ("sigil_c", 2),
    ("sigil_r", 2),
    ("sigil_s", 2),
    ("sigil_w", 2),
    ("tap", 2),
    ("then", 2),
    ("to_char_list", 1),
    ("to_charlist", 1),
    ("to_string", 1),
    ("unless", 2),
    ("update_in", 2),
    ("use", 1),
    ("use", 2),
    ("var!", 1),
    ("var!", 2),
    ("|>", 2),
    ("||", 2),
];

pub const APPLICATION_MACROS: &[(&str, usize)] = &[
    ("__using__", 1),
    ("compile_env", 2),
    ("compile_env", 3),
    ("compile_env!", 2),
];

pub const BITWISE_FUNCTIONS: &[(&str, usize)] = &[
    ("&&&", 2),
    ("<<<", 2),
    (">>>", 2),
    ("^^^", 2),
    ("band", 2),
    ("bnot", 1),
    ("bor", 2),
    ("bsl", 2),
    ("bsr", 2),
    ("bxor", 2),
    ("|||", 2),
    ("~~~", 1),
];

pub const BITWISE_MACROS: &[(&str, usize)] = &[("__using__", 1)];

/// Public functions and macros of OTP's `:logger` Elixir application module.
pub const LOGGER_FUNCTIONS: &[(&str, usize)] = &[
    ("__do_log__", 4),
    ("add_backend", 1),
    ("add_backend", 2),
    ("add_handlers", 1),
    ("add_translator", 1),
    ("app_stop", 0),
    ("bare_log", 2),
    ("bare_log", 3),
    ("compare_levels", 2),
    ("configure", 1),
    ("configure_backend", 2),
    ("delete_all_module_levels", 0),
    ("delete_application_level", 1),
    ("delete_module_level", 1),
    ("delete_process_level", 1),
    ("disable", 1),
    ("enable", 1),
    ("flush", 0),
    ("get_module_level", 0),
    ("get_module_level", 1),
    ("get_process_level", 1),
    ("level", 0),
    ("levels", 0),
    ("metadata", 0),
    ("metadata", 1),
    ("put_application_level", 2),
    ("put_module_level", 2),
    ("put_process_level", 2),
    ("remove_backend", 1),
    ("remove_backend", 2),
    ("remove_translator", 1),
    ("reset_metadata", 0),
    ("reset_metadata", 1),
];

pub const LOGGER_MACROS: &[(&str, usize)] = &[
    ("alert", 1),
    ("alert", 2),
    ("bare_log", 2),
    ("bare_log", 3),
    ("critical", 1),
    ("critical", 2),
    ("debug", 1),
    ("debug", 2),
    ("emergency", 1),
    ("emergency", 2),
    ("error", 1),
    ("error", 2),
    ("info", 1),
    ("info", 2),
    ("log", 2),
    ("log", 3),
    ("notice", 1),
    ("notice", 2),
    ("warn", 1),
    ("warn", 2),
    ("warning", 1),
    ("warning", 2),
];

pub const EEX_FUNCTIONS: &[(&str, usize)] = &[
    ("__compile_file__", 3),
    ("__compile_string__", 3),
    ("compile_file", 1),
    ("compile_file", 2),
    ("compile_string", 1),
    ("compile_string", 2),
    ("eval_file", 1),
    ("eval_file", 2),
    ("eval_file", 3),
    ("eval_string", 1),
    ("eval_string", 2),
    ("eval_string", 3),
    ("tokenize", 1),
    ("tokenize", 2),
];

pub const EEX_MACROS: &[(&str, usize)] = &[
    ("function_from_file", 3),
    ("function_from_file", 4),
    ("function_from_file", 5),
    ("function_from_string", 3),
    ("function_from_string", 4),
    ("function_from_string", 5),
];

pub const MIX_TASK_FUNCTIONS: &[(&str, usize)] = &[
    ("clear", 0),
    ("get", 1),
    ("load_all", 0),
    ("reenable", 1),
    ("rerun", 1),
    ("rerun", 2),
    ("run", 1),
    ("run", 2),
    ("shortdoc", 1),
];

pub const MIX_TASK_MACROS: &[(&str, usize)] = &[("__using__", 1)];

pub const MIX_GENERATOR_FUNCTIONS: &[(&str, usize)] = &[
    ("copy_file", 2),
    ("copy_file", 3),
    ("copy_template", 3),
    ("copy_template", 4),
    ("create_directory", 1),
    ("create_directory", 2),
    ("create_file", 2),
    ("create_file", 3),
    ("overwrite?", 1),
    ("overwrite?", 2),
];

pub const MIX_GENERATOR_MACROS: &[(&str, usize)] = &[("embed_template", 2), ("embed_text", 2)];

pub const EXUNIT_ASSERTIONS_FUNCTIONS: &[(&str, usize)] = &[
    ("__equal__?", 2),
    ("__expand_pattern__", 2),
    ("__match__", 5),
    ("__pins__", 1),
    ("__timeout__", 2),
    ("__timeout__", 5),
    ("assert", 2),
    ("assert_in_delta", 3),
    ("assert_in_delta", 4),
    ("assert_raise", 2),
    ("assert_raise", 3),
    ("flunk", 0),
    ("flunk", 1),
    ("refute", 2),
    ("refute_in_delta", 3),
    ("refute_in_delta", 4),
];

pub const EXUNIT_ASSERTIONS_MACROS: &[(&str, usize)] = &[
    ("assert", 1),
    ("assert_receive", 1),
    ("assert_receive", 2),
    ("assert_receive", 3),
    ("assert_received", 1),
    ("assert_received", 2),
    ("catch_error", 1),
    ("catch_exit", 1),
    ("catch_throw", 1),
    ("refute", 1),
    ("refute_receive", 1),
    ("refute_receive", 2),
    ("refute_receive", 3),
    ("refute_received", 1),
    ("refute_received", 2),
];

pub const SPECIAL_FORMS: &[(&str, usize)] = &[
    ("%", 2),
    ("%{}", 1),
    ("&", 1),
    (".", 2),
    ("::", 2),
    ("<<>>", 1),
    ("=", 2),
    ("^", 1),
    ("__CALLER__", 0),
    ("__DIR__", 0),
    ("__ENV__", 0),
    ("__MODULE__", 0),
    ("__STACKTRACE__", 0),
    ("__aliases__", 1),
    ("__block__", 1),
    ("__cursor__", 1),
    ("alias", 2),
    ("case", 2),
    ("cond", 1),
    ("fn", 1),
    ("for", 1),
    ("import", 2),
    ("quote", 2),
    ("receive", 1),
    ("require", 2),
    ("super", 1),
    ("try", 1),
    ("unquote", 1),
    ("unquote_splicing", 1),
    ("with", 1),
    ("{}", 1),
];

/// Whether `name/arity` is in a sorted table.
pub fn contains(table: &[(&str, usize)], name: &str, arity: usize) -> bool {
    table
        .binary_search_by(|&(n, a)| (n.as_bytes(), a).cmp(&(name.as_bytes(), arity)))
        .is_ok()
}

/// The macros of a module that every module requires, or `None` when it
/// is not one of them.
pub fn required_macros(module: &str) -> Option<&'static [(&'static str, usize)]> {
    match module {
        "Elixir.Kernel" => Some(KERNEL_MACROS),
        "Elixir.Application" => Some(APPLICATION_MACROS),
        _ => None,
    }
}

/// A table of names and arities.
pub type Table = &'static [(&'static str, usize)];

/// The functions and macros of one of Elixir's modules, as its
/// `__info__/1` gives them: Kernel's and Bitwise's from these tables, any
/// other's from the generated table of Elixir's modules. `None` for a
/// module that is not Elixir's.
pub fn exports(module: &str) -> Option<(Table, Table)> {
    match module {
        "Elixir.Kernel" => Some((KERNEL_FUNCTIONS, KERNEL_MACROS)),
        "Elixir.Bitwise" => Some((BITWISE_FUNCTIONS, BITWISE_MACROS)),
        "Elixir.Logger" => Some((LOGGER_FUNCTIONS, LOGGER_MACROS)),
        "Elixir.EEx" => Some((EEX_FUNCTIONS, EEX_MACROS)),
        "Elixir.Mix.Task" => Some((MIX_TASK_FUNCTIONS, MIX_TASK_MACROS)),
        "Elixir.Mix.Task.Compiler" => Some((&[], MIX_TASK_MACROS)),
        "Elixir.Mix.Generator" => Some((MIX_GENERATOR_FUNCTIONS, MIX_GENERATOR_MACROS)),
        "Elixir.ExUnit.Assertions" => Some((EXUNIT_ASSERTIONS_FUNCTIONS, EXUNIT_ASSERTIONS_MACROS)),
        _ => MODULES
            .binary_search_by(|&(name, _, _)| name.as_bytes().cmp(module.as_bytes()))
            .ok()
            .map(|at| (MODULES[at].1, MODULES[at].2)),
    }
}

/// The tables as `expander-compare --kernel-info` compares them with
/// pinned Elixir's: one `TABLE NAME/ARITY` line for each entry.
pub fn info_lines() -> Vec<String> {
    let tables: [(&str, &[(&str, usize)]); 8] = [
        ("kernel-function", KERNEL_FUNCTIONS),
        ("kernel-macro", KERNEL_MACROS),
        ("application-macro", APPLICATION_MACROS),
        ("bitwise-function", BITWISE_FUNCTIONS),
        ("bitwise-macro", BITWISE_MACROS),
        ("exunit-function", EXUNIT_ASSERTIONS_FUNCTIONS),
        ("exunit-macro", EXUNIT_ASSERTIONS_MACROS),
        ("special-form", SPECIAL_FORMS),
    ];
    tables
        .iter()
        .flat_map(|(table, entries)| {
            entries
                .iter()
                .map(move |(name, arity)| format!("{table} {name}/{arity}"))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_are_sorted_for_binary_search() {
        for table in [
            KERNEL_FUNCTIONS,
            KERNEL_MACROS,
            APPLICATION_MACROS,
            BITWISE_FUNCTIONS,
            BITWISE_MACROS,
            EXUNIT_ASSERTIONS_FUNCTIONS,
            EXUNIT_ASSERTIONS_MACROS,
            LOGGER_FUNCTIONS,
            LOGGER_MACROS,
            SPECIAL_FORMS,
        ] {
            assert!(
                table
                    .windows(2)
                    .all(|pair| (pair[0].0.as_bytes(), pair[0].1)
                        < (pair[1].0.as_bytes(), pair[1].1))
            );
        }
        assert!(contains(KERNEL_FUNCTIONS, "+", 2));
        assert!(contains(KERNEL_MACROS, "if", 2));
        assert!(!contains(KERNEL_FUNCTIONS, "if", 2));
    }
}
