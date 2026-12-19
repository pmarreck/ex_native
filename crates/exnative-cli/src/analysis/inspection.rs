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

mod algebra;
mod options;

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
        let label = options::copy_option_literal(label).expect("inspection label is a literal");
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
}
