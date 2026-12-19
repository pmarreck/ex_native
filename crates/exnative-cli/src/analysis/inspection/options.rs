//! Validation and lowering of Inspect.Opts and keyword arguments.
use super::*;
impl Analyzer<'_> {
    pub(super) fn inspect_options(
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

    pub(in crate::analysis) fn inspection_scope<T>(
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

    pub(super) fn inspect_protocol_options(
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

pub(super) fn copy_option_literal(value: &TypedExpr) -> Option<TypedExpr> {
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
