use super::{
    Analyzer, CaseClause, ExprKind, FunctionId, MatchCheck, MatchFailure, MatchStep, PatternPlan,
    PatternScope, Subject, Type, TypedExpr,
};
use crate::analysis::{
    Adapter, CollectionArm, CollectorValue, CustomCollector, ForCollection, ForDomain, Iteration,
    ListDomain, ListOperation, ListPredicate, Projection, ResourceMode, StreamOperation,
};
use crate::compare::Comparison;
use crate::diagnostic::{Diagnostic, Span};
use crate::int_checked::BinaryOp;
use crate::shapes::{Shape, Shapes};
use crate::wire::{
    BitSegment, Clause, EnumerableCompletion, EnumerableSource, Expr, ForResult, ForStep, Node,
    NumericBitSize, Pattern, PatternNode,
};
use std::rc::Rc;

enum ForTerminal<'a> {
    Yield {
        body: &'a Expr,
        unique: bool,
    },
    Reduce {
        origin: &'a Expr,
        ty: Type,
        clauses: &'a [Clause],
    },
}

#[derive(Clone, Copy)]
enum ReductionConsumer {
    Ordinary,
    ForReduce,
    EnumReduce,
    EnumTake,
}

enum ReductionResult {
    Done(Type),
    Take(Type),
}

struct IterationSource {
    source: TypedExpr,
    completions: Vec<IterationCompletion>,
}

struct IterationCompletion {
    prepare: TypedExpr,
    success: Option<TypedExpr>,
    result_callback: Option<(TypedExpr, bool)>,
    result: Option<TypedExpr>,
    cleanup: Option<TypedExpr>,
}

impl IterationSource {
    fn direct(source: TypedExpr) -> Self {
        Self {
            source,
            completions: Vec::new(),
        }
    }

    fn traverse(self, nil: Type, domain: ForDomain, body: Option<TypedExpr>) -> TypedExpr {
        let id = format!("{}.traverse", self.source.id);
        let span = self.source.span.clone();
        let traversal = match body {
            Some(body) => TypedExpr {
                id: id.clone(),
                span: span.clone(),
                ty: Type::ATOM,
                kind: ExprKind::ForLoop {
                    source: Box::new(self.source),
                    domain,
                    body: Box::new(body),
                },
            },
            None => discard(self.source, nil),
        };
        self.completions
            .into_iter()
            .rev()
            .fold(traversal, |mut body, completion| {
                debug_assert!(completion.result_callback.is_none());
                let scope = format!("{}.completion", completion.prepare.id);
                if let Some(success) = completion.success {
                    body = TypedExpr {
                        id: format!("{scope}.success"),
                        span: span.clone(),
                        ty: Type::ATOM,
                        kind: ExprKind::Block(vec![body, discard(success, nil)]),
                    };
                }
                if let Some(result) = completion.result {
                    body = TypedExpr {
                        id: format!("{scope}.result"),
                        span: span.clone(),
                        ty: result.ty,
                        kind: ExprKind::Block(vec![body, result]),
                    };
                }
                if let Some(cleanup) = completion.cleanup {
                    body = TypedExpr {
                        id: format!("{scope}.cleanup"),
                        span: span.clone(),
                        ty: body.ty,
                        kind: ExprKind::TryAfter {
                            body: Box::new(body),
                            cleanup: Box::new(cleanup),
                            on_error: false,
                        },
                    };
                }
                TypedExpr {
                    id: scope,
                    span: span.clone(),
                    ty: body.ty,
                    kind: ExprKind::ForEnumerable {
                        prepare: Box::new(completion.prepare),
                        body: Box::new(body),
                    },
                }
            })
    }
}

