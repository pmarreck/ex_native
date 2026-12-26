use super::*;
use crate::analysis::FunctionTail;
use crate::diagnostic::Span;

fn expr(kind: ExprKind) -> TypedExpr {
    TypedExpr {
        id: "spec".into(),
        span: Span {
            file: "registry.ex".into(),
            line: 1,
            column: 1,
            end_line: None,
            end_column: None,
        },
        ty: Type::ATOM,
        kind,
    }
}

fn builder(index: usize) -> FunctionId {
    FunctionId::new("RegistryFixture", &format!("build_{index}"), 0)
}

fn twice(index: usize) -> TypedExpr {
    let call = || Box::new(expr(ExprKind::Call(builder(index), Vec::new())));
    expr(ExprKind::ListAppend(call(), call()))
}

#[test]
fn shared_builders_contribute_each_source_once_and_cycles_are_rejected() {
    let mut functions = BTreeMap::new();
    for index in 0..=8 {
        let body = if index == 0 {
            expr(ExprKind::List {
                items: vec![expr(ExprKind::Atom("clause".into()))],
                tail: None,
            })
        } else {
            twice(index - 1)
        };
        functions.insert(
            builder(index),
            LoweredFunction {
                beam_proves_no_return: false,
                body,
                native_keyword_fetch: false,
                native_map_pop: false,
                native_keyword_put: false,
                native_map_into: false,
                native_helper: false,
                span: expr(ExprKind::Atom("test".into())).span,
                origin: builder(index),
                native_frame_file: None,
                origin_verified: true,
                direct_float_frame: None,
                params: Vec::new(),
                tail: FunctionTail::Ordinary,
            },
        );
    }
    let count = |functions: &BTreeMap<FunctionId, LoweredFunction>| {
        let spec = twice(8);
        let mut leaves = Vec::new();
        collect_specs(&spec, None, functions, &mut Default::default(), &mut leaves)?;
        Some(leaves.len())
    };
    assert_eq!(count(&functions), Some(1));
    functions.get_mut(&builder(0)).unwrap().body = twice(8);
    assert_eq!(count(&functions), None);
}
