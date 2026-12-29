use super::{Analyzer, ExprKind, Type, TypedExpr};
use crate::analysis::Capability;
use crate::diagnostic::Diagnostic;
use crate::shapes::{Shape, Shapes};

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub enum UnicodeConversion {
    Binary,
    List,
    BinaryWithSource,
    ListWithSource,
    EncodedBinary,
}

impl UnicodeConversion {
    pub(super) fn resolve(name: &str, arity: usize) -> Option<Self> {
        Some(match (name, arity) {
            ("characters_to_binary", 1) => Self::Binary,
            ("characters_to_list", 1) => Self::List,
            ("characters_to_binary", 2) => Self::BinaryWithSource,
            ("characters_to_list", 2) => Self::ListWithSource,
            ("characters_to_binary", 3) => Self::EncodedBinary,
            _ => return None,
        })
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Binary => "unicode.characters_to_binary/1",
            Self::List => "unicode.characters_to_list/1",
            Self::BinaryWithSource => "unicode.characters_to_binary/2",
            Self::ListWithSource => "unicode.characters_to_list/2",
            Self::EncodedBinary => "unicode.characters_to_binary/3",
        }
    }
}

pub enum UnicodeEncoding {
    Utf8,
    Latin1,
    Dynamic(Box<TypedExpr>),
}

impl UnicodeEncoding {
    pub fn dynamic(&self) -> Option<&TypedExpr> {
        match self {
            Self::Dynamic(expr) => Some(expr),
            Self::Utf8 | Self::Latin1 => None,
        }
    }
}

pub struct UnicodeConversionCall {
    pub value: Box<TypedExpr>,
    pub input_encoding: UnicodeEncoding,
    pub output_encoding: UnicodeEncoding,
    pub output: Type,
    pub remainder: Type,
    pub latin1_chunk_remainder: Option<Type>,
    pub nested_remainder: Option<Type>,
    pub improper_remainder: Option<ImproperUnicodeLayout>,
    pub deep_remainder: Option<DeepUnicodeLayout>,
    pub check_nested_leaves: bool,
    pub integer_remainder: Type,
    pub error: Type,
}

pub struct ImproperUnicodeLayout {
    pub list: Type,
    pub item: Type,
    pub pending: Type,
}

pub struct DeepUnicodeLayout {
    pub scalar: Type,
    /// The terminal of improper remainders: a binary, or also any invalid leaf
    /// term, which BEAM's lookahead can leave as a tail (typed terminals).
    pub terminal: Type,
    pub levels: Vec<UnicodeRemainderLevel>,
}

pub struct UnicodeRemainderLevel {
    pub proper: Type,
    pub proper_item: Type,
    pub improper: Option<(Type, Type)>,
}

