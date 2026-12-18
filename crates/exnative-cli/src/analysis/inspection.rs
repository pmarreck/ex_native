use super::{
    Adapter, Analyzer, CaseClause, ChardataMode, ExprKind, FunctionId, InspectionDispatch,
    MatchFailure, OutputChannel, Projection, Target, Type, TypedExpr,
};
use crate::diagnostic::Diagnostic;
use crate::inspect_modes::{
    DEFAULT_INSPECT_LIMIT, DEFAULT_INSPECT_PRINTABLE_LIMIT, InspectBinaries, InspectCharlists,
    InspectColor, InspectModes, InspectRadix,
};
use crate::shapes::Repr;
use crate::shapes::{Shape, Shapes};
use crate::wire::{Pattern, PatternNode};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

#[derive(PartialEq, Eq)]
pub enum InspectionDocumentLayout {
    Binary,
    Empty,
    List(Box<Self>),
    Cons(Box<Self>, Box<Self>),
    Union { id: usize, members: Vec<Self> },
    Break(u32),
    Group(Box<Self>),
    Nest(Box<Self>),
}

impl InspectionDocumentLayout {
    fn from_type(ty: Type, shapes: &Shapes) -> Option<Self> {
        match shapes.layout(ty) {
            (Repr::Binary, _) => Some(Self::Binary),
            (Repr::BinaryList, _) => Some(Self::List(Box::new(Self::Binary))),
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
            (Repr::Shape(id), Some(Shape::Union(types))) => Some(Self::Union {
                id,
                members: types
                    .iter()
                    .map(|&member| Self::from_type(member, shapes))
                    .collect::<Option<_>>()?,
            }),
            _ => None,
        }
    }

    fn contains_group(&self) -> bool {
        match self {
            Self::Group(_) => true,
            Self::Cons(head, tail) => head.contains_group() || tail.contains_group(),
            Self::Union { members, .. } => members.iter().any(Self::contains_group),
            Self::List(item) | Self::Nest(item) => item.contains_group(),
            Self::Binary | Self::Empty | Self::Break(_) => false,
        }
    }
}

fn literal_nesting(value: &TypedExpr) -> Option<u32> {
    let ExprKind::Integer(level) = value.kind else {
        return None;
    };
    u32::try_from(level).ok().filter(|&level| level < u32::MAX)
}

fn literal_nesting_mode(value: &TypedExpr) -> Option<&str> {
    let ExprKind::Atom(mode) = &value.kind else {
        return None;
    };
    matches!(mode.as_str(), "always" | "break").then_some(mode.as_str())
}