impl Analyzer<'_> {
    pub(in crate::analysis) fn stream_sequence(
        &mut self,
        adapter: Adapter,
        initial: TypedExpr,
        next: TypedExpr,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        self.iteration_callback(&next, adapter.name(), 1)?;
        let type_id = if adapter == Adapter::StreamUnfold {
            self.shapes.stream_unfold(initial.ty, next.ty)
        } else {
            self.shapes.stream_iterate(initial.ty, next.ty)
        };
        Ok((type_id, ExprKind::Tuple(vec![initial, next])))
    }

    pub(in crate::analysis) fn stream_resource(
        &mut self,
        start: TypedExpr,
        next: TypedExpr,
        after: TypedExpr,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let name = Adapter::StreamResource.name();
        self.iteration_callback(&start, name, 0)?;
        self.iteration_callback(&next, name, 1)?;
        self.iteration_callback(&after, name, 1)?;
        let layout = self.shapes.stream_resource(start.ty, next.ty, after.ty);
        Ok((layout, ExprKind::Tuple(vec![start, next, after])))
    }

    pub(in crate::analysis) fn consume_stream(
        &mut self,
        operation: StreamOperation,
        stream: TypedExpr,
        bound: TypedExpr,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        if !bound.ty.is_integer() {
            return Err(self.reject(
                "EXN-TYPE",
                "stream enumeration requires an integer bound",
                &bound.span,
            ));
        }
        let (initial, callback) = match self.shapes.get(stream.ty) {
            Some(Shape::StreamIterate { initial, next }) => (*initial, *next),
            Some(Shape::StreamResource { .. } | Shape::StreamUnfold { .. }) => {
                return self.consume_resource(operation, stream, bound, span);
            }
            _ => unreachable!("stream consumer requires a stream"),
        };
        let (state, next) =
            self.stable_accumulator(initial, span, "Stream.iterate/2", |analyzer, state| {
                analyzer.call_stream_field(&stream, 1, callback, Some(state), span)
            })?;
        let result = match operation {
            StreamOperation::Take => self.shapes.list(Some(state)),
            StreamOperation::Fetch => self.shapes.tuple(vec![Type::ATOM, state]),
        };
        self.record_capability("stream-consumption", Adapter::StreamIterate.name());
        Ok((
            result,
            ExprKind::StreamConsume {
                operation,
                stream: Box::new(stream),
                bound: Box::new(bound),
                state,
                next: Box::new(next),
            },
        ))
    }

    fn call_stream_field(
        &mut self,
        stream: &TypedExpr,
        field: usize,
        function: Type,
        state: Option<Type>,
        span: &Span,
    ) -> Result<TypedExpr, Diagnostic> {
        let id = format!("{}.stream.callback.{field}", stream.id);
        let callback = TypedExpr {
            id: format!("{id}.callee"),
            span: span.clone(),
            ty: function,
            kind: ExprKind::StreamField(field),
        };
        let args = state
            .into_iter()
            .map(|ty| TypedExpr {
                id: format!("{id}.state"),
                span: span.clone(),
                ty,
                kind: ExprKind::ForItem {
                    bit_frame: false,
                    preserve: false,
                },
            })
            .collect();
        let (ty, kind) = self.invoke_values(&id, span, callback, args)?;
        Ok(TypedExpr {
            id,
            span: span.clone(),
            ty,
            kind,
        })
    }

    fn consume_resource(
        &mut self,
        operation: StreamOperation,
        stream: TypedExpr,
        bound: TypedExpr,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let stage = |label: &str, ty, kind| TypedExpr {
            id: format!("{}.stream.{label}", stream.id),
            span: span.clone(),
            ty,
            kind,
        };
        let (start, next, after, mode, name) = match self.shapes.get(stream.ty) {
            Some(Shape::StreamResource { start, next, after }) => {
                let (start, next, after) = (*start, *next, *after);
                (
                    self.call_stream_field(&stream, 0, start, None, span)?,
                    next,
                    Some(after),
                    ResourceMode::Resource,
                    Adapter::StreamResource.name(),
                )
            }
            Some(Shape::StreamUnfold { initial, next }) => (
                stage("initial", *initial, ExprKind::StreamField(0)),
                *next,
                None,
                ResourceMode::Unfold,
                Adapter::StreamUnfold.name(),
            ),
            _ => unreachable!("finite stream layout"),
        };
        let layout = |analyzer: &mut Self, step: &TypedExpr| {
            if mode == ResourceMode::Unfold {
                Ok(analyzer.unfold_layout(step))
            } else {
                analyzer.resource_layout(step)
            }
        };
        let (state, next) = self.stable_state(start.ty, span, name, |analyzer, state| {
            let step = analyzer.call_stream_field(&stream, 1, next, Some(state), span)?;
            let (successor, _) = layout(analyzer, &step)?;
            Ok((step, successor))
        })?;
        let after = match after {
            Some(after) => self.call_stream_field(&stream, 2, after, Some(state), span)?,
            None => stage(
                "cleanup",
                self.shapes.atom("nil"),
                ExprKind::Atom("nil".into()),
            ),
        };
        let (_, element) = layout(self, &next)?;
        let hit = if operation == StreamOperation::Fetch {
            element.map(|element| self.shapes.tuple(vec![Type::ATOM, element]))
        } else {
            None
        };
        let ty = match operation {
            StreamOperation::Take => self.shapes.list(element),
            StreamOperation::Fetch => self.shapes.union(hit.into_iter().chain([Type::ATOM])),
        };
        self.record_capability("resource-consumption", name);
        Ok((
            ty,
            ExprKind::ResourceConsume {
                operation,
                mode,
                stream: Box::new(stream),
                bound: Box::new(bound),
                state,
                element,
                hit,
                callbacks: Box::new([start, next, after]),
            },
        ))
    }

    fn unfold_layout(&mut self, step: &TypedExpr) -> (Option<Type>, Option<Type>) {
        let mut states = Vec::new();
        let mut items = Vec::new();
        for &ty in self.shapes.alternatives(&step.ty) {
            if let Some(Shape::Tuple(fields)) = self.shapes.get(ty)
                && let [element, state] = fields.as_slice()
            {
                items.push(*element);
                states.push(*state);
            }
        }
        let state = (!states.is_empty()).then(|| self.shapes.union(states));
        let element = (!items.is_empty()).then(|| self.shapes.union(items));
        (state, element)
    }

    fn resource_layout(
        &mut self,
        step: &TypedExpr,
    ) -> Result<(Option<Type>, Option<Type>), Diagnostic> {
        if step.diverges() {
            return Ok((None, None));
        }
        let invalid = || {
            self.reject(
                "EXN-TYPE-UNRESOLVED",
                "Stream.resource/3 requires next results shaped as {list, state} or {:halt, state}",
                &step.span,
            )
        };
        let mut states = Vec::new();
        let mut items = Vec::new();
        for ty in self.shapes.alternatives(&step.ty) {
            let Some(Shape::Tuple(fields)) = self.shapes.get(*ty) else {
                return Err(invalid());
            };
            let [batch, state] = fields.as_slice() else {
                return Err(invalid());
            };
            states.push(*state);
            for &ty in self.shapes.alternatives(batch) {
                if !ty.is_atom() {
                    let Some(element) = self.shapes.list_element(ty) else {
                        return Err(invalid());
                    };
                    items.extend(element);
                }
            }
        }
        let state = (!states.is_empty()).then(|| self.shapes.union(states));
        let element = (!items.is_empty()).then(|| self.shapes.union(items));
        Ok((state, element))
    }

    pub(in crate::analysis) fn list_predicate(
        &mut self,
        operation: ListPredicate,
        source: TypedExpr,
        predicate: TypedExpr,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let adapter = Adapter::ListPredicate(operation);
        let Some((domain, element)) = self.list_domain(source.ty) else {
            return Err(self.reject(
                "EXN-TYPE",
                format!("{} requires a typed proper list", adapter.name()),
                &source.span,
            ));
        };
        let local = |label: &str, ty, kind| TypedExpr {
            id: format!("{}.list-predicate.{label}", source.id),
            span: span.clone(),
            ty,
            kind,
        };
        let reference = |subject, ty, label| {
            local(
                label,
                ty,
                ExprKind::CaseValue {
                    subject,
                    steps: Vec::new(),
                },
            )
        };
        let list = self.shapes.list(element);
        let result = match operation {
            ListPredicate::FindIndex if element.is_none() => Type::ATOM,
            ListPredicate::FindIndex => self.shapes.union([Type::Integer, Type::ATOM]),
            ListPredicate::SplitWith => self.shapes.tuple(vec![list, list]),
        };
        let body = if let Some(element) = element {
            let item = local(
                "item",
                element,
                ExprKind::ForItem {
                    bit_frame: false,
                    preserve: operation == ListPredicate::SplitWith,
                },
            );
            let receiver = reference(1, predicate.ty, "predicate");
            let (condition, call) = self.invoke_values(
                &format!("{}.predicate", source.id),
                span,
                receiver,
                vec![item],
            )?;
            local(
                "match",
                result,
                ExprKind::ListPredicate {
                    operation,
                    source: Box::new(reference(0, source.ty, "source")),
                    predicate: Box::new(local("condition", condition, call)),
                    domain,
                },
            )
        } else {
            self.iteration_callback(&predicate, adapter.name(), 1)?;
            let kind = match operation {
                ListPredicate::FindIndex => ExprKind::Atom("nil".into()),
                ListPredicate::SplitWith => {
                    let empty = |label| {
                        local(
                            label,
                            list,
                            ExprKind::List {
                                items: Vec::new(),
                                tail: None,
                            },
                        )
                    };
                    ExprKind::Tuple(vec![empty("matching"), empty("remaining")])
                }
            };
            local("empty", result, kind)
        };
        Ok(self.case_expression(
            vec![source, predicate],
            vec![CaseClause {
                checks: Vec::new(),
                bindings: Vec::new(),
                guards: Vec::new(),
                body,
            }],
            true,
            MatchFailure::Unreachable,
        ))
    }

    pub(in crate::analysis) fn iterate(
        &mut self,
        args: [TypedExpr; 2],
        operation: Iteration,
        span: &Span,
        join: bool,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let list_map = matches!(operation, Iteration::ListMap | Iteration::ListKeyMap(_));
        let each = operation == Iteration::EnumEach;
        let flatten = operation == Iteration::EnumFlatMap;
        let filter = operation == Iteration::EnumFilter;
        let map = operation == Iteration::MapNew;
        let (source_index, callee_index) = if list_map { (1, 0) } else { (0, 1) };
        let source = &args[source_index];
        let callee = &args[callee_index];
        let function = Adapter::Iterate(operation).name();
        let local = |label: &str, ty, kind| TypedExpr {
            id: format!("{}.iteration.{label}", source.id),
            span: span.clone(),
            ty,
            kind,
        };
        let reference = |subject, label, ty| {
            local(
                label,
                ty,
                ExprKind::CaseValue {
                    subject,
                    steps: Vec::new(),
                },
            )
        };
        let source_reference = reference(source_index, "source", source.ty);
        if list_map && !self.shapes.is_list_domain(source.ty) {
            return Err(self.reject(
                "EXN-TYPE",
                "lists.map/2 requires a proper list",
                &source.span,
            ));
        }
        let (projected, domain, element) =
            self.iteration_source(source, source_reference, ReductionConsumer::Ordinary)?;
        let ok_type = self.shapes.atom("ok");
        let ok = || local("ok", ok_type, ExprKind::Atom("ok".into()));
        let body = if let Some(element) = element {
            let receiver = reference(callee_index, "function", callee.ty);
            let item = |label, preserve| {
                local(
                    label,
                    element,
                    ExprKind::ForItem {
                        bit_frame: false,
                        preserve,
                    },
                )
            };
            let call_id = format!("{}.iteration.call", source.id);
            let (mapped, call) = if let Iteration::ListKeyMap(position) = operation {
                let Some(Shape::Tuple(fields)) = self.shapes.get(element) else {
                    unreachable!("keymap selected a fixed tuple layout");
                };
                let field = local(
                    "field",
                    fields[position],
                    ExprKind::Project {
                        value: Box::new(item("field-tuple", true)),
                        projection: Projection::TupleElement(position),
                    },
                );
                let (ty, call) = self.invoke_values(&call_id, span, receiver, vec![field])?;
                let index = local("index", Type::Integer, ExprKind::Integer(position as i64));
                let replacement = local("replacement", ty, call);
                self.set_tuple_element(index, item("tuple", true), replacement, true)
            } else {
                self.invoke_values(&call_id, span, receiver, vec![item("item", filter)])?
            };
            let value = local("value", mapped, call);
            let value = if operation == Iteration::EnumMapJoin {
                let (ty, kind) = self.string_chars(value)?;
                local("converted", ty, kind)
            } else {
                value
            };
            let (step, collected) = if each {
                (value, None)
            } else if flatten {
                let projected = self.delegated_enumerable(value, ReductionConsumer::Ordinary)?;
                let (domain, element) = self.generator_domain(&projected.source)?;
                let body = element.map(|element| {
                    let item = local(
                        "nested-item",
                        element,
                        ExprKind::ForItem {
                            bit_frame: false,
                            preserve: false,
                        },
                    );
                    local(
                        "nested-yield",
                        Type::ATOM,
                        ExprKind::ForYield {
                            value: Box::new(item),
                            unique: false,
                        },
                    )
                });
                (
                    projected.traverse(self.shapes.atom("nil"), domain, body),
                    element,
                )
            } else {
                let (condition, value) = if filter {
                    (Some(value), item("kept-item", false))
                } else {
                    (None, value)
                };
                let collected = Some(value.ty);
                let yielded = local(
                    "yield",
                    Type::ATOM,
                    ExprKind::ForYield {
                        value: Box::new(value),
                        unique: false,
                    },
                );
                let step = if let Some(condition) = condition {
                    local(
                        "filter",
                        Type::ATOM,
                        ExprKind::ForFilter {
                            condition: Box::new(condition),
                            body: Box::new(yielded),
                        },
                    )
                } else {
                    yielded
                };
                (step, collected)
            };
            let loop_body = projected.traverse(self.shapes.atom("nil"), domain, Some(step));
            if each {
                local("result", Type::ATOM, ExprKind::Block(vec![loop_body, ok()]))
            } else {
                let (ty, collection) = if map {
                    self.map_collection(None, mapped, span)?
                } else if join && mapped.is_binary() {
                    (Type::Binary, ForCollection::Binary)
                } else {
                    (self.shapes.list(collected), ForCollection::List)
                };
                local(
                    "result",
                    ty,
                    ExprKind::ForCollect {
                        body: Box::new(loop_body),
                        seed: None,
                        element: collected,
                        collection,
                        unique: false,
                    },
                )
            }
        } else {
            self.iteration_callback(callee, function, 1)?;
            let result = if each {
                ok()
            } else if map {
                local("empty", self.shapes.map(None), ExprKind::Map(Vec::new()))
            } else if join {
                local("empty", Type::Binary, ExprKind::Binary(Vec::new()))
            } else {
                local(
                    "empty",
                    self.shapes.list(None),
                    ExprKind::List {
                        items: Vec::new(),
                        tail: None,
                    },
                )
            };
            local(
                "result",
                result.ty,
                ExprKind::Block(vec![
                    projected.traverse(self.shapes.atom("nil"), domain, None),
                    result,
                ]),
            )
        };
        let clause = CaseClause {
            checks: Vec::new(),
            bindings: Vec::new(),
            guards: Vec::new(),
            body,
        };
        Ok(self.case_expression(
            Vec::from(args),
            vec![clause],
            true,
            MatchFailure::Unreachable,
        ))
    }

    pub(in crate::analysis) fn map_join(
        &mut self,
        args: [TypedExpr; 3],
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let [source, separator, mapper] = &args;
        if !separator.ty.is_binary() {
            return Err(self.reject(
                "EXN-TYPE",
                "Enum.map_join/3 requires a binary separator",
                &separator.span,
            ));
        }
        let reference = |subject, argument: &TypedExpr| TypedExpr {
            id: format!("{}.map_join.{}", source.id, subject),
            span: argument.span.clone(),
            ty: argument.ty,
            kind: ExprKind::CaseValue {
                subject,
                steps: Vec::new(),
            },
        };
        let (ty, kind) = self.iterate(
            [reference(0, source), reference(2, mapper)],
            Iteration::EnumMapJoin,
            span,
            false,
        )?;
        let items = TypedExpr {
            id: format!("{}.map_join.items", source.id),
            span: span.clone(),
            ty,
            kind,
        };
        let adapter = Adapter::Join { separator: true };
        let (ty, kind) = self.lower_adapter(adapter, vec![items, reference(1, separator)], span)?;
        let output = TypedExpr {
            id: format!("{}.map_join.output", source.id),
            span: span.clone(),
            ty,
            kind,
        };
        let clause = CaseClause {
            checks: Vec::new(),
            bindings: Vec::new(),
            guards: Vec::new(),
            body: output,
        };
        Ok(self.case_expression(
            Vec::from(args),
            vec![clause],
            true,
            MatchFailure::Unreachable,
        ))
    }

    pub(in crate::analysis) fn reduce_elements(
        &mut self,
        args: [TypedExpr; 3],
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let [source, initial, callee] = &args;
        if let Some(wrapper) = self.source_enumerable_reducer(source.ty) {
            return self.source_reduction(wrapper, args, span);
        }
        let local = |label: &str, ty, kind| TypedExpr {
            id: format!("{}.reduce.{label}", source.id),
            span: span.clone(),
            ty,
            kind,
        };
        let reference = |subject, label, ty| {
            local(
                label,
                ty,
                ExprKind::CaseValue {
                    subject,
                    steps: Vec::new(),
                },
            )
        };
        let source_reference = local(
            "source",
            source.ty,
            ExprKind::ForSource {
                plain_map: self.source_is_plain_map(source),
            },
        );
        let (mut projected, domain, element) =
            self.iteration_source(source, source_reference, ReductionConsumer::EnumReduce)?;
        let (ty, step) = if let Some(element) = element {
            let call_id = format!("{}.reduce.call", source.id);
            let (ty, value) =
                self.stable_accumulator(initial.ty, span, "Enum.reduce/3", |analyzer, ty| {
                    let closure = reference(2, "function", callee.ty);
                    let item = local(
                        "item",
                        element,
                        ExprKind::ForItem {
                            bit_frame: false,
                            preserve: false,
                        },
                    );
                    let accumulator = local("accumulator", ty, ExprKind::ForAccumulator);
                    let (ty, kind) =
                        analyzer.invoke_values(&call_id, span, closure, vec![item, accumulator])?;
                    Ok(local("next", ty, kind))
                })?;
            if !self.shapes.same_repr(ty, initial.ty) {
                self.record_capability("enum-reduce-layouts", "Enum.reduce accumulator layouts");
            }
            let step = local(
                "step",
                Type::ATOM,
                ExprKind::ForUpdate {
                    value: Box::new(value),
                    destination: ty,
                },
            );
            (ty, Some(step))
        } else {
            self.iteration_callback(callee, "Enum.reduce/3", 2)?;
            (initial.ty, None)
        };
        self.finish_enumerable_reduction(&mut projected, ReductionResult::Done(ty))?;
        let transforms = projected
            .completions
            .last()
            .is_some_and(|completion| completion.result.is_some());
        let body = projected.traverse(self.shapes.atom("nil"), domain, step);
        let body = local(
            "result",
            if transforms { body.ty } else { ty },
            ExprKind::ForReduce {
                source: Box::new(reference(0, "input", source.ty)),
                initial: Box::new(reference(1, "initial", initial.ty)),
                body: Box::new(body),
                accumulator: transforms.then_some(ty),
            },
        );
        let body = if transforms {
            // The caller extracts element 1 after the delegate has returned
            // and run its cleanup. It can differ from the loop state.
            let index = local("result_index", Type::Integer, ExprKind::Integer(1));
            let (ty, kind) = self.lower_adapter(Adapter::TupleElement, vec![body, index], span)?;
            self.record_capability("enumerable-result-transform", "Enum.reduce/3");
            local("output", ty, kind)
        } else {
            body
        };
        Ok(self.case_expression(
            Vec::from(args),
            vec![CaseClause {
                checks: Vec::new(),
                bindings: Vec::new(),
                guards: Vec::new(),
                body,
            }],
            true,
            MatchFailure::Unreachable,
        ))
    }

    fn source_enumerable_reducer(&self, ty: Type) -> Option<FunctionId> {
        let Some(Shape::Struct { module, .. }) = self.shapes.get(ty) else {
            return None;
        };
        if module == "Elixir.Range" {
            return None;
        }
        let module = module.strip_prefix("Elixir.").unwrap_or(module);
        let protocol = format!("Enumerable.{module}");
        self.definitions
            .iter()
            .find(|(id, function)| id.module == protocol && function.enumerable_reduce_wrapper)
            .map(|(id, _)| id.clone())
    }

    fn source_reduction(
        &mut self,
        wrapper: FunctionId,
        args: [TypedExpr; 3],
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let result_id = format!("{}.reduce.result", args[0].id);
        self.record_capability(
            "source-enumerable-reduce",
            &format!("{}.reduce/3", wrapper.module),
        );
        let (ty, kind) = self.lower_call(wrapper, None, Vec::from(args), span)?;
        let result = TypedExpr {
            id: result_id.clone(),
            span: span.clone(),
            ty,
            kind,
        };
        let index = TypedExpr {
            id: format!("{result_id}.index"),
            span: span.clone(),
            ty: Type::Integer,
            kind: ExprKind::Integer(1),
        };
        self.lower_adapter(Adapter::TupleElement, vec![result, index], span)
    }

    fn iteration_source(
        &mut self,
        source: &TypedExpr,
        reference: TypedExpr,
        consumer: ReductionConsumer,
    ) -> Result<(IterationSource, ForDomain, Option<Type>), Diagnostic> {
        let projected = self.delegated_enumerable(reference, consumer)?;
        let domain_source = if source.ty.canonical_key() == projected.source.ty.canonical_key() {
            source
        } else {
            &projected.source
        };
        let (domain, element) = self.generator_domain(domain_source)?;
        Ok((projected, domain, element))
    }

    pub(in crate::analysis) fn take_enumerable(
        &mut self,
        source: TypedExpr,
        bound: TypedExpr,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let amount = match bound.kind {
            ExprKind::Integer(amount) => amount,
            _ => {
                return Err(self.reject(
                    "EXN-UNSUPPORTED",
                    "native Enum.take/2 on a struct requires an integer literal fitting in 64 bits",
                    &bound.span,
                ));
            }
        };
        let local = |label, ty, kind| TypedExpr {
            id: format!("{}.take.{label}", source.id),
            span: span.clone(),
            ty,
            kind,
        };
        let reference = || {
            local(
                "source",
                source.ty,
                ExprKind::CaseValue {
                    subject: 0,
                    steps: Vec::new(),
                },
            )
        };
        let body = if amount < 0 {
            self.take_declared_slice(reference(), amount, span)?
        } else if amount == 0 {
            local(
                "empty",
                self.shapes.list(None),
                ExprKind::List {
                    items: Vec::new(),
                    tail: None,
                },
            )
        } else {
            let (mut projected, domain, element) =
                self.iteration_source(&source, reference(), ReductionConsumer::EnumTake)?;
            let step = element.map(|element| {
                let item = local(
                    "item",
                    element,
                    ExprKind::ForItem {
                        bit_frame: false,
                        preserve: false,
                    },
                );
                local("yield", Type::ATOM, ExprKind::ForTakeItem(Box::new(item)))
            });
            let items = self.shapes.list(element);
            self.finish_enumerable_reduction(&mut projected, ReductionResult::Take(items))?;
            local(
                "output",
                items,
                ExprKind::ForTake {
                    body: Box::new(projected.traverse(self.shapes.atom("nil"), domain, step)),
                    amount,
                    element,
                },
            )
        };
        let clause = CaseClause {
            checks: Vec::new(),
            bindings: Vec::new(),
            guards: Vec::new(),
            body,
        };
        Ok(self.case_expression(
            vec![source, bound],
            vec![clause],
            true,
            MatchFailure::Unreachable,
        ))
    }

    fn take_declared_slice(
        &mut self,
        source: TypedExpr,
        amount: i64,
        span: &Span,
    ) -> Result<TypedExpr, Diagnostic> {
        let Some(Shape::Struct { module, .. }) = self.shapes.get(source.ty) else {
            unreachable!("declared slice requires a struct");
        };
        let module = module.strip_prefix("Elixir.").unwrap_or(module);
        let implementation = FunctionId::new(&format!("Enumerable.{module}"), "slice", 1);
        if !self.definitions.contains_key(&implementation) {
            return Err(self.reject(
                "EXN-PROTOCOL",
                format!("negative Enum.take/2 requires a native {implementation}"),
                &source.span,
            ));
        }
        let id = format!("{}.slice", source.id);
        let local = |label, ty, kind| TypedExpr {
            id: format!("{id}.{label}"),
            span: span.clone(),
            ty,
            kind,
        };
        // Keep the already evaluated enumerable in the first subject.
        let source_reference = || {
            local(
                "source",
                source.ty,
                ExprKind::CaseValue {
                    subject: 0,
                    steps: Vec::new(),
                },
            )
        };
        let adapter = self.resolve_call(&implementation, true, &source.span)?;
        let (ty, kind) = self.lower_call(
            implementation.clone(),
            adapter,
            vec![source_reference()],
            span,
        )?;
        let ExprKind::Call(target, _) = &kind else {
            unreachable!("declared slice is a source call");
        };
        let Some(size) = self
            .lowered
            .get(target)
            .and_then(|function| declared_slice_size(&function.body, &self.shapes))
        else {
            return Err(self.reject(
                "EXN-PROTOCOL",
                format!(
                    "{implementation} must return {{:ok, size, callback}} with one nonnegative literal size or a typed proper list length"
                ),
                span,
            ));
        };
        let descriptor = local("descriptor", ty, kind);
        let reference = || {
            local(
                "result",
                descriptor.ty,
                ExprKind::CaseValue {
                    subject: 1,
                    steps: Vec::new(),
                },
            )
        };
        let integer = |label, value| local(label, Type::Integer, ExprKind::Integer(value));
        let (ty, kind) = self.lower_adapter(
            Adapter::TupleElement,
            vec![reference(), integer("callback_field", 2)],
            span,
        )?;
        let callback = local("callback", ty, kind);
        let callable = self.callable(self.shapes.alternatives(&callback.ty)[0], &callback.span)?;
        let arity = callable.target.arity - callable.captures.len();
        if !matches!(arity, 1 | 3) {
            return Err(self.reject(
                "EXN-CALL",
                format!("{implementation} requires a function of arity 1 or 3"),
                &callback.span,
            ));
        }
        self.iteration_callback(&callback, &implementation.to_string(), arity)?;
        // Callback dispatch can introduce another case. A local binding keeps
        // the original source accessible after that case shadows its subjects.
        let source_binding = u32::MAX;
        let mut bindings = Vec::new();
        let body = if size == DeclaredSliceSize::ListLength {
            if arity != 3 {
                return Err(self.reject(
                    "EXN-CALL",
                    format!(
                        "{implementation} with a runtime list length requires a function of arity 3"
                    ),
                    &callback.span,
                ));
            }
            let (ty, kind) = self.lower_adapter(
                Adapter::TupleElement,
                vec![reference(), integer("size_field", 1)],
                span,
            )?;
            let size = local("size", ty, kind);
            let (body, arguments) =
                self.runtime_slice_body(size, callback, amount, &implementation)?;
            bindings = arguments;
            body
        } else if size == DeclaredSliceSize::Literal(0) {
            local(
                "empty",
                self.shapes.list(None),
                ExprKind::List {
                    items: Vec::new(),
                    tail: None,
                },
            )
        } else {
            let DeclaredSliceSize::Literal(size) = size else {
                unreachable!("runtime sizes were lowered separately");
            };
            // The proven size is nonnegative and amount is negative, so this
            // sum is exact even for the minimum signed amount.
            let start = (size + amount).max(0);
            let args = if arity == 1 {
                bindings.push((source_binding, source_reference()));
                vec![local(
                    "callback_source",
                    source.ty,
                    ExprKind::Variable(source_binding),
                )]
            } else {
                vec![
                    integer("start", start),
                    integer("amount", size - start),
                    integer("step", 1),
                ]
            };
            let (ty, kind) = self.invoke_values(&id, span, callback, args)?;
            if !self.shapes.is_list_domain(ty) {
                return Err(self.reject(
                    "EXN-PROTOCOL",
                    format!("{implementation} callback must return a typed proper list"),
                    span,
                ));
            }
            let result = local("output", ty, kind);
            if arity == 1 && start > 0 {
                let (ty, kind) = self.lower_adapter(
                    Adapter::ListSequence(ListOperation::DropExact(start as u64)),
                    vec![result],
                    span,
                )?;
                local("suffix", ty, kind)
            } else {
                result
            }
        };
        self.record_capability("enumerable-slice", &implementation.to_string());
        let clause = CaseClause {
            checks: Vec::new(),
            bindings,
            guards: Vec::new(),
            body,
        };
        let (ty, kind) = self.case_expression(
            vec![source, descriptor],
            vec![clause],
            true,
            MatchFailure::Unreachable,
        );
        Ok(local("take", ty, kind))
    }

    fn runtime_slice_body(
        &mut self,
        size: TypedExpr,
        callback: TypedExpr,
        amount: i64,
        implementation: &FunctionId,
    ) -> Result<(TypedExpr, Vec<(u32, TypedExpr)>), Diagnostic> {
        let id = size.id.clone();
        let span = size.span.clone();
        let local = |label, ty, kind| TypedExpr {
            id: format!("{id}.{label}"),
            span: span.clone(),
            ty,
            kind,
        };
        let integer = |label, value| local(label, Type::Integer, ExprKind::Integer(value));
        let size_binding = u32::MAX - 1;
        let count_binding = u32::MAX - 2;
        let size_ref = || local("size_ref", Type::Integer, ExprKind::Variable(size_binding));
        let count_ref = || {
            local(
                "count_ref",
                Type::Integer,
                ExprKind::Variable(count_binding),
            )
        };
        // The list length fits a signed machine integer. The minimum request
        // takes the whole list without negating i64::MIN.
        let count = if amount == i64::MIN {
            size_ref()
        } else {
            local(
                "count",
                Type::Integer,
                ExprKind::Extremum(
                    Comparison::LessEqual,
                    Box::new(size_ref()),
                    Box::new(integer("requested", -amount)),
                ),
            )
        };
        let start = local(
            "start",
            Type::Integer,
            ExprKind::IntegerBinary(
                BinaryOp::Subtract,
                Box::new(size_ref()),
                Box::new(count_ref()),
            ),
        );
        let (ty, kind) = self.invoke_values(
            &id,
            &span,
            callback,
            vec![start, count_ref(), integer("step", 1)],
        )?;
        if !self.shapes.is_list_domain(ty) {
            return Err(self.reject(
                "EXN-PROTOCOL",
                format!("{implementation} callback must return a typed proper list"),
                &span,
            ));
        }
        let result = local("output", ty, kind);
        let empty = local(
            "empty",
            self.shapes.list(None),
            ExprKind::List {
                items: Vec::new(),
                tail: None,
            },
        );
        let zero = local(
            "zero",
            Type::ATOM,
            ExprKind::Compare(
                Comparison::ExactEqual,
                Box::new(size_ref()),
                Box::new(integer("zero_value", 0)),
            ),
        );
        let otherwise = local(
            "otherwise",
            self.shapes.atom("true"),
            ExprKind::Atom("true".into()),
        );
        let body = local(
            "select",
            self.shapes.union([empty.ty, result.ty]),
            ExprKind::Cond(vec![(zero, empty), (otherwise, result)]),
        );
        // A case binding's operands use its outer scope. Bind the computed
        // count in a nested case after the enclosing case has bound the size.
        let count_subject = local(
            "count_subject",
            Type::Integer,
            ExprKind::CaseValue {
                subject: 0,
                steps: Vec::new(),
            },
        );
        let clause = CaseClause {
            checks: Vec::new(),
            bindings: vec![(count_binding, count_subject)],
            guards: Vec::new(),
            body,
        };
        let (ty, kind) =
            self.case_expression(vec![count], vec![clause], true, MatchFailure::Unreachable);
        self.record_capability("enumerable-runtime-slice", &implementation.to_string());
        Ok((local("bounds", ty, kind), vec![(size_binding, size)]))
    }

    fn iteration_callback(
        &self,
        callee: &TypedExpr,
        function: &str,
        arity: usize,
    ) -> Result<(), Diagnostic> {
        for ty in self.shapes.alternatives(&callee.ty) {
            let callable = self.callable(*ty, &callee.span)?;
            if callable.target.arity - callable.captures.len() != arity {
                return Err(self.reject(
                    "EXN-CALL",
                    format!("{function} requires a function of arity {arity}"),
                    &callee.span,
                ));
            }
        }
        Ok(())
    }

    pub(in crate::analysis) fn comprehension(
        &mut self,
        steps: &[ForStep],
        result: &ForResult,
        source_reducer: Option<&Expr>,
        caller: &FunctionId,
        scope: &[(u32, Type)],
    ) -> Result<(Type, ExprKind), Diagnostic> {
        match result {
            ForResult::Collect { body, into, unique } => {
                let mut outer_source = None;
                if let Some(reducer) = source_reducer
                    && let [ForStep::Generator { value, .. }] = steps
                {
                    let source = self.expression(value, caller, scope)?;
                    if let Some(wrapper) = self.source_enumerable_reducer(source.ty) {
                        let callback = self.expression(reducer, caller, scope)?;
                        let id = format!("{}.for", source.id);
                        let seed = TypedExpr {
                            id: format!("{id}.initial"),
                            span: value.span.clone(),
                            ty: self.shapes.list(None),
                            kind: ExprKind::List {
                                items: Vec::new(),
                                tail: None,
                            },
                        };
                        let (ty, kind) =
                            self.source_reduction(wrapper, [source, seed, callback], &value.span)?;
                        self.record_capability("source-enumerable-for", "for");
                        return self.lower_adapter(
                            Adapter::ListSequence(ListOperation::Reverse),
                            vec![TypedExpr {
                                id: format!("{id}.result"),
                                span: value.span.clone(),
                                ty,
                                kind,
                            }],
                            &value.span,
                        );
                    }
                    outer_source = Some(source);
                }
                let seed = into
                    .as_ref()
                    .map(|seed| self.expression(seed, caller, scope))
                    .transpose()?;
                let (element, flow) = self.comprehension_steps(
                    steps,
                    &ForTerminal::Yield {
                        body,
                        unique: *unique,
                    },
                    caller,
                    scope,
                    outer_source,
                )?;
                if *unique {
                    self.record_capability("for-uniq", "for uniq");
                }
                if seed.as_ref().is_some_and(|seed| {
                    self.shapes
                        .alternatives(&seed.ty)
                        .iter()
                        .all(|&ty| matches!(self.shapes.get(ty), Some(Shape::Struct { .. })))
                }) {
                    return self.custom_collections(
                        body,
                        seed.expect("struct collection seed"),
                        element,
                        flow,
                        *unique,
                    );
                }
                let (ty, collection) = self.for_collection(seed.as_ref(), element, &body.span)?;
                if matches!(collection, ForCollection::List) {
                    self.record_capability("for-list", "for");
                }
                if seed.is_some() {
                    self.record_capability("for-into", "for into");
                }
                Ok((
                    ty,
                    ExprKind::ForCollect {
                        body: Box::new(flow),
                        seed: seed.map(Box::new),
                        element,
                        collection,
                        unique: *unique,
                    },
                ))
            }
            ForResult::Reduce { initial, clauses } => {
                self.record_capability("for-reduce", "for reduce");
                let Some(ForStep::Generator { value, .. }) = steps.first() else {
                    return Err(self.reject(
                        "EXN-INTERNAL",
                        "for reduce requires a leading generator",
                        &initial.span,
                    ));
                };
                let source = self.expression(value, caller, scope)?;
                let source_reference = TypedExpr {
                    id: format!("{}.source", source.id),
                    span: source.span.clone(),
                    ty: source.ty,
                    kind: ExprKind::ForSource {
                        plain_map: self.source_is_plain_map(&source),
                    },
                };
                let seed = self.expression(initial, caller, scope)?;
                let (accumulator, body) = self.comprehension_steps(
                    steps,
                    &ForTerminal::Reduce {
                        origin: initial,
                        ty: seed.ty,
                        clauses,
                    },
                    caller,
                    scope,
                    Some(source_reference),
                )?;
                let accumulator = accumulator.unwrap_or(seed.ty);
                if !self.shapes.same_repr(accumulator, seed.ty) {
                    self.record_capability("for-reduce-layouts", "for reduce accumulator layouts");
                }
                Ok((
                    accumulator,
                    ExprKind::ForReduce {
                        source: Box::new(source),
                        initial: Box::new(seed),
                        body: Box::new(body),
                        accumulator: None,
                    },
                ))
            }
        }
    }

    fn custom_collections(
        &mut self,
        origin: &Expr,
        seed: TypedExpr,
        element: Option<Type>,
        body: TypedExpr,
        unique: bool,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let body = Rc::new(body);
        let Some(Shape::Union(members)) = self.shapes.get(seed.ty) else {
            return self.custom_collection(origin, seed, element, body, unique);
        };
        let members = members.clone();
        let mut clauses = Vec::with_capacity(members.len());
        // Each arm keeps its setup pair and accumulator together throughout
        // traversal, finalization, and failure.
        for (member, ty) in members.into_iter().enumerate() {
            let projected = |ty, steps, suffix| TypedExpr {
                id: format!("{}.collector.{member}.{suffix}", seed.id),
                span: seed.span.clone(),
                ty,
                kind: ExprKind::CaseValue { subject: 0, steps },
            };
            let (ty, kind) = self.custom_collection(
                origin,
                projected(ty, vec![MatchStep::Variant(member)], "seed"),
                element,
                Rc::clone(&body),
                unique,
            )?;
            clauses.push(CaseClause {
                checks: vec![MatchCheck::Variant {
                    value: projected(seed.ty, Vec::new(), "subject"),
                    member,
                    id: member,
                }],
                bindings: Vec::new(),
                guards: Vec::new(),
                body: TypedExpr {
                    id: format!("{}.collector.{member}.result", origin.id),
                    span: origin.span.clone(),
                    ty,
                    kind,
                },
            });
        }
        Ok(self.case_expression(vec![seed], clauses, true, MatchFailure::Unreachable))
    }

    fn custom_collection(
        &mut self,
        origin: &Expr,
        seed: TypedExpr,
        element: Option<Type>,
        body: Rc<TypedExpr>,
        unique: bool,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let local = |suffix: &str, ty, kind| TypedExpr {
            id: format!("{}.collector.{suffix}", origin.id),
            span: origin.span.clone(),
            ty,
            kind,
        };
        let (implementation, (ty, kind)) = self.collectable_into(seed, &origin.span)?;
        let into = local("into", ty, kind);
        let Some(fields) = tuple_pair_layouts(&self.shapes, into.ty) else {
            return Err(self.reject(
                "EXN-PROTOCOL",
                "Collectable.into/1 must return an accumulator and a function",
                &origin.span,
            ));
        };
        let initial = self
            .shapes
            .union(fields.iter().map(|(initial, _)| *initial));
        let callback = self
            .shapes
            .union(fields.iter().map(|(_, callback)| *callback));
        let action = |analyzer: &mut Self, label: &str, accumulator, state, command| {
            let callee = local(
                label,
                callback,
                ExprKind::CollectorValue(CollectorValue::Callback),
            );
            let state = local("state", accumulator, state);
            let (ty, kind) =
                analyzer.invoke_values(&origin.id, &origin.span, callee, vec![state, command])?;
            Ok::<_, Diagnostic>(local(label, ty, kind))
        };
        let atom = |value: &str, ty| local(value, ty, ExprKind::Atom(value.to_owned()));
        let (accumulator, append) = if let Some(element) = element {
            let command_type = self.shapes.tuple(vec![Type::ATOM, element]);
            let (accumulator, append) = self.stable_accumulator(
                initial,
                &origin.span,
                "custom collector",
                |analyzer, accumulator| {
                    let item = local(
                        "item",
                        element,
                        ExprKind::CollectorValue(CollectorValue::Item),
                    );
                    let command = local(
                        "continue",
                        command_type,
                        ExprKind::Tuple(vec![atom("cont", analyzer.shapes.atom("cont")), item]),
                    );
                    action(
                        analyzer,
                        "append",
                        accumulator,
                        ExprKind::ForAccumulator,
                        command,
                    )
                },
            )?;
            (accumulator, Some((element, Box::new(append))))
        } else {
            (initial, None)
        };
        let done_tag = self.shapes.atom("done");
        let halt_tag = self.shapes.atom("halt");
        let done = action(
            self,
            "done",
            accumulator,
            ExprKind::ForAccumulator,
            atom("done", done_tag),
        )?;
        let halt = action(
            self,
            "halt",
            initial,
            ExprKind::CollectorValue(CollectorValue::Initial),
            atom("halt", halt_tag),
        )?;
        self.record_capability("for-into", "for into");
        self.record_capability("custom-collectable", &implementation.to_string());
        if !self.shapes.same_repr(accumulator, initial) {
            self.record_capability("custom-collector-layouts", &implementation.to_string());
        }
        Ok((
            done.ty,
            ExprKind::ForCustomCollect {
                body,
                unique,
                collector: CustomCollector {
                    into: Box::new(into),
                    initial,
                    callback,
                    accumulator,
                    append,
                    done: Box::new(done),
                    halt: Box::new(halt),
                },
            },
        ))
    }

    fn for_collection(
        &mut self,
        seed: Option<&TypedExpr>,
        element: Option<Type>,
        body_span: &crate::diagnostic::Span,
    ) -> Result<(Type, ForCollection), Diagnostic> {
        let Some(seed) = seed else {
            return Ok((self.shapes.list(element), ForCollection::List));
        };
        if self.shapes.is_empty_list(seed.ty) {
            return Ok((self.shapes.list(element), ForCollection::List));
        }
        if self
            .shapes
            .alternatives(&seed.ty)
            .iter()
            .all(|ty| ty.is_bit_sequence())
        {
            return match element {
                None => Ok((seed.ty, ForCollection::Seed)),
                Some(Type::Binary) if seed.ty.is_binary() => {
                    self.record_capability("for-binary-collection", "binary collector");
                    Ok((seed.ty, ForCollection::Binary))
                }
                Some(element)
                    if self
                        .shapes
                        .alternatives(&element)
                        .iter()
                        .all(|ty| ty.is_bit_sequence()) =>
                {
                    self.record_capability("bit-writer", "bitstring collector");
                    Ok((
                        self.shapes.union([Type::Binary, Type::Bitstring]),
                        ForCollection::Bits,
                    ))
                }
                _ => Err(self.reject(
                    "EXN-TYPE-UNRESOLVED",
                    "bitstring collector requires a bitstring result",
                    body_span,
                )),
            };
        }
        if let Some(Shape::Map(seed_entry, _)) = self.shapes.get(seed.ty) {
            let Some(element) = element else {
                return Ok((seed.ty, ForCollection::Seed));
            };
            return self.map_collection(*seed_entry, element, body_span);
        }
        Err(self.reject(
            "EXN-TYPE-UNRESOLVED",
            "comprehension collector requires an empty list, binary, or typed map",
            &seed.span,
        ))
    }

    pub(in crate::analysis) fn map_from_list(
        &mut self,
        list: TypedExpr,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let Some((domain, element)) = self.list_domain(list.ty) else {
            return Err(self.reject(
                "EXN-TYPE",
                "maps.from_list/1 requires a proper list",
                &list.span,
            ));
        };
        let span = list.span.clone();
        let id = list.id.clone();
        let local = |suffix: &str, ty, kind| TypedExpr {
            id: format!("{id}.{suffix}"),
            span: span.clone(),
            ty,
            kind,
        };
        let Some(element) = element else {
            let ty = self.shapes.map(None);
            let empty = local("empty-map", ty, ExprKind::Map(Vec::new()));
            return Ok((ty, ExprKind::Block(vec![list, empty])));
        };
        let (ty, collection) = self.map_collection(None, element, &span)?;
        let item = local(
            "pair",
            element,
            ExprKind::ForItem {
                bit_frame: false,
                preserve: false,
            },
        );
        let body = local(
            "yield",
            Type::ATOM,
            ExprKind::ForYield {
                value: Box::new(item),
                unique: false,
            },
        );
        let body = local(
            "map-pairs",
            Type::ATOM,
            ExprKind::ForLoop {
                source: Box::new(list),
                domain: ForDomain::List(domain),
                body: Box::new(body),
            },
        );
        self.record_capability("for-list", "maps.from_list/1");
        Ok((
            ty,
            ExprKind::ForCollect {
                body: Box::new(body),
                seed: None,
                element: Some(element),
                collection,
                unique: false,
            },
        ))
    }

    fn map_collection(
        &mut self,
        seed_entry: Option<(Type, Type)>,
        element: Type,
        span: &Span,
    ) -> Result<(Type, ForCollection), Diagnostic> {
        let item_entry = match self.shapes.get(element) {
            Some(Shape::Tuple(fields)) => match fields.as_slice() {
                [key, value] if self.shapes.is_map_key(*key) => Some((*key, *value)),
                _ => None,
            },
            _ => None,
        };
        let Some((item_key, item_value)) = item_entry else {
            return Err(self.reject(
                "EXN-TYPE-UNRESOLVED",
                "map collector requires a key-value pair with a scalar or fixed-layout tuple key",
                span,
            ));
        };
        let (key, value) = match seed_entry {
            Some((key, value)) => (
                self.shapes.union([key, item_key]),
                self.shapes.union([value, item_value]),
            ),
            None => (item_key, item_value),
        };
        Ok((
            self.shapes.map(Some((key, value))),
            ForCollection::Map {
                key,
                value,
                seed_entry,
                item_entry: (item_key, item_value),
            },
        ))
    }

    fn comprehension_steps(
        &mut self,
        steps: &[ForStep],
        result: &ForTerminal<'_>,
        caller: &FunctionId,
        scope: &[(u32, Type)],
        outer_source: Option<TypedExpr>,
    ) -> Result<(Option<Type>, TypedExpr), Diagnostic> {
        let Some((step, remaining)) = steps.split_first() else {
            return match result {
                ForTerminal::Yield { body, unique } => {
                    let value = self.expression(body, caller, scope)?;
                    if *unique && !self.shapes.has_exact_hash(value.ty) {
                        return Err(self.reject(
                            "EXN-TYPE-UNRESOLVED",
                            "for uniq requires a result with native exact hashing",
                            &value.span,
                        ));
                    }
                    Ok((
                        Some(value.ty),
                        flow(
                            body,
                            ExprKind::ForYield {
                                value: Box::new(value),
                                unique: *unique,
                            },
                        ),
                    ))
                }
                ForTerminal::Reduce {
                    origin,
                    ty,
                    clauses,
                } => {
                    let (layout, body) = self.reduce_step(origin, *ty, clauses, caller, scope)?;
                    Ok((Some(layout), body))
                }
            };
        };
        match step {
            ForStep::Filter {
                check_truth,
                value:
                    assignment @ Expr {
                        node: Node::Assignment { pattern, value },
                        ..
                    },
            } => {
                self.record_capability("pattern-assignment", "comprehension filter");
                let value = self.expression(value, caller, scope)?;
                let subject = Subject {
                    index: 0,
                    ty: value.ty,
                    steps: Vec::new(),
                };
                let mut plan = PatternPlan::default();
                let mut clauses = Vec::new();
                let mut element = None;
                let mut exhaustive = false;
                if self.pattern(
                    pattern,
                    &subject,
                    &mut plan,
                    PatternScope {
                        caller,
                        outer: scope,
                    },
                )? {
                    let scope = plan.scope(scope);
                    let (output, body) =
                        self.comprehension_steps(remaining, result, caller, &scope, None)?;
                    element = output;
                    exhaustive = plan.checks.is_empty();
                    let filtered = if *check_truth {
                        let condition = subject.expression(&assignment.id, &assignment.span);
                        flow(
                            assignment,
                            ExprKind::ForFilter {
                                condition: Box::new(condition),
                                body: Box::new(body),
                            },
                        )
                    } else {
                        body
                    };
                    clauses.push(plan.clause(Vec::new(), filtered));
                }
                let (_, matched) = self.case_expression(
                    vec![value],
                    clauses,
                    exhaustive,
                    MatchFailure::Assignment(None),
                );
                Ok((element, flow(assignment, matched)))
            }
            ForStep::Filter { value, check_truth } => {
                let condition = self.expression(value, caller, scope)?;
                let (element, body) =
                    self.comprehension_steps(remaining, result, caller, scope, None)?;
                let kind = if *check_truth {
                    ExprKind::ForFilter {
                        condition: Box::new(condition),
                        body: Box::new(body),
                    }
                } else {
                    ExprKind::Block(vec![condition, body])
                };
                Ok((element, flow(value, kind)))
            }
            ForStep::Generator {
                binary,
                pattern,
                guards,
                value,
            } => {
                let initial = match (result, outer_source.as_ref()) {
                    (ForTerminal::Reduce { ty, .. }, Some(_)) => Some(*ty),
                    _ => None,
                };
                let source = match outer_source {
                    Some(source) => source,
                    None => self.expression(value, caller, scope)?,
                };
                let mut source = if *binary {
                    IterationSource::direct(source)
                } else {
                    let consumer = if initial.is_some() {
                        ReductionConsumer::ForReduce
                    } else {
                        ReductionConsumer::Ordinary
                    };
                    self.delegated_enumerable(source, consumer)?
                };
                let (domain, element) = if *binary {
                    self.bit_generator(&source.source, pattern, caller, scope)?
                } else {
                    self.generator_domain(&source.source)?
                };
                let Some(ty) = element else {
                    if let Some(initial) = initial {
                        self.finish_enumerable_reduction(
                            &mut source,
                            ReductionResult::Done(initial),
                        )?;
                    }
                    return Ok((None, source.traverse(self.shapes.atom("nil"), domain, None)));
                };
                let subject = Subject {
                    index: 0,
                    ty,
                    steps: Vec::new(),
                };
                let mut plan = PatternPlan::default();
                if !self.pattern(
                    pattern,
                    &subject,
                    &mut plan,
                    PatternScope {
                        caller,
                        outer: scope,
                    },
                )? || !self.refine_guard(guards, &mut plan)
                {
                    if let Some(initial) = initial {
                        self.finish_enumerable_reduction(
                            &mut source,
                            ReductionResult::Done(initial),
                        )?;
                    }
                    return Ok((None, source.traverse(self.shapes.atom("nil"), domain, None)));
                }
                let scope = plan.scope(scope);
                let guards = self.collection_items(guards, caller, &scope)?;
                let exhaustive = plan.checks.is_empty() && guards.is_empty();
                let (element, body) =
                    self.comprehension_steps(remaining, result, caller, &scope, None)?;
                let item = TypedExpr {
                    id: format!("{}.item", value.id),
                    span: value.span.clone(),
                    ty,
                    kind: ExprKind::ForItem {
                        bit_frame: *binary,
                        preserve: false,
                    },
                };
                let (_, matched) = self.case_expression(
                    vec![item],
                    vec![plan.clause(guards, body)],
                    exhaustive,
                    MatchFailure::Comprehension,
                );
                if let Some(accumulator) = initial.map(|initial| element.unwrap_or(initial)) {
                    self.finish_enumerable_reduction(
                        &mut source,
                        ReductionResult::Done(accumulator),
                    )?;
                }
                Ok((
                    element,
                    source.traverse(self.shapes.atom("nil"), domain, Some(flow(value, matched))),
                ))
            }
        }
    }

    fn reduce_step(
        &mut self,
        origin: &Expr,
        initial: Type,
        clauses: &[Clause],
        caller: &FunctionId,
        scope: &[(u32, Type)],
    ) -> Result<(Type, TypedExpr), Diagnostic> {
        let (ty, value) =
            self.stable_accumulator(initial, &origin.span, "for reduce", |analyzer, ty| {
                let accumulator = TypedExpr {
                    id: origin.id.clone(),
                    span: origin.span.clone(),
                    ty,
                    kind: ExprKind::ForAccumulator,
                };
                let (ty, kind) = analyzer.match_clauses(
                    vec![accumulator],
                    clauses,
                    caller,
                    scope,
                    MatchFailure::Case,
                )?;
                Ok(TypedExpr {
                    id: origin.id.clone(),
                    span: origin.span.clone(),
                    ty,
                    kind,
                })
            })?;
        Ok((
            ty,
            flow(
                origin,
                ExprKind::ForUpdate {
                    value: Box::new(value),
                    destination: ty,
                },
            ),
        ))
    }

    fn stable_accumulator(
        &mut self,
        initial: Type,
        span: &Span,
        operation: &str,
        mut step: impl FnMut(&mut Self, Type) -> Result<TypedExpr, Diagnostic>,
    ) -> Result<(Type, TypedExpr), Diagnostic> {
        self.stable_state(initial, span, operation, |analyzer, state| {
            let value = step(analyzer, state)?;
            let next = (!value.diverges()).then_some(value.ty);
            Ok((value, next))
        })
    }

    fn stable_state(
        &mut self,
        initial: Type,
        span: &Span,
        operation: &str,
        mut step: impl FnMut(&mut Self, Type) -> Result<(TypedExpr, Option<Type>), Diagnostic>,
    ) -> Result<(Type, TypedExpr), Diagnostic> {
        let mut ty = initial;
        // A step that nests its previous accumulator can produce a new layout on every pass.
        const MAX_LAYOUT_PASSES: usize = 16;
        for _ in 0..MAX_LAYOUT_PASSES {
            let (value, candidate) = step(self, ty)?;
            let Some(candidate) = candidate else {
                return Ok((ty, value));
            };
            let expanded = self.shapes.union([ty, candidate]);
            if expanded.canonical_key() == ty.canonical_key() {
                return Ok((ty, value));
            }
            ty = expanded;
        }
        Err(self.reject(
            "EXN-LIMIT",
            format!("{operation} accumulator layouts did not stabilize; use a fixed set of value layouts"),
            span,
        ))
    }

    fn delegated_enumerable(
        &mut self,
        source: TypedExpr,
        consumer: ReductionConsumer,
    ) -> Result<IterationSource, Diagnostic> {
        let Some(Shape::Struct { module, .. }) = self.shapes.get(source.ty) else {
            return Ok(IterationSource::direct(source));
        };
        if module == "Elixir.Range" {
            return Ok(IterationSource::direct(source));
        }
        let module = module.strip_prefix("Elixir.").unwrap_or(module);
        let protocol = format!("Enumerable.{module}");
        let original = FunctionId::new(&protocol, "reduce", 3);
        let delegate = self.definitions.iter().find_map(|(id, function)| {
            if id.module == protocol {
                function
                    .enumerable_source
                    .map(|domain| (id.clone(), domain, function.enumerable_completion.clone()))
            } else {
                None
            }
        });
        let Some((delegate, domain, completion)) = delegate else {
            if self.definitions.contains_key(&original) {
                return Err(self.reject(
                    "EXN-PROTOCOL",
                    format!("{original} requires a tail delegation to a native Enumerable implementation"),
                    &source.span,
                ));
            }
            return Ok(IterationSource::direct(source));
        };
        if completion
            .as_ref()
            .is_some_and(EnumerableCompletion::transforms_result)
            && !matches!(consumer, ReductionConsumer::EnumReduce)
        {
            return Err(self.reject(
                "EXN-PROTOCOL",
                format!("{original} transforms its delegated reduction result and requires Enum.reduce/3"),
                &source.span,
            ));
        }
        if completion
            .as_ref()
            .is_some_and(EnumerableCompletion::observes_result)
            && matches!(consumer, ReductionConsumer::Ordinary)
        {
            return Err(self.reject(
                "EXN-PROTOCOL",
                format!(
                    "{original} observes the native reduction result and requires Enum.reduce/3 or a leading for reduce generator"
                ),
                &source.span,
            ));
        }
        let id = format!("{}.enumerable", source.id);
        let span = source.span.clone();
        let (ty, kind) = self.lower_call(delegate, None, vec![source], &span)?;
        let prepared = TypedExpr { id, span, ty, kind };
        let mut iteration = IterationSource::direct(prepared);
        let mut remaining = completion;
        while let Some(mode) = remaining.take() {
            let mode = match mode {
                EnumerableCompletion::Scoped(nested) => {
                    remaining = Some(*nested);
                    EnumerableCompletion::Always
                }
                mode => mode,
            };
            let prepared = iteration.source;
            let invalid = |analyzer: &Self| {
                analyzer.reject(
                    "EXN-PROTOCOL",
                    format!("{original} has an incompatible completion layout"),
                    &prepared.span,
                )
            };
            let mixed = matches!(mode, EnumerableCompletion::Mixed);
            let pairs = if mixed {
                let tagged =
                    tuple_pair_layouts(&self.shapes, prepared.ty).ok_or_else(|| invalid(self))?;
                if tagged.iter().any(|(policy, _)| !policy.is_atom()) {
                    return Err(invalid(self));
                }
                self.shapes.union(tagged.into_iter().map(|(_, pair)| pair))
            } else {
                prepared.ty
            };
            let fields = tuple_pair_layouts(&self.shapes, pairs).ok_or_else(|| invalid(self))?;
            let source_ty = self.shapes.union(fields.iter().map(|(source, _)| *source));
            let callback_ty = self
                .shapes
                .union(fields.iter().map(|(_, callback)| *callback));
            let field = |index, ty| TypedExpr {
                id: format!("{}.field.{index}", prepared.id),
                span: prepared.span.clone(),
                ty,
                kind: ExprKind::EnumerableField {
                    index,
                    prepared: prepared.ty,
                },
            };
            let pair_field = |index, ty| {
                if mixed {
                    TypedExpr {
                        id: format!("{}.pair.{index}", prepared.id),
                        span: prepared.span.clone(),
                        ty,
                        kind: ExprKind::Project {
                            value: Box::new(field(1, pairs)),
                            projection: Projection::TupleElement(index),
                        },
                    }
                } else {
                    field(index, ty)
                }
            };
            let mut finish = |policy: &str| {
                let callee = pair_field(1, callback_ty);
                let id = format!("{}.complete.{policy}", prepared.id);
                let span = prepared.span.clone();
                let (ty, kind) = self.invoke_values(&id, &span, callee, Vec::new())?;
                let call = TypedExpr { id, span, ty, kind };
                Ok::<_, Diagnostic>(if mixed {
                    self.enumerable_completion(field(0, Type::ATOM), policy, call)
                } else {
                    call
                })
            };
            let success = matches!(
                mode,
                EnumerableCompletion::Success | EnumerableCompletion::Mixed
            )
            .then(|| finish("success"))
            .transpose()?;
            let cleanup = matches!(
                mode,
                EnumerableCompletion::Always | EnumerableCompletion::Mixed
            )
            .then(|| finish("always"))
            .transpose()?;
            let result_callback = mode
                .observes_result()
                .then(|| (pair_field(1, callback_ty), mode.transforms_result()));
            let mut source = pair_field(0, source_ty);
            if cleanup.is_some() {
                source = self.enumerable_acquisition(source)?;
                self.record_capability("enumerable-cleanup", &original.to_string());
            }
            self.record_capability("enumerable-completion", &original.to_string());
            iteration.source = source;
            iteration.completions.push(IterationCompletion {
                prepare: prepared,
                success,
                result_callback,
                result: None,
                cleanup,
            });
        }
        if !self.supports_enumerable_domain(iteration.source.ty, domain) {
            return Err(self.reject(
                "EXN-PROTOCOL",
                format!("{original} delegates with an incompatible source type"),
                &iteration.source.span,
            ));
        }
        self.record_capability("custom-enumerable", &original.to_string());
        Ok(iteration)
    }

    fn finish_enumerable_reduction(
        &mut self,
        iteration: &mut IterationSource,
        result: ReductionResult,
    ) -> Result<(), Diagnostic> {
        let Some(completion) = iteration.completions.last_mut() else {
            return Ok(());
        };
        let Some((callback, transforms)) = completion.result_callback.take() else {
            return Ok(());
        };
        let id = format!("{}.complete.result", callback.id);
        let span = callback.span.clone();
        let expression = |label: &str, ty, kind| TypedExpr {
            id: format!("{id}.{label}"),
            span: span.clone(),
            ty,
            kind,
        };
        let result = match result {
            ReductionResult::Done(accumulator) => {
                let done = expression(
                    "done",
                    self.shapes.atom("done"),
                    ExprKind::Atom("done".into()),
                );
                let value = expression("accumulator", accumulator, ExprKind::ForAccumulator);
                let ty = self.shapes.tuple(vec![Type::ATOM, accumulator]);
                expression("tuple", ty, ExprKind::Tuple(vec![done, value]))
            }
            ReductionResult::Take(items) => {
                let accumulator = self.shapes.tuple(vec![items, Type::Integer]);
                let ty = self.shapes.tuple(vec![Type::ATOM, accumulator]);
                expression("tuple", ty, ExprKind::ForTakeResult)
            }
        };
        let (ty, kind) = self.invoke_values(&id, &span, callback, vec![result])?;
        let call = TypedExpr { id, span, ty, kind };
        if transforms {
            completion.result = Some(call);
        } else {
            completion.success = Some(call);
        }
        Ok(())
    }

    fn enumerable_completion(
        &mut self,
        policy: TypedExpr,
        expected: &str,
        call: TypedExpr,
    ) -> TypedExpr {
        let span = call.span.clone();
        let id = call.id.clone();
        let subject = Subject {
            index: 0,
            ty: Type::ATOM,
            steps: Vec::new(),
        };
        let mut matching = PatternPlan::default();
        matching.exact(
            &subject,
            TypedExpr {
                id: format!("{id}.policy"),
                span: span.clone(),
                ty: self.shapes.atom(expected),
                kind: ExprKind::Atom(expected.into()),
            },
            &span,
        );
        let skipped = TypedExpr {
            id: format!("{id}.skip"),
            span: span.clone(),
            ty: self.shapes.atom("nil"),
            kind: ExprKind::Atom("nil".into()),
        };
        let (ty, kind) = self.case_expression(
            vec![policy],
            vec![
                matching.clause(Vec::new(), discard(call, skipped.ty)),
                PatternPlan::default().clause(Vec::new(), skipped),
            ],
            true,
            MatchFailure::Unreachable,
        );
        TypedExpr { id, span, ty, kind }
    }

    fn enumerable_acquisition(&mut self, source: TypedExpr) -> Result<TypedExpr, Diagnostic> {
        let acquire = |analyzer: &mut Self, value: TypedExpr| {
            if analyzer.shapes.function_arity(value.ty) == Some(0) {
                let id = format!("{}.acquire", value.id);
                let span = value.span.clone();
                let (ty, kind) = analyzer.invoke_values(&id, &span, value, Vec::new())?;
                Ok(TypedExpr { id, span, ty, kind })
            } else {
                Ok(value)
            }
        };
        let Some(Shape::Union(members)) = self.shapes.get(source.ty) else {
            return acquire(self, source);
        };
        let members = members.clone();
        let span = source.span.clone();
        let id = source.id.clone();
        let subject = Subject {
            index: 0,
            ty: source.ty,
            steps: Vec::new(),
        };
        let clauses: Result<Vec<_>, Diagnostic> = members
            .into_iter()
            .enumerate()
            .map(|(member, ty)| {
                let value = Subject {
                    index: 0,
                    ty,
                    steps: vec![MatchStep::Variant(0)],
                };
                let body = acquire(
                    self,
                    value.expression(&format!("{id}.member.{member}"), &span),
                )?;
                Ok(CaseClause {
                    checks: vec![MatchCheck::Variant {
                        value: subject.expression(&format!("{id}.variant.{member}"), &span),
                        member,
                        id: 0,
                    }],
                    bindings: Vec::new(),
                    guards: Vec::new(),
                    body,
                })
            })
            .collect();
        let (ty, kind) =
            self.case_expression(vec![source], clauses?, false, MatchFailure::Unreachable);
        Ok(TypedExpr { id, span, ty, kind })
    }

    pub(in crate::analysis) fn list_domain(
        &mut self,
        ty: Type,
    ) -> Option<(ListDomain, Option<Type>)> {
        if let Some(element) = self.shapes.list_element(ty) {
            return Some((ListDomain::Direct, element));
        }
        if !self.shapes.is_list_domain(ty) {
            return None;
        }
        let elements: Vec<_> = self
            .shapes
            .alternatives(&ty)
            .iter()
            .filter_map(|&variant| self.shapes.list_element(variant).flatten())
            .collect();
        let element = self.shapes.union(elements);
        Some((ListDomain::Union(element), Some(element)))
    }

    fn generator_domain(
        &mut self,
        source: &TypedExpr,
    ) -> Result<(ForDomain, Option<Type>), Diagnostic> {
        if let Some((list, element)) = self.list_domain(source.ty) {
            return Ok((ForDomain::List(list), element));
        }
        if let Some(Shape::Map(entries, _)) = self.shapes.get(source.ty) {
            if !self.source_is_plain_map(source) {
                return Err(self.reject(
                    "EXN-PROTOCOL",
                    "map generator may carry an atom :__struct__ tag that changes Enumerable dispatch",
                    &source.span,
                ));
            }
            let entries = *entries;
            self.record_capability("for-map", "map generator");
            let item = entries.map(|(key, value)| self.shapes.tuple(vec![key, value]));
            return Ok((ForDomain::Map, item));
        }
        if let Some([first, last, step]) = self.enumerable_range(source.ty) {
            self.record_capability("for-range", "range generator");
            return Ok((ForDomain::Range { first, last, step }, Some(Type::Integer)));
        }
        if let Some((members, element)) = self.mixed_collection(source.ty) {
            self.record_capability("for-range", "range generator");
            self.record_capability("list-or-range-enumerable", "list or range generator");
            return Ok((ForDomain::ListOrRange { members, element }, Some(element)));
        }
        Err(self.reject(
            "EXN-TYPE",
            "comprehension requires a proper list, typed map, or integer range",
            &source.span,
        ))
    }

    pub(in crate::analysis) fn supports_enumerable_domain(
        &self,
        ty: Type,
        domain: EnumerableSource,
    ) -> bool {
        match domain {
            EnumerableSource::List => self.shapes.is_list_domain(ty),
            EnumerableSource::Range => self.enumerable_range(ty).is_some(),
            EnumerableSource::ListOrRange => self.shapes.alternatives(&ty).iter().all(|&member| {
                self.shapes.list_element(member).is_some()
                    || self.enumerable_range(member).is_some()
            }),
        }
    }

    fn enumerable_range(&self, ty: Type) -> Option<[usize; 3]> {
        let Some(Shape::Struct { module, fields, .. }) = self.shapes.get(ty) else {
            return None;
        };
        if module != "Elixir.Range" {
            return None;
        }
        let [first, last, step] = ["first", "last", "step"].map(|field| {
            fields
                .iter()
                .position(|(name, ty)| name == field && ty.is_integer())
        });
        Some([first?, last?, step?])
    }

    fn mixed_collection(&mut self, ty: Type) -> Option<(Vec<(usize, CollectionArm)>, Type)> {
        let Some(Shape::Union(members)) = self.shapes.get(ty) else {
            return None;
        };
        let mut arms = Vec::new();
        let mut elements = Vec::new();
        for (index, &member) in members.iter().enumerate() {
            match self.shapes.list_element(member) {
                Some(Some(element)) => {
                    arms.push((index, CollectionArm::List(element)));
                    elements.push(element);
                }
                Some(None) => {}
                None => {
                    arms.push((index, CollectionArm::Range(self.enumerable_range(member)?)));
                    elements.push(Type::Integer);
                }
            }
        }
        Some((arms, self.shapes.union(elements)))
    }

    pub(in crate::analysis) fn source_is_plain_map(&self, source: &TypedExpr) -> bool {
        let Some(Shape::Map(entries, fields)) = self.shapes.get(source.ty) else {
            return false;
        };
        let has_atom = |ty| {
            self.shapes
                .alternatives(&ty)
                .iter()
                .any(|member| member.is_atom())
        };
        if entries.is_none_or(|(key, value)| !has_atom(key) || !has_atom(value)) {
            return true;
        }
        if fields
            .as_ref()
            .is_some_and(|fields| fields.get("__struct__").is_none_or(|&ty| !has_atom(ty)))
        {
            return true;
        }
        match &source.kind {
            ExprKind::ForSource { plain_map } => *plain_map,
            ExprKind::Map(entries) => entries.iter().all(|(key, value)| {
                !has_atom(key.ty)
                    || !has_atom(value.ty)
                    || matches!(&key.kind, ExprKind::Atom(name) if name != "__struct__")
            }),
            _ => false,
        }
    }

    fn bit_generator(
        &mut self,
        source: &TypedExpr,
        pattern: &Pattern,
        caller: &FunctionId,
        scope: &[(u32, Type)],
    ) -> Result<(ForDomain, Option<Type>), Diagnostic> {
        if !self
            .shapes
            .alternatives(&source.ty)
            .iter()
            .all(|ty| ty.is_bit_sequence())
        {
            return Err(self.reject(
                "EXN-TYPE",
                "binary generator requires a bitstring",
                &source.span,
            ));
        }
        let PatternNode::Segments { segments } = &pattern.node else {
            return Err(self.reject(
                "EXN-INTERNAL",
                "binary generator is missing its segments",
                &pattern.span,
            ));
        };
        self.record_capability("for-binary", "binary generator");
        if let Some(width) = segments.iter().try_fold(0usize, |total, segment| {
            total.checked_add(fixed_width(segment)?)
        }) {
            if width == 0 {
                return Err(self.reject(
                    "EXN-PATTERN",
                    "binary generator needs a segment that consumes input",
                    &pattern.span,
                ));
            }
            let element = if width % 8 == 0 {
                Type::Binary
            } else {
                Type::Bitstring
            };
            return Ok((ForDomain::Bits { width }, Some(element)));
        }
        let span = &pattern.span;
        let subject = Subject {
            index: 0,
            ty: Type::Bitstring,
            steps: Vec::new(),
        };
        let mut plan = PatternPlan::default();
        let mut clauses = Vec::new();
        if let Some(end) = self.bit_segments(
            segments,
            span,
            &subject,
            &mut plan,
            PatternScope {
                caller,
                outer: scope,
            },
            true,
        )? {
            plan.bindings.clear();
            let body = TypedExpr {
                id: format!("{}.frame-width", source.id),
                span: span.clone(),
                ty: Type::Integer,
                kind: ExprKind::BitOffset(end),
            };
            clauses.push(plan.clause(Vec::new(), body));
        }
        let remaining = TypedExpr {
            id: format!("{}.frame-input", source.id),
            span: span.clone(),
            ty: Type::Bitstring,
            kind: ExprKind::ForItem {
                bit_frame: true,
                preserve: false,
            },
        };
        let (_, kind) =
            self.case_expression(vec![remaining], clauses, false, MatchFailure::BinaryFrame);
        let measure = Box::new(TypedExpr {
            id: format!("{}.measure", source.id),
            span: span.clone(),
            ty: Type::Integer,
            kind,
        });
        self.record_capability("for-variable-binary", "variable-width binary generator");
        Ok((ForDomain::VariableBits { measure }, Some(Type::Bitstring)))
    }
}

