//! The functions of `Kernel` that expanded code calls by name, outside
//! guards, where Elixir rewrites them to `:erlang` only as it compiles:
//! each runs as `Kernel` defines it, over `:erlang`'s.

use crate::value::Value;
use crate::{Evaluated, erlang, unsupported};

/// `Kernel.function(args)`.
pub fn call(function: &str, args: Vec<Value>) -> Evaluated<Value> {
    match (function, args.as_slice()) {
        // `:erlang.element(index + 1, tuple)`.
        ("elem", [tuple, index]) => {
            let position = erlang::call("+", vec![index.clone(), Value::Int(1)])?;
            erlang::call("element", vec![position, tuple.clone()])
        }
        // `:erlang.setelement(index + 1, tuple, value)`.
        ("put_elem", [tuple, index, value]) => {
            let position = erlang::call("+", vec![index.clone(), Value::Int(1)])?;
            erlang::call("setelement", vec![position, tuple.clone(), value.clone()])
        }
        _ => unsupported(format!(
            "Kernel.{function}/{}, which the evaluator does not run yet",
            args.len()
        )),
    }
}