impl Analyzer<'_> {
    pub(super) fn require_bounded_remainder(&self, value: &TypedExpr) -> Result<(), Diagnostic> {
        if self.shapes.contains_cons_result(value.ty) {
            return Err(self.reject(
                "EXN-UNICODE-UNSUPPORTED",
                "an unbounded recursive Unicode remainder needs a recursive output layout",
                &value.span,
            ));
        }
        Ok(())
    }
    pub(super) fn unicode_conversion(
        &mut self,
        operation: UnicodeConversion,
        mut args: impl Iterator<Item = TypedExpr>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let value = args.next().expect("Unicode conversion input");
        self.require_bounded_remainder(&value)?;
        let input_encoding = match args.next() {
            Some(input) => self.unicode_encoding(input)?,
            None => UnicodeEncoding::Utf8,
        };
        let output_encoding = match args.next() {
            Some(output) => self.unicode_encoding(output)?,
            None => UnicodeEncoding::Utf8,
        };
        let latin1_output = !matches!(output_encoding, UnicodeEncoding::Utf8);
        let charlist = matches!(
            operation,
            UnicodeConversion::List | UnicodeConversion::ListWithSource
        );
        let integers = self.shapes.list(Some(Type::Integer));
        let integer_remainder = if latin1_output {
            let item = self.shapes.union([Type::Integer, integers]);
            self.shapes.list(Some(item))
        } else {
            integers
        };
        let latin1_chunk_remainder = (latin1_output
            && !matches!(input_encoding, UnicodeEncoding::Latin1)
            && self
                .shapes
                .alternatives(&value.ty)
                .iter()
                .any(|ty| ty.is_binary()))
        .then(|| self.shapes.list(Some(Type::Binary)));
        let deep = self
            .shapes
            .alternatives(&value.ty)
            .iter()
            .filter_map(|&member| {
                let (depth, improper_root) = self.shapes.unicode_improper_depth(member);
                (depth > usize::from(improper_root)).then_some(depth)
            })
            .max();
        if let Some(depth) = deep {
            // Invalid leaf terms and improper terminals keep their values, so an
            // error remainder reports them exactly; the walk raises badarg when it
            // reaches one. Other layouts keep the earlier untyped acceptance.
            let mut leaves = vec![Type::Integer, Type::Binary];
            let typed = deep_unicode_leaf_types(&self.shapes, value.ty, &mut leaves);
            if latin1_output && !typed && !supports_deep_latin1(&self.shapes, value.ty) {
                return Err(self.reject(
                    "EXN-UNICODE-UNSUPPORTED",
                    "native Latin-1 conversion requires typed binary tails in nested improper chardata",
                    &value.span,
                ));
            }
            let output = if charlist { integers } else { Type::Binary };
            let layout = if typed {
                let scalar = self.shapes.union(leaves.iter().copied());
                let terminal = self
                    .shapes
                    .union(leaves.iter().copied().filter(|&leaf| !leaf.is_integer()));
                self.deep_unicode_layout_with(depth, scalar, terminal)
            } else {
                self.deep_unicode_layout(depth)
            };
            let level = layout.levels.last().expect("deep Unicode remainder levels");
            let improper = level.improper.expect("deep Unicode improper remainder").0;
            let remainder = self.shapes.union(
                [Type::Binary, level.proper, improper]
                    .into_iter()
                    .chain(latin1_chunk_remainder),
            );
            let error = self.shapes.tuple(vec![Type::ATOM, output, remainder]);
            self.record_capability(
                Capability::NESTED_UNICODE_CHARACTER_CONVERSION,
                operation.name(),
            );
            self.record_capability(Capability::UTF8_CHARDATA, operation.name());
            self.record_capability(Capability::TYPED_LIST, operation.name());
            return Ok((
                self.shapes.union([output, error]),
                ExprKind::UnicodeConversion(Box::new(UnicodeConversionCall {
                    value: Box::new(value),
                    input_encoding,
                    output_encoding,
                    output,
                    remainder,
                    latin1_chunk_remainder,
                    nested_remainder: None,
                    improper_remainder: None,
                    deep_remainder: Some(layout),
                    check_nested_leaves: true,
                    integer_remainder,
                    error,
                })),
            ));
        }
        let mut remainders = vec![Type::Binary];
        remainders.extend(latin1_chunk_remainder);
        let mut nested = false;
        let mut improper = false;
        let mut invalid_leaves = Vec::new();
        for &member in self.shapes.alternatives(&value.ty) {
            let proper_list = self.shapes.list_element(member);
            match (proper_list, self.shapes.get(member)) {
                (Some(Some(Type::Integer)), _) => {
                    remainders.push(integer_remainder);
                    if matches!(output_encoding, UnicodeEncoding::Dynamic(_)) {
                        remainders.push(integers);
                    }
                }
                (Some(None), _) => (),
                (Some(Some(_)), _) | (_, Some(Shape::RecursiveList(_))) => {
                    if !unicode_leaf_types(&self.shapes, member, &mut invalid_leaves) {
                        return Err(self.reject(
                            "EXN-UNICODE-UNSUPPORTED",
                            "unsupported leaf layout in native Unicode conversion",
                            &value.span,
                        ));
                    }
                    nested = true;
                }
                (None, Some(Shape::ImproperCons { .. } | Shape::ImproperList { .. })) => {
                    let (mut heads, terminal) = self.shapes.cons_prefix(member);
                    let terminal = match self.shapes.get(terminal) {
                        Some(Shape::ImproperList { item, terminal }) => {
                            heads.push(*item);
                            *terminal
                        }
                        _ => terminal,
                    };
                    if !self
                        .shapes
                        .alternatives(&terminal)
                        .iter()
                        .any(|ty| ty.is_binary())
                    {
                        continue;
                    }
                    if !heads
                        .into_iter()
                        .all(|head| unicode_leaf_types(&self.shapes, head, &mut invalid_leaves))
                    {
                        return Err(self.reject(
                            "EXN-UNICODE-UNSUPPORTED",
                            "unsupported head layout in native improper chardata conversion",
                            &value.span,
                        ));
                    }
                    nested = true;
                    improper = true;
                }
                (None, _) => (),
            }
        }
        let check_nested_leaves = !invalid_leaves.is_empty();
        let (nested_remainder, improper_remainder) = if nested {
            let leaf = self.shapes.union(
                [Type::Integer, Type::Binary]
                    .into_iter()
                    .chain(invalid_leaves),
            );
            let list = self.shapes.recursive_list(leaf);
            remainders.push(list);
            self.record_capability(
                Capability::NESTED_UNICODE_CHARACTER_CONVERSION,
                operation.name(),
            );
            let improper = improper.then(|| {
                let item = self.shapes.union([leaf, list]);
                let list = self.shapes.improper_list(item, Type::Binary);
                let pending_item = self.shapes.union([Type::Binary, list]);
                let pending = self.shapes.list(Some(pending_item));
                remainders.extend([list, pending]);
                ImproperUnicodeLayout {
                    list,
                    item,
                    pending,
                }
            });
            (Some(list), improper)
        } else {
            (None, None)
        };
        let output = if charlist { integers } else { Type::Binary };
        let remainder = self.shapes.union(remainders);
        let error = self.shapes.tuple(vec![Type::ATOM, output, remainder]);
        self.record_capability(Capability::UTF8_CHARDATA, operation.name());
        self.record_capability(Capability::TYPED_LIST, operation.name());
        Ok((
            self.shapes.union([output, error]),
            ExprKind::UnicodeConversion(Box::new(UnicodeConversionCall {
                value: Box::new(value),
                input_encoding,
                output_encoding,
                output,
                remainder,
                latin1_chunk_remainder,
                nested_remainder,
                improper_remainder,
                deep_remainder: None,
                check_nested_leaves,
                integer_remainder,
                error,
            })),
        ))
    }

    fn unicode_encoding(&self, value: TypedExpr) -> Result<UnicodeEncoding, Diagnostic> {
        match &value.kind {
            ExprKind::Atom(atom) if matches!(atom.as_str(), "utf8" | "unicode") => {
                Ok(UnicodeEncoding::Utf8)
            }
            ExprKind::Atom(atom) if atom == "latin1" => Ok(UnicodeEncoding::Latin1),
            ExprKind::Atom(atom) if matches!(atom.as_str(), "utf16" | "utf32") => Err(self.reject(
                "EXN-UNICODE-UNSUPPORTED",
                "Unicode conversion supports UTF-8 and Latin-1 encodings",
                &value.span,
            )),
            _ if value.ty.is_atom() => Ok(UnicodeEncoding::Dynamic(Box::new(value))),
            _ => Err(self.reject(
                "EXN-UNICODE-UNSUPPORTED",
                "Unicode conversion requires an encoding atom",
                &value.span,
            )),
        }
    }

    pub(super) fn deep_unicode_layout(&mut self, depth: usize) -> DeepUnicodeLayout {
        let scalar = self.shapes.union([Type::Integer, Type::Binary]);
        self.deep_unicode_layout_with(depth, scalar, Type::Binary)
    }

    /// A deep layout whose leaves are `scalar`: integers and binaries, plus any
    /// invalid leaf terms that the walker reports without changing. Improper
    /// remainders end in `terminal`, which includes `Binary`.
    pub(super) fn deep_unicode_layout_with(
        &mut self,
        depth: usize,
        scalar: Type,
        terminal: Type,
    ) -> DeepUnicodeLayout {
        let mut levels = vec![UnicodeRemainderLevel {
            proper: self.shapes.recursive_list(scalar),
            proper_item: scalar,
            improper: None,
        }];
        for _ in 0..depth {
            let prior = levels.last().expect("base Unicode layout");
            let item = self.shapes.union(
                [scalar, prior.proper]
                    .into_iter()
                    .chain(prior.improper.map(|(improper, _)| improper)),
            );
            let improper = self.shapes.improper_list(item, terminal);
            let proper_item = self.shapes.union([scalar, improper]);
            levels.push(UnicodeRemainderLevel {
                proper: self.shapes.recursive_list(proper_item),
                proper_item,
                improper: Some((improper, item)),
            });
        }
        DeepUnicodeLayout {
            scalar,
            terminal,
            levels,
        }
    }
}