fn fixed_width(segment: &BitSegment) -> Option<usize> {
    match segment {
        BitSegment::Integer {
            size: NumericBitSize::Fixed { width },
            ..
        }
        | BitSegment::Float {
            size: NumericBitSize::Fixed { width },
            ..
        } => Some(*width),
        BitSegment::LiteralBinary { hex, .. } => (hex.len() / 2).checked_mul(8),
        BitSegment::Slice {
            size:
                Some(Expr {
                    node: Node::Integer { decimal },
                    ..
                }),
            unit,
            ..
        } => decimal
            .parse::<usize>()
            .ok()
            .and_then(|size| size.checked_mul(*unit)),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DeclaredSliceSize {
    Literal(i64),
    ListLength,
}

fn declared_slice_size(expr: &TypedExpr, shapes: &Shapes) -> Option<DeclaredSliceSize> {
    match &expr.kind {
        ExprKind::Tuple(items) => {
            let [tag, size, _] = items.as_slice() else {
                return None;
            };
            match (&tag.kind, &size.kind) {
                (ExprKind::Atom(tag), ExprKind::Integer(size)) if tag == "ok" && *size >= 0 => {
                    Some(DeclaredSliceSize::Literal(*size))
                }
                (ExprKind::Atom(tag), ExprKind::ListLength { value, .. })
                    if tag == "ok" && shapes.is_list_domain(value.ty) =>
                {
                    Some(DeclaredSliceSize::ListLength)
                }
                _ => None,
            }
        }
        ExprKind::Block(items) => declared_slice_size(items.last()?, shapes),
        ExprKind::TryAfter { body, .. } => declared_slice_size(body, shapes),
        ExprKind::Case { clauses, .. } => {
            let mut sizes = clauses
                .iter()
                .filter(|clause| !clause.body.diverges())
                .map(|clause| declared_slice_size(&clause.body, shapes));
            let size = sizes.next()??;
            sizes.all(|other| other == Some(size)).then_some(size)
        }
        _ => None,
    }
}

fn tuple_pair_layouts(shapes: &Shapes, ty: Type) -> Option<Vec<(Type, Type)>> {
    shapes
        .alternatives(&ty)
        .iter()
        .map(|&member| {
            let Some(Shape::Tuple(fields)) = shapes.get(member) else {
                return None;
            };
            let [first, second] = fields.as_slice() else {
                return None;
            };
            Some((*first, *second))
        })
        .collect()
}

fn flow(origin: &Expr, kind: ExprKind) -> TypedExpr {
    TypedExpr {
        id: origin.id.clone(),
        span: origin.span.clone(),
        ty: Type::ATOM,
        kind,
    }
}

fn discard(value: TypedExpr, nil_type: Type) -> TypedExpr {
    let id = value.id.clone();
    let span = value.span.clone();
    let nil = TypedExpr {
        id: id.clone(),
        span: span.clone(),
        ty: nil_type,
        kind: ExprKind::Atom("nil".into()),
    };
    TypedExpr {
        id,
        span,
        ty: nil_type,
        kind: ExprKind::Block(vec![value, nil]),
    }
}
