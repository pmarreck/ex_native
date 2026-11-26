use super::{
    Adapter, Analyzer, CaseClause, ExprKind, FunctionId, InspectionDispatch, MatchFailure,
    OutputChannel, Projection, Target, Type, TypedExpr,
};
use crate::diagnostic::Diagnostic;
use crate::inspect_modes::{
    InspectBinaries, InspectCharlists, InspectColor, InspectModes, InspectRadix,
};
use crate::shapes::{Shape, Shapes};
use crate::wire::{Pattern, PatternNode};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

pub enum FlatInspectionDocument {
    Binary,
    Empty,
    List(Box<Self>),
    Cons(Box<Self>, Box<Self>),
    Union { id: usize, members: Vec<Self> },
}

impl FlatInspectionDocument {
    fn from_type(ty: Type, shapes: &Shapes) -> Option<Self> {
        match (ty, shapes.get(ty)) {
            (Type::Binary, _) => Some(Self::Binary),
            (Type::BinaryList, _) => Some(Self::List(Box::new(Self::Binary))),
            (_, Some(Shape::List(None))) => Some(Self::Empty),
            (_, Some(Shape::List(Some(item)) | Shape::ListPrefix { element: item, .. })) => {
                Some(Self::List(Box::new(Self::from_type(*item, shapes)?)))
            }
            (_, Some(Shape::ImproperCons { head, tail })) => Some(Self::Cons(
                Box::new(Self::from_type(*head, shapes)?),
                Box::new(Self::from_type(*tail, shapes)?),
            )),
            (_, Some(Shape::ImproperList { item, terminal })) => Some(Self::Cons(
                Box::new(Self::List(Box::new(Self::from_type(*item, shapes)?))),
                Box::new(Self::from_type(*terminal, shapes)?),
            )),
            (Type::Shape(id), Some(Shape::Union(types))) => Some(Self::Union {
                id,
                members: types
                    .iter()
                    .map(|&member| Self::from_type(member, shapes))
                    .collect::<Option<_>>()?,
            }),
            _ => None,
        }
    }
}

#[derive(Clone)]
pub(super) struct InspectionOptions {
    sorted_maps: bool,
    limit: usize,
    printable_limit: usize,
    pretty: bool,
    width: usize,
    modes: InspectModes,
    colors: BTreeMap<InspectColor, String>,
    reset_color: String,
    protocol_fields: BTreeMap<String, Rc<TypedExpr>>,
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
            colors: BTreeMap::new(),
            reset_color: "\x1b[0m".into(),
            protocol_fields: BTreeMap::new(),
        }
    }
}