impl Shapes {
    pub(super) fn unicode_improper_depth(&self, ty: Type) -> (usize, bool) {
        match self.get(ty) {
            Some(Shape::Union(members)) => (
                members
                    .iter()
                    .map(|&ty| self.unicode_improper_depth(ty).0)
                    .max()
                    .unwrap_or(0),
                false,
            ),
            Some(Shape::ImproperCons { .. } | Shape::ImproperList { .. }) => {
                let (mut heads, terminal) = self.cons_prefix(ty);
                if let Some(Shape::ImproperList { item, .. }) = self.get(terminal) {
                    heads.push(*item);
                }
                (
                    1 + heads
                        .into_iter()
                        .map(|head| self.unicode_improper_depth(head).0)
                        .max()
                        .unwrap_or(0),
                    true,
                )
            }
            Some(Shape::RecursiveList(leaf)) => (self.unicode_improper_depth(*leaf).0, false),
            _ => (
                self.list_element(ty)
                    .flatten()
                    .map_or(0, |item| self.unicode_improper_depth(item).0),
                false,
            ),
        }
    }
}

pub(super) fn unicode_leaf_types(shapes: &Shapes, ty: Type, invalid: &mut Vec<Type>) -> bool {
    shapes.alternatives(&ty).iter().all(|&member| {
        match (member, shapes.list_element(member), shapes.get(member)) {
            (Type::Binary | Type::Integer, _, _) | (_, Some(None), _) => true,
            (_, Some(Some(element)), _) => unicode_leaf_types(shapes, element, invalid),
            (_, _, Some(Shape::RecursiveList(element))) => {
                unicode_leaf_types(shapes, *element, invalid)
            }
            (Type::Atom(_) | Type::Float, _, _)
            | (_, _, Some(Shape::Tuple(_) | Shape::Map(..))) => {
                invalid.push(member);
                true
            }
            _ => false,
        }
    })
}

