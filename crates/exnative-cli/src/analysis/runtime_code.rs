use super::FunctionId;

pub(super) fn needs_runtime_code(id: &FunctionId) -> bool {
    matches!(
        (id.module.as_str(), id.name.as_str(), id.arity),
        ("Code", "eval_string" | "eval_quoted", 1..=3)
            | ("Code", "eval_quoted_with_env", 3 | 4)
            | ("Code", "eval_file" | "require_file", 1 | 2)
            | (
                "Code",
                "compile_file" | "compile_quoted" | "compile_string",
                1 | 2
            )
            | ("Module", "create", 3)
            | ("code", "load_binary", 3)
            | ("code", "load_abs", 1 | 2)
            | (
                "code",
                "load_file" | "atomic_load" | "prepare_loading" | "finish_loading",
                1
            )
    )
}