impl Analyzer<'_> {
    pub(super) fn inspection_concat(
        &mut self,
        left: TypedExpr,
        right: TypedExpr,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        for argument in [&left, &right] {
            if FlatInspectionDocument::from_type(argument.ty, &self.shapes).is_none() {
                return Err(self.reject(
                    "EXN-UNSUPPORTED",
                    "native Inspect.Algebra.concat/2 supports binaries and lists of binary fragments",
                    &argument.span,
                ));
            }
        }
        // The pinned concat/2 builds a cons cell. Keep its original value
        // layout and flatten documents only when an inspector returns one.
        self.list_literal(vec![left], Some(Box::new(right)))
    }

    pub(super) fn inspect_value(
        &mut self,
        value: TypedExpr,
        options: Option<&TypedExpr>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let name = if options.is_some() {
            "Kernel.inspect/2"
        } else {
            "Kernel.inspect/1"
        };
        let options = self.inspect_options(options)?;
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
        let max_entries = match self.shapes.get(value.ty) {
            Some(Shape::Map(None, _)) => 0,
            Some(Shape::Map(Some((Type::Atom, _)), _)) => 1,
            Some(Shape::Map(Some((Type::Integer | Type::Binary, _)), _)) => FLAT_MAP_LIMIT,
            _ => return false,
        };
        entries.len() <= max_entries
            && entries.iter().all(|(key, value)| {
                let mut layouts = BTreeSet::new();
                let mut custom = |ty| self.custom_inspection(ty).is_some();
                self.shapes
                    .inspect_layouts(key.ty, &mut layouts, false, &mut custom)
                    && self
                        .shapes
                        .inspect_layouts(value.ty, &mut layouts, false, &mut custom)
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
                let result = self.custom_inspection_call(
                    implementation,
                    value,
                    &options.protocol_fields,
                    false,
                )?;
                return Ok((Type::Binary, result.kind));
            }
        }

        let mut layouts = BTreeSet::new();
        let mut custom = BTreeMap::new();
        let supported =
            self.shapes
                .inspect_layouts(value.ty, &mut layouts, sorted_maps, &mut |ty| {
                    if let Some(implementation) = self.custom_inspection(ty) {
                        custom.insert(ty, implementation);
                        true
                    } else {
                        false
                    }
                });
        if !supported {
            return Err(self.reject(
                "EXN-TYPE",
                "native Kernel.inspect/1 requires a supported value layout",
                &value.span,
            ));
        }
        let calls = custom
            .into_iter()
            .map(|(ty, implementation)| {
                self.nested_custom_document(ty, implementation, &value, &options.protocol_fields)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let custom = (!calls.is_empty()).then(|| {
            let site = self.next_inspection_site;
            self.next_inspection_site += 1;
            InspectionDispatch { site, calls }
        });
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
            && options.modes == default.modes
            && options.colors.is_empty();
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
                colors: options.colors,
                reset_color: options.reset_color,
                custom,
            }
        };
        Ok((Type::Binary, inspected))
    }

    fn custom_inspection(&self, ty: Type) -> Option<FunctionId> {
        let Shape::Struct { module, .. } = self.shapes.get(ty)? else {
            return None;
        };
        if self.target != Target::Native {
            return None;
        }
        let module = module.strip_prefix("Elixir.").unwrap_or(module);
        let implementation = FunctionId::new(&format!("Inspect.{module}"), "inspect", 2);
        self.definitions
            .contains_key(&implementation)
            .then_some(implementation)
    }

    fn nested_custom_document(
        &mut self,
        ty: Type,
        implementation: FunctionId,
        enclosing: &TypedExpr,
        fields: &BTreeMap<String, Rc<TypedExpr>>,
    ) -> Result<TypedExpr, Diagnostic> {
        let value = TypedExpr {
            id: format!("{}.inspect-input", enclosing.id),
            span: enclosing.span.clone(),
            ty,
            kind: ExprKind::CustomInspectInput,
        };
        if self.definitions[&implementation].inspect_ignores_options {
            self.custom_inspection_call(implementation, value, &BTreeMap::new(), true)
        } else {
            self.custom_inspection_call(implementation, value, fields, true)
        }
    }

    fn custom_inspection_call(
        &mut self,
        implementation: FunctionId,
        value: TypedExpr,
        fields: &BTreeMap<String, Rc<TypedExpr>>,
        nested: bool,
    ) -> Result<TypedExpr, Diagnostic> {
        let container_limit = nested && !self.definitions[&implementation].inspect_ignores_options;
        let options = self.inspect_protocol_options(&value, fields, container_limit);
        let span = value.span.clone();
        let id = format!("{}.inspect-protocol", value.id);
        let (ty, kind) =
            self.lower_call(implementation.clone(), None, vec![value, options], &span)?;
        let ExprKind::Call(target, _) = &kind else {
            unreachable!("custom inspection is a source implementation");
        };
        let unsupported = || {
            self.reject(
                "EXN-PROTOCOL",
                format!(
                    "{implementation} must return a binary or a list of binary fragments without raising"
                ),
                &span,
            )
        };
        let layout =
            FlatInspectionDocument::from_type(ty, &self.shapes).ok_or_else(&unsupported)?;
        let Some(function) = self.lowered.get(target).filter(|function| {
            self.nonraising_document(&function.body, &mut BTreeSet::from([target.clone()]))
        }) else {
            return Err(unsupported());
        };
        if nested && !self.keeps_document_item(&function.body) {
            return Err(self.reject(
                "EXN-PROTOCOL",
                format!("{implementation} may return an empty list in nested inspection"),
                &span,
            ));
        }
        self.record_capability("custom-inspect", &implementation.to_string());
        let call = TypedExpr { id, span, ty, kind };
        if matches!(layout, FlatInspectionDocument::Binary) {
            return Ok(call);
        }
        let id = format!("{}.formatted", call.id);
        let span = call.span.clone();
        let ty = Type::Binary;
        let kind = ExprKind::FlattenInspectionDocument {
            value: Box::new(call),
            layout,
        };
        Ok(TypedExpr { id, span, ty, kind })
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
                "native inspection supports literal limit, printable_limit, pretty, width, base, binaries, charlists, syntax_colors, and sort_maps options",
                &expression.span,
            )
        };
        if let ExprKind::Variable(version) = expression.kind {
            return self
                .stack
                .last()
                .and_then(|frame| frame.inspection_options.get(&version))
                .cloned()
                .ok_or_else(unsupported);
        }
        let ExprKind::List { items, tail: None } = &expression.kind else {
            return Err(unsupported());
        };
        for item in items {
            let (key, value) = keyword_value(item).ok_or_else(&unsupported)?;
            match (key, &value.kind) {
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
                ("syntax_colors", ExprKind::List { items, tail: None }) => {
                    let mut seen = BTreeSet::new();
                    options.colors.clear();
                    options
                        .reset_color
                        .clone_from(&InspectionOptions::default().reset_color);
                    for item in items {
                        let (key, value) = keyword(item).ok_or_else(&unsupported)?;
                        if seen.insert(key) {
                            if key == "reset" {
                                options.reset_color =
                                    self.ansi_fragment(value).ok_or_else(&unsupported)?;
                            } else if let Some(kind) = InspectColor::from_option(key)
                                && !matches!(value, ExprKind::Atom(word) if matches!(word.as_str(), "nil" | "false"))
                            {
                                options.colors.insert(
                                    kind,
                                    self.ansi_fragment(value).ok_or_else(&unsupported)?,
                                );
                            }
                        }
                    }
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
            let literal = copy_option_literal(value).ok_or_else(&unsupported)?;
            options
                .protocol_fields
                .insert(key.to_owned(), Rc::new(literal));
        }
        Ok(options)
    }

    pub(super) fn inspection_scope<T>(
        &mut self,
        pattern: &Pattern,
        value: &TypedExpr,
        body: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let PatternNode::Variable {
            version: Some(version),
        } = pattern.node
        else {
            return body(self);
        };
        if !matches!(
            value.kind,
            ExprKind::List { tail: None, .. } | ExprKind::Variable(_)
        ) {
            return body(self);
        }
        let Ok(settings) = self.inspect_options(Some(value)) else {
            return body(self);
        };

        let frame = self.stack.last_mut().expect("in a source function");
        let previous = frame.inspection_options.insert(version, settings);
        let result = body(self);
        let frame = self.stack.last_mut().expect("in a source function");
        match previous {
            Some(settings) => {
                frame.inspection_options.insert(version, settings);
            }
            None => {
                frame.inspection_options.remove(&version);
            }
        }
        result
    }

    fn ansi_fragment(&self, value: &ExprKind) -> Option<String> {
        match value {
            ExprKind::Atom(atom) => self.ansi_inspections.get(atom).cloned(),
            ExprKind::Binary(bytes) => String::from_utf8(bytes.clone()).ok(),
            ExprKind::Integer(number) => {
                char::from_u32(u32::try_from(*number).ok()?).map(String::from)
            }
            ExprKind::List { items, tail: None } => items
                .iter()
                .map(|item| self.ansi_fragment(&item.kind))
                .collect(),
            _ => None,
        }
    }

    fn inspect_protocol_options(
        &mut self,
        value: &TypedExpr,
        overrides: &BTreeMap<String, Rc<TypedExpr>>,
        container_limit: bool,
    ) -> TypedExpr {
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
        let values: Vec<_> = options
            .into_iter()
            .map(|(name, (ty, kind))| {
                let declared = overrides.get(name);
                // Inspect.Algebra passes its current budget to each child. An
                // infinite budget remains the original :infinity atom.
                let kind = if container_limit
                    && name == "limit"
                    && declared.is_none_or(|option| option.ty == Type::Integer)
                {
                    ExprKind::CustomInspectLimit
                } else if let Some(option) = declared {
                    return copy_option_literal(option)
                        .expect("inspection options have literal values");
                } else {
                    kind
                };
                TypedExpr {
                    id: format!("{}.options.{name}", value.id),
                    span: value.span.clone(),
                    ty,
                    kind,
                }
            })
            .collect();
        let fields = names
            .iter()
            .cloned()
            .zip(values.iter().map(|value| value.ty))
            .collect();
        let ty = self
            .shapes
            .struct_type("Elixir.Inspect.Opts".into(), fields, &names);
        TypedExpr {
            id: format!("{}.options", value.id),
            span: value.span.clone(),
            ty,
            kind: ExprKind::Struct(values.into_iter().enumerate().collect()),
        }
    }

    // Elixir formats failing Inspect implementations through Inspect.Error.
    // Admit reached documents whose construction cannot raise.
    fn nonraising_document(&self, expr: &TypedExpr, active: &mut BTreeSet<FunctionId>) -> bool {
        let defined = match &expr.kind {
            ExprKind::Call(id, _) => {
                if !active.insert(id.clone()) {
                    return false;
                }
                let proven = self
                    .lowered
                    .get(id)
                    .is_some_and(|function| self.nonraising_document(&function.body, active));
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
            | ExprKind::List { .. }
            | ExprKind::ConsVariants { .. }
            | ExprKind::FunctionRef => true,
            _ => false,
        };
        defined
            && expr
                .children()
                .all(|child| self.nonraising_document(child, active))
    }

    // Inspect.Algebra.container_doc drops a literal empty-list document.
    // The nonraising proof has already excluded cyclic calls.
    fn keeps_document_item(&self, expr: &TypedExpr) -> bool {
        if expr.ty == Type::Binary
            || matches!(
                self.shapes.get(expr.ty),
                Some(Shape::ImproperCons { .. } | Shape::ImproperList { .. })
            )
        {
            return true;
        }
        match &expr.kind {
            ExprKind::Call(id, _) => self.keeps_document_item(&self.lowered[id].body),
            ExprKind::Case { clauses, .. } => clauses
                .iter()
                .all(|clause| self.keeps_document_item(&clause.body)),
            ExprKind::Block(items) => items
                .last()
                .is_some_and(|last| self.keeps_document_item(last)),
            ExprKind::List { items, .. } | ExprKind::ConsVariants { items, .. } => {
                !items.is_empty()
            }
            _ => false,
        }
    }
}

fn keyword(value: &TypedExpr) -> Option<(&str, &ExprKind)> {
    keyword_value(value).map(|(key, value)| (key, &value.kind))
}

fn keyword_value(value: &TypedExpr) -> Option<(&str, &TypedExpr)> {
    let ExprKind::Tuple(fields) = &value.kind else {
        return None;
    };
    let [key, value] = fields.as_slice() else {
        return None;
    };
    let ExprKind::Atom(key) = &key.kind else {
        return None;
    };
    Some((key, value))
}

fn copy_option_literal(value: &TypedExpr) -> Option<TypedExpr> {
    let kind = match &value.kind {
        ExprKind::Atom(atom) => ExprKind::Atom(atom.clone()),
        ExprKind::Binary(bytes) => ExprKind::Binary(bytes.clone()),
        ExprKind::Integer(number) => ExprKind::Integer(*number),
        ExprKind::Tuple(fields) => ExprKind::Tuple(
            fields
                .iter()
                .map(copy_option_literal)
                .collect::<Option<_>>()?,
        ),
        ExprKind::List { items, tail: None } => ExprKind::List {
            items: items
                .iter()
                .map(copy_option_literal)
                .collect::<Option<_>>()?,
            tail: None,
        },
        _ => return None,
    };
    Some(TypedExpr {
        id: value.id.clone(),
        span: value.span.clone(),
        ty: value.ty,
        kind,
    })
}

fn bound(value: &ExprKind) -> Option<usize> {
    match value {
        ExprKind::Integer(value) => usize::try_from(*value).ok(),
        ExprKind::Atom(value) if value == "infinity" => Some(usize::MAX),
        _ => None,
    }
}