/// Like `unicode_leaf_types`, for chardata that may also contain improper lists
/// at any depth. Collects invalid leaf types (atoms, floats, tuples and maps)
/// into `invalid`. An improper list may end in a binary or an invalid term, and a
/// top-level value may be a binary, a list, or an invalid term: any invalid term
/// can also become the tail of a remainder.
pub(super) fn deep_unicode_leaf_types(shapes: &Shapes, ty: Type, invalid: &mut Vec<Type>) -> bool {
    shapes.alternatives(&ty).iter().all(|&member| {
        let list = shapes.list_element(member).is_some()
            || matches!(
                shapes.get(member),
                Some(
                    Shape::RecursiveList(_)
                        | Shape::ImproperCons { .. }
                        | Shape::ImproperList { .. }
                )
            );
        if !list && invalid_leaf(shapes, member) {
            // A remainder can be the invalid terminal itself, as in the tail of
            // [?\n | :invalid]; gc raises function_clause for it as on BEAM.
            collect(invalid, member);
            return true;
        }
        member.is_binary() || (list && deep_unicode_leaf(shapes, member, invalid))
    })
}

fn deep_unicode_leaf(shapes: &Shapes, member: Type, invalid: &mut Vec<Type>) -> bool {
    let items = |shapes: &Shapes, ty: Type, invalid: &mut Vec<Type>| {
        shapes
            .alternatives(&ty)
            .iter()
            .all(|&member| deep_unicode_leaf(shapes, member, invalid))
    };
    match (member, shapes.list_element(member), shapes.get(member)) {
        (Type::Binary | Type::Integer, _, _) | (_, Some(None), _) => true,
        (_, Some(Some(element)), _) => items(shapes, element, invalid),
        (_, _, Some(Shape::RecursiveList(element))) => items(shapes, *element, invalid),
        (_, _, Some(Shape::ImproperCons { .. } | Shape::ImproperList { .. })) => {
            let (mut heads, terminal) = shapes.cons_prefix(member);
            let terminal = match shapes.get(terminal) {
                Some(Shape::ImproperList { item, terminal }) => {
                    heads.push(*item);
                    *terminal
                }
                _ => terminal,
            };
            let ends = shapes.alternatives(&terminal).iter().all(|&end| {
                end.is_binary() || {
                    let term = invalid_leaf(shapes, end);
                    if term {
                        collect(invalid, end);
                    }
                    term
                }
            });
            ends && heads.into_iter().all(|head| items(shapes, head, invalid))
        }
        _ if invalid_leaf(shapes, member) => {
            collect(invalid, member);
            true
        }
        _ => false,
    }
}

fn invalid_leaf(shapes: &Shapes, ty: Type) -> bool {
    matches!(ty, Type::Atom(_) | Type::Float)
        || matches!(shapes.get(ty), Some(Shape::Tuple(_) | Shape::Map(..)))
}

fn collect(types: &mut Vec<Type>, ty: Type) {
    if !types
        .iter()
        .any(|member| member.canonical_key() == ty.canonical_key())
    {
        types.push(ty);
    }
}

fn supports_deep_latin1(shapes: &Shapes, ty: Type) -> bool {
    shapes.alternatives(&ty).iter().all(|&member| {
        match (member, shapes.list_element(member), shapes.get(member)) {
            (Type::Binary | Type::Integer, _, _) | (_, Some(None), _) => true,
            (_, Some(Some(element)), _) => supports_deep_latin1(shapes, element),
            (_, _, Some(Shape::RecursiveList(element))) => supports_deep_latin1(shapes, *element),
            (_, _, Some(Shape::ImproperCons { .. } | Shape::ImproperList { .. })) => {
                let (mut heads, terminal) = shapes.cons_prefix(member);
                let terminal = match shapes.get(terminal) {
                    Some(Shape::ImproperList { item, terminal }) => {
                        heads.push(*item);
                        *terminal
                    }
                    _ => terminal,
                };
                terminal.is_binary()
                    && heads
                        .into_iter()
                        .all(|head| supports_deep_latin1(shapes, head))
            }
            _ => false,
        }
    })
}
