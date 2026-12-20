//! Resolve a finite choice of server callbacks. Bind every operand in
//! source order before dispatching. In particular, Erlang evaluates a
//! registration address before the callback and Elixir evaluates options
//! after the initializer argument.
use super::{
    Analyzer, Api, Diagnostic, ExprKind, Selector, Span, Type, TypedExpr,
    api::{Relation, StartOptions},
};

impl Analyzer<'_> {
    pub(super) fn select_callback(
        &mut self,
        module: TypedExpr,
        argument: TypedExpr,
        options: StartOptions,
        api: Api,
        relation: Relation,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let StartOptions {
            name,
            timeout,
            timeout_first,
            directory,
        } = options;
        debug_assert!(directory.is_none());
        let first = api == Api::Erlang && name.is_some();
        let index = usize::from(first);
        let mut inputs = vec![module, argument];
        let has_name = name.is_some();
        let has_timeout = timeout.is_some();
        if first {
            inputs.insert(0, name.expect("registered server"));
            inputs.extend(timeout);
        } else if timeout_first {
            inputs.extend(timeout);
            inputs.extend(name);
        } else {
            inputs.extend(name);
            inputs.extend(timeout);
        }
        self.select_server_module(
            inputs[index].ty,
            Selector::Module(index),
            inputs,
            |analyzer, atom, mut values| {
                let mut callback = values.remove(index);
                callback.ty = analyzer.shapes.atom(&atom);
                callback.kind = ExprKind::Atom(atom);
                let argument = values.remove(index);
                let mut values = values.into_iter();
                let mut options = StartOptions {
                    timeout_first,
                    ..Default::default()
                };
                if has_timeout && timeout_first {
                    options.timeout = values.next();
                }
                if has_name {
                    options.name = values.next();
                }
                if has_timeout && !timeout_first {
                    options.timeout = values.next();
                }
                analyzer.start_with_directory(callback, argument, options, api, relation, span)
            },
        )
    }
}
