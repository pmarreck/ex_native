use super::{
    Adapter, Analyzer, CaseClause, ExprKind, FunctionId, MatchFailure, Projection, Type, TypedExpr,
};
use crate::diagnostic::Diagnostic;
use crate::shapes::Shape;
use std::collections::BTreeSet;

impl Analyzer<'_> {
    pub(super) fn inspect_value(
        &mut self,
        value: TypedExpr,
        options: Option<&TypedExpr>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let sorted_maps = options
            .map(|options| self.inspect_sort_maps(options))
            .transpose()?
            .unwrap_or(false)
            || self.singleton_map(&value);
        self.inspect_document(value, sorted_maps)
    }

    pub(super) fn inspect_to_stdout(
        &mut self,
        value: TypedExpr,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        // A one-subject case already keeps a value live while rendering and
        // returning it. Both reads are projections of that one evaluation.
        let subject = || TypedExpr {
            id: format!("{}.inspected", value.id),
            span: value.span.clone(),
            ty: value.ty,
            kind: ExprKind::CaseValue {
                subject: 0,
                steps: Vec::new(),
            },
        };
        let (ty, kind) = self.inspect_document(subject(), self.singleton_map(&value))?;
        let rendered = TypedExpr {
            id: format!("{}.rendered", value.id),
            span: value.span.clone(),
            ty,
            kind,
        };
        self.record_adapter(Adapter::Puts);
        self.record_capability("scalar-inspection", "IO.inspect/1");
        let print = TypedExpr {
            id: format!("{}.print", value.id),
            span: value.span.clone(),
            ty: Type::Atom,
            kind: ExprKind::Puts(Box::new(rendered)),
        };
        let clause = CaseClause {
            checks: Vec::new(),
            bindings: Vec::new(),
            guards: Vec::new(),
            body: TypedExpr {
                id: format!("{}.io-inspect", value.id),
                span: value.span.clone(),
                ty: value.ty,
                kind: ExprKind::Block(vec![print, subject()]),
            },
        };
        Ok(self.case_expression(vec![value], vec![clause], true, MatchFailure::Unreachable))
    }

    fn singleton_map(&self, value: &TypedExpr) -> bool {
        matches!(&value.kind, ExprKind::Map(entries)
        if entries.len() <= 1 && entries.iter().all(|(key, value)| {
            let mut layouts = BTreeSet::new();
            self.shapes.inspect_layouts(key.ty, &mut layouts, false)
                && self.shapes.inspect_layouts(value.ty, &mut layouts, false)
        }))
    }

    fn inspect_document(
        &mut self,
        value: TypedExpr,
        sorted_maps: bool,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        if let Some(Shape::Struct { module, .. }) = self.shapes.get(value.ty) {
            let module = module.strip_prefix("Elixir.").unwrap_or(module);
            let implementation = FunctionId::new(&format!("Inspect.{module}"), "inspect", 2);
            if self.definitions.contains_key(&implementation) {
                if sorted_maps {
                    return Err(self.reject(
                        "EXN-PROTOCOL",
                        "custom Inspect implementations require default options",
                        &value.span,
                    ));
                }
                let options = self.inspect_defaults(&value);
                let span = value.span.clone();
                let id = format!("{}.inspect", value.id);
                let (ty, kind) =
                    self.lower_call(implementation.clone(), None, vec![value, options], &span)?;
                let result = TypedExpr { id, span, ty, kind };
                let ExprKind::Call(target, _) = &result.kind else {
                    unreachable!("custom inspection is a source implementation");
                };
                let safe = self.lowered.get(target).is_some_and(|function| {
                    self.binary_document(&function.body, &mut BTreeSet::from([target.clone()]))
                });
                if result.ty != Type::Binary || !safe {
                    return Err(self.reject(
                        "EXN-PROTOCOL",
                        format!("{implementation} must return a binary document without raising"),
                        &result.span,
                    ));
                }
                self.record_capability("custom-inspect", &implementation.to_string());
                return Ok((Type::Binary, result.kind));
            }
        }

        let name = "Kernel.inspect/1";
        let mut layouts = BTreeSet::new();
        if !self
            .shapes
            .inspect_layouts(value.ty, &mut layouts, sorted_maps)
        {
            return Err(self.reject(
                "EXN-TYPE",
                "native Kernel.inspect/1 requires a supported value layout",
                &value.span,
            ));
        }
        if layouts.contains(&Type::Float) {
            self.record_capability("float-formatting", name);
        }
        let inspected = if self.shapes.is_scalar(value.ty) {
            ExprKind::InspectScalar(Box::new(value))
        } else {
            self.record_capability("structured-inspection", name);
            if sorted_maps {
                self.record_capability("sorted-map-inspection", "Inspect options");
            }
            ExprKind::InspectValue {
                value: Box::new(value),
                sorted_maps,
            }
        };
        Ok((Type::Binary, inspected))
    }

    fn inspect_sort_maps(&self, options: &TypedExpr) -> Result<bool, Diagnostic> {
        let supported = match &options.kind {
            ExprKind::List { items, tail: None } => match items.as_slice() {
                [] => return Ok(false),
                [option] => match keyword(option, "custom_options") {
                    Some(ExprKind::List { items, tail: None }) => matches!(items.as_slice(),
                        [option] if matches!(keyword(option, "sort_maps"), Some(ExprKind::Atom(value)) if value == "true")
                    ),
                    _ => false,
                },
                _ => false,
            },
            _ => false,
        };
        if supported {
            Ok(true)
        } else {
            Err(self.reject(
                "EXN-UNSUPPORTED",
                "native Kernel.inspect/2 supports [] and literal custom_options: [sort_maps: true]",
                &options.span,
            ))
        }
    }

    fn inspect_defaults(&mut self, value: &TypedExpr) -> TypedExpr {
        let function = self
            .shapes
            .function(FunctionId::new("Inspect", "inspect", 2), true);
        let empty = self.shapes.list(None);
        let atom = |name: &str| (Type::Atom, ExprKind::Atom(name.into()));
        let integer = |value| (Type::Integer, ExprKind::Integer(value));
        let list = || {
            (
                empty,
                ExprKind::List {
                    items: Vec::new(),
                    tail: None,
                },
            )
        };
        // The pinned Inspect.Opts.new([]) layout, excluding runtime overrides
        // of the default inspection function.
        let options = [
            ("base", atom("decimal")),
            ("binaries", atom("infer")),
            ("char_lists", atom("infer")),
            ("charlists", atom("infer")),
            ("custom_options", list()),
            ("inspect_fun", (function, ExprKind::FunctionRef)),
            ("limit", integer(200)),
            ("pretty", atom("false")),
            ("printable_limit", integer(4096)),
            ("safe", atom("true")),
            ("structs", atom("true")),
            ("syntax_colors", list()),
            ("width", integer(80)),
        ];
        let names: Vec<_> = options.iter().map(|(name, _)| (*name).to_owned()).collect();
        let fields = options
            .iter()
            .map(|(name, (ty, _))| ((*name).to_owned(), *ty))
            .collect();
        let ty = self
            .shapes
            .struct_type("Elixir.Inspect.Opts".into(), fields, &names);
        let values = options
            .into_iter()
            .enumerate()
            .map(|(index, (name, (ty, kind)))| {
                (
                    index,
                    TypedExpr {
                        id: format!("{}.options.{name}", value.id),
                        span: value.span.clone(),
                        ty,
                        kind,
                    },
                )
            })
            .collect();
        TypedExpr {
            id: format!("{}.options", value.id),
            span: value.span.clone(),
            ty,
            kind: ExprKind::Struct(values),
        }
    }

    // Elixir formats failing Inspect implementations through Inspect.Error.
    // Admit reached binary documents whose construction cannot raise.
    fn binary_document(&self, expr: &TypedExpr, active: &mut BTreeSet<FunctionId>) -> bool {
        let defined = match &expr.kind {
            ExprKind::Call(id, _) => {
                if !active.insert(id.clone()) {
                    return false;
                }
                let proven = self
                    .lowered
                    .get(id)
                    .is_some_and(|function| self.binary_document(&function.body, active));
                active.remove(id);
                proven
            }
            ExprKind::Case {
                exhaustive: true, ..
            }
            | ExprKind::Project {
                projection: Projection::StructField(_),
                ..
            }
            | ExprKind::Block(_)
            | ExprKind::Tuple(_)
            | ExprKind::Compare(..)
            | ExprKind::Atom(_)
            | ExprKind::Integer(_)
            | ExprKind::Binary(_)
            | ExprKind::Variable(_)
            | ExprKind::CaseValue { .. }
            | ExprKind::Struct(_)
            | ExprKind::List { tail: None, .. }
            | ExprKind::FunctionRef => true,
            _ => false,
        };
        defined
            && expr
                .children()
                .all(|child| self.binary_document(child, active))
    }
}

fn keyword<'a>(value: &'a TypedExpr, name: &str) -> Option<&'a ExprKind> {
    let ExprKind::Tuple(fields) = &value.kind else {
        return None;
    };
    let [key, value] = fields.as_slice() else {
        return None;
    };
    matches!(&key.kind, ExprKind::Atom(key) if key == name).then_some(&value.kind)
}
