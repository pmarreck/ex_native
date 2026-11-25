use super::{
    Adapter, Analyzer, CaseClause, ExprKind, FunctionId, MatchFailure, OutputChannel, Projection,
    Type, TypedExpr,
};
use crate::diagnostic::Diagnostic;
use crate::inspect_modes::{InspectBinaries, InspectCharlists, InspectModes, InspectRadix};
use crate::shapes::Shape;
use std::collections::BTreeSet;

#[derive(PartialEq, Eq)]
struct InspectionOptions {
    sorted_maps: bool,
    limit: usize,
    printable_limit: usize,
    pretty: bool,
    width: usize,
    modes: InspectModes,
}

impl Default for InspectionOptions {
    fn default() -> Self {
        Self {
            sorted_maps: false,
            limit: 200,
            printable_limit: 4096,
            pretty: false,
            width: 80,
            modes: InspectModes::default(),
        }
    }
}

impl Analyzer<'_> {
    pub(super) fn inspect_value(
        &mut self,
        value: TypedExpr,
        options: Option<&TypedExpr>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let options = self.inspect_options(options)?;
        let name = if options == InspectionOptions::default() {
            "Kernel.inspect/1"
        } else {
            "Kernel.inspect/2"
        };
        let width = (options.pretty && options.width != usize::MAX).then_some(options.width);
        self.inspect_document(value, options, name, width)
    }

    pub(super) fn inspect_to_stdout(
        &mut self,
        value: TypedExpr,
        options: Option<&TypedExpr>,
        name: &str,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let mut settings = self.inspect_options(options)?;
        let width = (settings.width != usize::MAX).then_some(settings.width);
        settings.sorted_maps |= self.ordered_map_literal(&value);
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
        let (ty, kind) = self.inspect_document(subject(), settings, name, width)?;
        let rendered = TypedExpr {
            id: format!("{}.rendered", value.id),
            span: value.span.clone(),
            ty,
            kind,
        };
        self.record_adapter(Adapter::Puts { device: false });
        self.record_capability("scalar-inspection", name);
        let print = TypedExpr {
            id: format!("{}.print", value.id),
            span: value.span.clone(),
            ty: Type::Atom,
            kind: ExprKind::Puts(Box::new(rendered), OutputChannel::Stdout),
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

    fn ordered_map_literal(&self, value: &TypedExpr) -> bool {
        let ExprKind::Map(entries) = &value.kind else {
            return false;
        };
        // OTP 28 stores up to 32 entries in a flat map. For integer and
        // binary keys its enumeration agrees with the exact term order.
        const FLAT_MAP_LIMIT: usize = 32;
        let ordered = entries.len() <= 1
            || (entries.len() <= FLAT_MAP_LIMIT
                && matches!(
                    self.shapes.get(value.ty),
                    Some(Shape::Map(Some((Type::Integer | Type::Binary, _)), _))
                ));
        ordered
            && entries.iter().all(|(key, value)| {
                let mut layouts = BTreeSet::new();
                self.shapes.inspect_layouts(key.ty, &mut layouts, false)
                    && self.shapes.inspect_layouts(value.ty, &mut layouts, false)
            })
    }

    fn inspect_document(
        &mut self,
        value: TypedExpr,
        options: InspectionOptions,
        name: &str,
        width: Option<usize>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let sorted_maps = options.sorted_maps || self.ordered_map_literal(&value);
        if let Some(Shape::Struct { module, .. }) = self.shapes.get(value.ty) {
            let module = module.strip_prefix("Elixir.").unwrap_or(module);
            let implementation = FunctionId::new(&format!("Inspect.{module}"), "inspect", 2);
            if self.definitions.contains_key(&implementation) {
                if options != InspectionOptions::default() {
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
        if options.modes.radix != InspectRadix::Decimal && layouts.contains(&Type::Integer) {
            self.record_capability("integer-formatting", name);
            self.record_capability("inspect-integer-radix", name);
        }
        let default = InspectionOptions::default();
        let default_display = options.limit == default.limit
            && options.printable_limit == default.printable_limit
            && options.modes == default.modes;
        let scalar_width_irrelevant =
            !layouts.contains(&Type::Binary) && !layouts.contains(&Type::Bitstring);
        let inspected = if default_display
            && self.shapes.is_scalar(value.ty)
            && (width.is_none() || scalar_width_irrelevant)
        {
            ExprKind::InspectScalar(Box::new(value))
        } else {
            self.record_capability("structured-inspection", name);
            if sorted_maps {
                self.record_capability("sorted-map-inspection", "Inspect options");
            }
            ExprKind::InspectValue {
                value: Box::new(value),
                sorted_maps,
                limit: options.limit,
                printable_limit: options.printable_limit,
                width,
                modes: options.modes,
            }
        };
        Ok((Type::Binary, inspected))
    }

    fn inspect_options(
        &self,
        expression: Option<&TypedExpr>,
    ) -> Result<InspectionOptions, Diagnostic> {
        let mut options = InspectionOptions::default();
        let Some(expression) = expression else {
            return Ok(options);
        };
        let unsupported = || {
            self.reject(
                "EXN-UNSUPPORTED",
                "native inspection supports literal limit, printable_limit, pretty, width, base, binaries, charlists, and sort_maps options",
                &expression.span,
            )
        };
        let ExprKind::List { items, tail: None } = &expression.kind else {
            return Err(unsupported());
        };
        for item in items {
            let (key, value) = keyword(item).ok_or_else(&unsupported)?;
            match (key, value) {
                ("base", ExprKind::Atom(value)) => {
                    options.modes.radix = match value.as_str() {
                        "decimal" => InspectRadix::Decimal,
                        "binary" => InspectRadix::Binary,
                        "octal" => InspectRadix::Octal,
                        "hex" => InspectRadix::Hex,
                        _ => return Err(unsupported()),
                    };
                }
                ("binaries", ExprKind::Atom(value)) => {
                    options.modes.binaries = match value.as_str() {
                        "infer" => InspectBinaries::Infer,
                        "as_binaries" => InspectBinaries::AsBinaries,
                        "as_strings" => InspectBinaries::AsStrings,
                        _ => return Err(unsupported()),
                    };
                }
                ("charlists", ExprKind::Atom(value)) => {
                    options.modes.charlists = match value.as_str() {
                        "infer" => InspectCharlists::Infer,
                        "as_lists" => InspectCharlists::AsLists,
                        "as_charlists" => InspectCharlists::AsCharlists,
                        _ => return Err(unsupported()),
                    };
                }
                ("limit", value) => options.limit = bound(value).ok_or_else(&unsupported)?,
                ("printable_limit", value) => {
                    options.printable_limit = bound(value).ok_or_else(&unsupported)?;
                }
                ("width", value) => options.width = bound(value).ok_or_else(&unsupported)?,
                ("pretty", ExprKind::Atom(value)) if matches!(value.as_str(), "true" | "false") => {
                    options.pretty = value == "true";
                }
                ("custom_options", ExprKind::List { items, tail: None }) => {
                    options.sorted_maps = match items.as_slice() {
                        [] => false,
                        [item] => match keyword(item) {
                            Some(("sort_maps", ExprKind::Atom(value)))
                                if matches!(value.as_str(), "true" | "false") =>
                            {
                                value == "true"
                            }
                            _ => return Err(unsupported()),
                        },
                        _ => return Err(unsupported()),
                    };
                }
                _ => return Err(unsupported()),
            }
        }
        Ok(options)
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

fn keyword(value: &TypedExpr) -> Option<(&str, &ExprKind)> {
    let ExprKind::Tuple(fields) = &value.kind else {
        return None;
    };
    let [key, value] = fields.as_slice() else {
        return None;
    };
    let ExprKind::Atom(key) = &key.kind else {
        return None;
    };
    Some((key, &value.kind))
}

fn bound(value: &ExprKind) -> Option<usize> {
    match value {
        ExprKind::Integer(value) => usize::try_from(*value).ok(),
        ExprKind::Atom(value) if value == "infinity" => Some(usize::MAX),
        _ => None,
    }
}
