//! New functions share the same defaults in entry points and lifted closures.
use super::module_name;
use crate::diagnostic::Span;
use crate::wire::{Function, Implementation};

pub(super) fn function(
    module_atom: &str,
    name: &str,
    arity: usize,
    span: Span,
    implementation: Implementation,
) -> Function {
    Function {
        module: module_name(module_atom).into(),
        module_atom: Some(module_atom.into()),
        name: name.into(),
        arity,
        public: false,
        span,
        implementation: Some(implementation),
        entry_source: None,
        function_mfa: None,
        inspect_ignores_options: false,
        adapter_fallback: false,
        native_helper: false,
        provenance: None,
        // No stock macro can execute on this source path. The compiler's
        // dependency check also excludes precompiled frontend inputs.
        original_macro_expansions: Some(Default::default()),
        direct_float_frame: None,
        native_frame_file: None,
        lifted: false,
        stack_origin: None,
        enumerable_source: None,
        enumerable_reduce_wrapper: false,
        enumerable_completion: None,
        enumerable_origin: None,
        module_params: vec![],
        literal_params: vec![],
        registration_params: vec![],
        apply_args: vec![],
        read_params: vec![],
        write_params: vec![],
        struct_constructor: None,
        specs: vec![],
    }
}
