use super::{Analyzer, BifArgumentDetails, ExprKind, RegexCapture, RegexRun, Type, TypedExpr};
use crate::diagnostic::{Diagnostic, Span};
use crate::shapes::Shape;

pub struct RawRegexRun {
    pub run: RegexRun,
    pub global: bool,
    pub found: Option<Type>,
    pub bad_pattern: TypedExpr,
    pub bad_offsets: Option<Box<[TypedExpr; 2]>>,
}

impl Analyzer<'_> {
    pub(super) fn lower_raw_regex_run(
        &mut self,
        subject: TypedExpr,
        pattern: TypedExpr,
        options: Option<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        if subject.ty != Type::Binary {
            return Err(self.reject(
                "EXN-TYPE",
                "re.run requires a binary subject",
                &subject.span,
            ));
        }
        if !matches!(self.shapes.get(pattern.ty), Some(Shape::RegexProgram)) {
            return Err(self.reject(
                "EXN-TYPE",
                "re.run requires a compiled regular expression",
                &pattern.span,
            ));
        }
        let mut run = RegexRun {
            indices: true,
            ..Default::default()
        };
        let mut global = false;
        let unsupported = |span: &Span| {
            self.reject(
                "EXN-UNSUPPORTED",
                "re.run requires supported literal options",
                span,
            )
        };
        if let Some(options) = options {
            let ExprKind::List { items, tail: None } = options.kind else {
                return Err(unsupported(&options.span));
            };
            for item in items {
                match item.kind {
                    ExprKind::Atom(option) if option == "global" => global = true,
                    ExprKind::Tuple(fields) => {
                        let mut fields = fields.into_iter();
                        let Some(TypedExpr {
                            kind: ExprKind::Atom(key),
                            ..
                        }) = fields.next()
                        else {
                            return Err(unsupported(&item.span));
                        };
                        let value = fields.next().ok_or_else(|| unsupported(&item.span))?;
                        match key.as_str() {
                            "offset" if value.ty == Type::Integer && fields.len() == 0 => {
                                run.offsets.push(value)
                            }
                            "capture" if fields.len() <= 1 => {
                                run.capture = RegexCapture::from_expression(&value.kind)
                                    .ok_or_else(|| unsupported(&value.span))?;
                                run.indices = match fields.next().map(|value| value.kind) {
                                    None => true,
                                    Some(ExprKind::Atom(mode)) if mode == "index" => true,
                                    Some(ExprKind::Atom(mode)) if mode == "binary" => false,
                                    _ => return Err(unsupported(&item.span)),
                                };
                            }
                            _ => return Err(unsupported(&item.span)),
                        }
                    }
                    _ => return Err(unsupported(&item.span)),
                }
            }
        }
        let badarg = |id: &str, details: &str| TypedExpr {
            id: format!("{}.re.{id}", subject.id),
            span: span.clone(),
            ty: Type::Atom,
            kind: ExprKind::BifArgumentError {
                details: BifArgumentDetails::Literal(details.into()),
                origin: self.source_origin(),
            },
        };
        let bad_pattern = badarg(
            "invalid_pattern",
            "  * 2nd argument: neither an iodata term nor a compiled regular expression\n",
        );
        let bad_offsets = (!run.offsets.is_empty()).then(|| {
            Box::new([
                badarg("invalid_options", "  * 3rd argument: invalid options\n"),
                badarg("offset_past_subject", ""),
            ])
        });
        let found = if matches!(run.capture, RegexCapture::None) {
            None
        } else {
            let item = if run.indices {
                self.shapes.tuple(vec![Type::Integer; 2])
            } else {
                Type::Binary
            };
            let captures = self.shapes.list(Some(item));
            let captures = if global {
                self.shapes.list(Some(captures))
            } else {
                captures
            };
            Some(
                self.shapes
                    .tagged_tuple(vec![Type::Atom, captures], "match"),
            )
        };
        let result = self.shapes.union(std::iter::once(Type::Atom).chain(found));
        Ok((
            result,
            ExprKind::RegexRawRun {
                operands: Box::new([subject, pattern]),
                settings: Box::new(RawRegexRun {
                    run,
                    global,
                    found,
                    bad_pattern,
                    bad_offsets,
                }),
            },
        ))
    }
}