#[derive(Clone)]
pub(super) struct InspectionOptions {
    label: Option<Rc<TypedExpr>>,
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
            label: None,
            sorted_maps: false,
            limit: DEFAULT_INSPECT_LIMIT,
            printable_limit: DEFAULT_INSPECT_PRINTABLE_LIMIT,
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
            if self
                .inspection_document_layout(argument, &mut BTreeSet::new(), 0)
                .is_none_or(|layout| layout.contains_group())
            {
                return Err(self.reject(
                    "EXN-UNSUPPORTED",
                    "native Inspect.Algebra.concat/2 supports binary fragments and strict breaks",
                    &argument.span,
                ));
            }
        }
        // The pinned concat/2 builds a cons cell. Keep its original value
        // layout and flatten documents only when an inspector returns one.
        self.list_literal(vec![left], Some(Box::new(right)))
    }

    pub(super) fn inspection_break(
        &mut self,
        separator: TypedExpr,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        if !separator.ty.is_binary() {
            return Err(self.reject(
                "EXN-TYPE",
                "native Inspect.Algebra.break/1 requires a binary separator",
                &separator.span,
            ));
        }
        Ok(self.inspection_algebra_tuple("doc_break", separator, None, "strict"))
    }

    pub(super) fn inspection_group(
        &mut self,
        document: TypedExpr,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        if self
            .inspection_document_layout(&document, &mut BTreeSet::new(), 0)
            .is_none_or(|layout| layout.contains_group())
        {
            return Err(self.reject(
                "EXN-UNSUPPORTED",
                "native Inspect.Algebra.group/1 supports binary fragments and strict breaks without inner groups",
                &document.span,
            ));
        }
        Ok(self.inspection_algebra_tuple("doc_group", document, None, "normal"))
    }

    pub(super) fn inspection_nest(
        &mut self,
        document: TypedExpr,
        level: TypedExpr,
        mode: Option<&TypedExpr>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let name = if mode.is_some() {
            "Inspect.Algebra.nest/3"
        } else {
            "Inspect.Algebra.nest/2"
        };
        let Some(padding) = literal_nesting(&level) else {
            return Err(self.reject(
                "EXN-UNSUPPORTED",
                format!("native {name} requires a supported nonnegative literal indentation"),
                &level.span,
            ));
        };
        let mode = mode
            .map(|mode| {
                literal_nesting_mode(mode).ok_or_else(|| {
                    self.reject(
                        "EXN-UNSUPPORTED",
                        "native Inspect.Algebra.nest/3 requires a literal :always or :break mode",
                        &mode.span,
                    )
                })
            })
            .transpose()?
            .unwrap_or("always");
        if self
            .inspection_document_layout(&document, &mut BTreeSet::new(), padding)
            .is_none_or(|layout| layout.contains_group())
        {
            return Err(self.reject(
                "EXN-UNSUPPORTED",
                format!(
                    "native {name} supports binary fragments and strict breaks without inner groups"
                ),
                &document.span,
            ));
        }
        if padding == 0 {
            return Ok((document.ty, document.kind));
        }
        Ok(self.inspection_algebra_tuple("doc_nest", document, Some(level), mode))
    }

    fn inspection_algebra_tuple(
        &mut self,
        tag: &str,
        body: TypedExpr,
        level: Option<TypedExpr>,
        mode: &str,
    ) -> (Type, ExprKind) {
        let mut atom = |name: &str| TypedExpr {
            id: format!("{}.algebra.{name}", body.id),
            span: body.span.clone(),
            ty: self.shapes.atom(name),
            kind: ExprKind::Atom(name.into()),
        };
        let tag = atom(tag);
        let mode = atom(mode);
        let fields: Vec<_> = [tag, body].into_iter().chain(level).chain([mode]).collect();
        let ty = self
            .shapes
            .tuple(fields.iter().map(|field| field.ty).collect());
        (ty, ExprKind::Tuple(fields))
    }

    fn inspection_document_layout(
        &self,
        value: &TypedExpr,
        active: &mut BTreeSet<FunctionId>,
        padding: u32,
    ) -> Option<InspectionDocumentLayout> {
        use InspectionDocumentLayout as Document;
        if let Some(flat) = Document::from_type(value.ty, &self.shapes) {
            return Some(flat);
        }
        match &value.kind {
            ExprKind::Tuple(fields) => {
                if let [tag, document, level, mode] = fields.as_slice()
                    && matches!(&tag.kind, ExprKind::Atom(tag) if tag == "doc_nest")
                    && literal_nesting_mode(mode).is_some()
                {
                    // In this subset indentation is used only by broken strict breaks.
                    // Both modes apply it there and flat output ignores the padding.
                    // A nested group can inherit one more column from a tuple.
                    // Leave room for that column on 32-bit targets.
                    let padding = padding.checked_add(literal_nesting(level)?)?;
                    if padding == u32::MAX {
                        return None;
                    }
                    let body = self.inspection_document_layout(document, active, padding)?;
                    return (!body.contains_group()).then(|| Document::Nest(Box::new(body)));
                }
                let [tag, document, mode] = fields.as_slice() else {
                    return None;
                };
                let (ExprKind::Atom(tag), ExprKind::Atom(mode)) = (&tag.kind, &mode.kind) else {
                    return None;
                };
                match (tag.as_str(), mode.as_str()) {
                    ("doc_break", "strict") if document.ty.is_binary() => {
                        Some(Document::Break(padding))
                    }
                    ("doc_group", "normal") => {
                        let body = self.inspection_document_layout(document, active, padding)?;
                        (!body.contains_group()).then(|| Document::Group(Box::new(body)))
                    }
                    _ => None,
                }
            }
            ExprKind::ConsVariants { items, tail, .. }
                if matches!(self.shapes.get(value.ty), Some(Shape::ImproperCons { .. })) =>
            {
                let tail = self.inspection_document_layout(tail, active, padding)?;
                items.iter().rev().try_fold(tail, |tail, item| {
                    let head = self.inspection_document_layout(item, active, padding)?;
                    Some(Document::Cons(Box::new(head), Box::new(tail)))
                })
            }
            ExprKind::Call(target, _) if active.insert(target.clone()) => {
                let result = self.lowered.get(target).and_then(|function| {
                    self.inspection_document_layout(&function.body, active, padding)
                });
                active.remove(target);
                result
            }
            ExprKind::Block(items) => {
                self.inspection_document_layout(items.last()?, active, padding)
            }
            ExprKind::Case { clauses, .. } => {
                let mut layouts = clauses.iter().map(|clause| {
                    let body = &clause.body;
                    (self.shapes.same_repr(body.ty, value.ty))
                        .then(|| self.inspection_document_layout(body, active, padding))
                        .flatten()
                });
                let first = layouts.next()??;
                layouts
                    .all(|layout| layout.as_ref() == Some(&first))
                    .then_some(first)
            }
            _ => None,
        }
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

    pub(super) fn inspect_to_output(
        &mut self,
        device: Option<TypedExpr>,
        value: TypedExpr,
        options: Option<&TypedExpr>,
        name: &str,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let mut settings = self.inspect_options(options)?;
        let width = (settings.width != usize::MAX).then_some(settings.width);
        // IO.inspect orders nested maps even when the item is a bound variable.
        settings.sorted_maps = true;
        let label = settings.label.clone();
        let evaluate_device = device
            .as_ref()
            .is_some_and(|device| !matches!(&device.kind, ExprKind::Atom(_)));
        // Keep the device and item in call argument order. Rendering and the
        // return value both read the item from the same evaluation.
        let subject = || TypedExpr {
            id: format!("{}.inspected", value.id),
            span: value.span.clone(),
            ty: value.ty,
            kind: ExprKind::CaseValue {
                subject: usize::from(evaluate_device),
                steps: Vec::new(),
            },
        };
        let (ty, kind) = self.inspect_document(subject(), settings, name, width)?;
        let mut rendered = TypedExpr {
            id: format!("{}.rendered", value.id),
            span: value.span.clone(),
            ty,
            kind,
        };
        if let Some(label) = label.as_deref()
            && !matches!(&label.kind, ExprKind::Atom(name) if matches!(name.as_str(), "nil" | "false"))
        {
            rendered = self.label_inspection(label, rendered)?;
        }
        let mut subjects = Vec::new();
        let (print_type, print_kind) = if let Some(device) = device {
            let device = if evaluate_device {
                let projected = TypedExpr {
                    id: format!("{}.inspect-device", device.id),
                    span: device.span.clone(),
                    ty: device.ty,
                    kind: ExprKind::CaseValue {
                        subject: 0,
                        steps: Vec::new(),
                    },
                };
                subjects.push(device);
                projected
            } else {
                device
            };
            self.lower_adapter(
                Adapter::Puts { device: true },
                vec![device, rendered],
                &value.span,
            )?
        } else {
            self.record_adapter(Adapter::Puts { device: false });
            (
                Type::ATOM,
                ExprKind::Puts(Box::new(rendered), OutputChannel::Stdout, true),
            )
        };
        self.record_capability("scalar-inspection", name);
        let print = TypedExpr {
            id: format!("{}.print", value.id),
            span: value.span.clone(),
            ty: print_type,
            kind: print_kind,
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
        subjects.push(value);
        Ok(self.case_expression(subjects, vec![clause], true, MatchFailure::Unreachable))
    }

    fn label_inspection(
        &mut self,
        label: &TypedExpr,
        rendered: TypedExpr,
    ) -> Result<TypedExpr, Diagnostic> {
        let label = copy_option_literal(label).expect("inspection label is a literal");
        let span = label.span.clone();
        let (ty, kind) = if self.shapes.is_list_domain(label.ty) {
            (label.ty, label.kind)
        } else {
            self.lower_adapter(Adapter::StringChars, vec![label], &span)?
        };
        let label = TypedExpr {
            id: format!("{}.label", rendered.id),
            span: span.clone(),
            ty,
            kind,
        };
        let separator = TypedExpr {
            id: format!("{}.label-separator", rendered.id),
            span: span.clone(),
            ty: Type::Binary,
            kind: ExprKind::Binary(b": ".to_vec()),
        };
        let id = format!("{}.labeled", rendered.id);
        let (ty, kind) = self.list_literal(vec![label, separator, rendered], None)?;
        self.chardata_value(TypedExpr { id, span, ty, kind }, ChardataMode::Io)
    }

    fn ordered_map_literal(&self, value: &TypedExpr) -> bool {
        let ExprKind::Map(entries) = &value.kind else {
            return false;
        };
        // Release OTP 28 stores up to 32 entries in a flat map. Only a
        // comparison of two top-level atoms uses VM atom IDs instead of
        // exact term order. Atoms inside tuple keys use exact term order.
        const FLAT_MAP_LIMIT: usize = 32;
        let Some(Shape::Map(layout, _)) = self.shapes.get(value.ty) else {
            return false;
        };
        entries.len() <= FLAT_MAP_LIMIT
            && layout.is_none_or(|(key, _)| self.shapes.is_inspect_sort_key(key))
            && entries
                .iter()
                .filter(|(key, _)| {
                    self.shapes
                        .alternatives(&key.ty)
                        .iter()
                        .any(|member| member.is_atom())
                })
                .take(2)
                .count()
                <= 1
            && entries.iter().all(|(key, value)| {
                let mut layouts = BTreeMap::new();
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
            if module == "Elixir.Date.Range" {
                let renderer = FunctionId::new("ExNative.Native.CalendarDateRange", "render", 1);
                if self.definitions.contains_key(&renderer) {
                    self.record_capability("calendar-date-range-inspection", name);
                    let span = value.span.clone();
                    return self.lower_call(renderer, None, vec![value], &span);
                }
            }
            let module = module.strip_prefix("Elixir.").unwrap_or(module);
            let implementation = FunctionId::new(&format!("Inspect.{module}"), "inspect", 2);
            if self.definitions.contains_key(&implementation) {
                let result = self.custom_inspection_call(
                    implementation,
                    value,
                    &options.protocol_fields,
                    None,
                    width,
                )?;
                return Ok((Type::Binary, result.kind));
            }
        }

        let mut layouts = BTreeMap::new();
        let mut custom = BTreeMap::new();
        let supported =
            self.shapes
                .inspect_layouts(value.ty, &mut layouts, sorted_maps, &mut |ty| {
                    if let Some(implementation) = self.custom_inspection(ty) {
                        custom.insert(ty.canonical_key(), implementation);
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
            .map(|(key, implementation)| {
                let ty = key.ty();
                self.nested_custom_document(
                    ty,
                    implementation,
                    &value,
                    &options.protocol_fields,
                    width,
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        let custom = (!calls.is_empty()).then(|| {
            let site = self.next_inspection_site;
            self.next_inspection_site += 1;
            InspectionDispatch { site, calls }
        });
        if layouts.values().any(|ty| ty.is_float()) {
            self.record_capability("float-formatting", name);
        }
        if options.modes.radix != InspectRadix::Decimal
            && layouts.values().any(|ty| ty.is_integer())
        {
            self.record_capability("integer-formatting", name);
            self.record_capability("inspect-integer-radix", name);
        }
        let default = InspectionOptions::default();
        let default_display = options.limit == default.limit
            && options.printable_limit == default.printable_limit
            && options.modes == default.modes
            && options.colors.is_empty();
        let scalar_width_irrelevant = !layouts.values().any(|ty| ty.is_binary())
            && !layouts.values().any(|ty| ty.is_bitstring_type());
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
        width: Option<usize>,
    ) -> Result<TypedExpr, Diagnostic> {
        let value = TypedExpr {
            id: format!("{}.inspect-input", enclosing.id),
            span: enclosing.span.clone(),
            ty,
            kind: ExprKind::CustomInspectInput,
        };
        if self.definitions[&implementation].inspect_ignores_options {
            self.custom_inspection_call(
                implementation,
                value,
                &BTreeMap::new(),
                Some(enclosing.ty),
                width,
            )
        } else {
            self.custom_inspection_call(implementation, value, fields, Some(enclosing.ty), width)
        }
    }

    fn custom_inspection_call(
        &mut self,
        implementation: FunctionId,
        value: TypedExpr,
        fields: &BTreeMap<String, Rc<TypedExpr>>,
        enclosing: Option<Type>,
        width: Option<usize>,
    ) -> Result<TypedExpr, Diagnostic> {
        let nested = enclosing.is_some();
        let input = value.ty;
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
                    "{implementation} must return a binary, a list of binary fragments, or a supported group without raising"
                ),
                &span,
            )
        };
        let Some(function) = self.lowered.get(target).filter(|function| {
            self.nonraising_document(&function.body, &mut BTreeSet::from([target.clone()]))
        }) else {
            return Err(unsupported());
        };
        let layout = match InspectionDocumentLayout::from_type(ty, &self.shapes) {
            Some(flat) => flat,
            None => self
                .inspection_document_layout(
                    &function.body,
                    &mut BTreeSet::from([target.clone()]),
                    0,
                )
                .filter(|layout| matches!(layout, InspectionDocumentLayout::Group(_)))
                .ok_or_else(unsupported)?,
        };
        if matches!(layout, InspectionDocumentLayout::Group(_)) {
            if let (Some(enclosing), Some(_)) = (enclosing, width)
                && !matches!(
                    self.shapes.get(enclosing),
                    Some(Shape::Tuple(fields)) if fields.iter().all(|field| {
                        self.shapes.same_repr(*field, input) || matches!(field, Type::Atom(_) | Type::Integer | Type::Float)
                    })
                )
            {
                return Err(self.reject(
                    "EXN-PROTOCOL",
                    "finite-width custom Inspect groups require a top-level document or a tuple with scalar siblings",
                    &span,
                ));
            }
            self.record_capability("structured-inspection", &implementation.to_string());
        } else if nested && !self.keeps_document_item(&function.body) {
            return Err(self.reject(
                "EXN-PROTOCOL",
                format!("{implementation} may return an empty list in nested inspection"),
                &span,
            ));
        }
        self.record_capability("custom-inspect", &implementation.to_string());
        let call = TypedExpr { id, span, ty, kind };
        if matches!(layout, InspectionDocumentLayout::Binary) {
            return Ok(call);
        }
        let id = format!("{}.formatted", call.id);
        let span = call.span.clone();
        let ty = Type::Binary;
        let kind = ExprKind::FlattenInspectionDocument {
            value: Box::new(call),
            layout,
            width,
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
                "native inspection supports literal label, limit, printable_limit, pretty, width, base, binaries, charlists, syntax_colors, and sort_maps options",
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
            let (key, value) = keyword_value(item).ok_or_else(unsupported)?;
            match (key, &value.kind) {
                ("label", _) => {
                    let literal = copy_option_literal(value).ok_or_else(unsupported)?;
                    options.label.get_or_insert_with(|| Rc::new(literal));
                    continue;
                }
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
                ("limit", value) => options.limit = bound(value).ok_or_else(unsupported)?,
                ("printable_limit", value) => {
                    options.printable_limit = bound(value).ok_or_else(unsupported)?;
                }
                ("width", value) => options.width = bound(value).ok_or_else(unsupported)?,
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
                        let (key, value) = keyword(item).ok_or_else(unsupported)?;
                        if seen.insert(key) {
                            if key == "reset" {
                                options.reset_color =
                                    self.ansi_fragment(value).ok_or_else(unsupported)?;
                            } else if let Some(kind) = InspectColor::from_option(key)
                                && !matches!(value, ExprKind::Atom(word) if matches!(word.as_str(), "nil" | "false"))
                            {
                                options.colors.insert(
                                    kind,
                                    self.ansi_fragment(value).ok_or_else(unsupported)?,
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
            let literal = copy_option_literal(value).ok_or_else(unsupported)?;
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
        let mut atom = |name: &str| (self.shapes.atom(name), ExprKind::Atom(name.into()));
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
            ("limit", integer(DEFAULT_INSPECT_LIMIT as i64)),
            ("pretty", atom("false")),
            (
                "printable_limit",
                integer(DEFAULT_INSPECT_PRINTABLE_LIMIT as i64),
            ),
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
                    && declared.is_none_or(|option| option.ty.is_integer())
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
    pub(super) fn nonraising_document(
        &self,
        expr: &TypedExpr,
        active: &mut BTreeSet<FunctionId>,
    ) -> bool {
        self.document_effects(expr, active, false)
    }

    pub(super) fn pure_document(
        &self,
        expr: &TypedExpr,
        active: &mut BTreeSet<FunctionId>,
    ) -> bool {
        self.document_effects(expr, active, true)
    }

    fn document_effects(
        &self,
        expr: &TypedExpr,
        active: &mut BTreeSet<FunctionId>,
        may_raise: bool,
    ) -> bool {
        let defined = match &expr.kind {
            ExprKind::Call(id, _) => {
                if !active.insert(id.clone()) {
                    return false;
                }
                let proven = self.lowered.get(id).is_some_and(|function| {
                    self.document_effects(&function.body, active, may_raise)
                });
                active.remove(id);
                proven
            }
            ExprKind::IntegerRadix {
                operation: super::RadixOp::Format,
                value,
                radix: None,
            } => value.ty.is_integer(),
            ExprKind::AtomToBinary { value, .. } => may_raise || value.ty.is_atom(),
            ExprKind::BitBuild(parts) => parts.iter().all(|part| {
                matches!(
                    part.kind,
                    super::bit_build::BitPartKind::Slice(super::BitWidth::Remaining(1 | 8))
                ) && part.value.ty.is_binary()
            }),
            ExprKind::Case { exhaustive, .. } => *exhaustive || may_raise,
            ExprKind::Project {
                projection: Projection::StructField(_),
                ..
            }
            | ExprKind::Block(_)
            | ExprKind::Tuple(_)
            | ExprKind::Compare(..)
            | ExprKind::TypePredicate(..)
            | ExprKind::InspectScalar(_)
            | ExprKind::InspectValue { custom: None, .. }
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
                .all(|child| self.document_effects(child, active, may_raise))
    }

    // Inspect.Algebra.container_doc drops a literal empty-list document.
    // The nonraising proof has already excluded cyclic calls.
    fn keeps_document_item(&self, expr: &TypedExpr) -> bool {
        if expr.ty.is_binary()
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
