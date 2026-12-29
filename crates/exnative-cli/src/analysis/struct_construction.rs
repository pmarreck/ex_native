use super::{Analyzer, ExprKind, FunctionId, MapFieldAccess, Type, TypedExpr};
use crate::analysis::Capability;
use crate::diagnostic::Diagnostic;
use crate::shapes::Shape;

pub(crate) struct ConstructorResult {
    pub operands: [TypedExpr; 2],
    pub expected: String,
    pub layouts: Vec<ConstructorLayout>,
}

pub(crate) enum ConstructorLayout {
    Invalid,
    Struct(String),
    Map {
        tag: ConstructorField,
        output: Type,
        fields: Option<Vec<ConstructorField>>,
    },
}

pub(crate) struct ConstructorField {
    pub name: String,
    pub access: MapFieldAccess,
    pub ty: Type,
}

impl Analyzer<'_> {
    pub(super) fn lower_struct_result(
        &mut self,
        arguments: Vec<TypedExpr>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let Ok(operands): Result<[TypedExpr; 2], _> = arguments.try_into() else {
            unreachable!("resolved struct constructor validation arity");
        };
        let [entry, module] = &operands;
        let expected = self.literal_module(module).ok_or_else(|| {
            self.reject(
                "EXN-TYPE-UNRESOLVED",
                "struct construction requires a resolved module",
                &module.span,
            )
        })?;
        let owner = expected.strip_prefix("Elixir.").unwrap_or(&expected);
        let constructor = FunctionId::new(owner, "__struct__", 1);
        let constructor = self
            .definitions
            .get(&constructor)
            .and_then(|function| function.struct_constructor.as_ref());
        let declared = constructor.map(|constructor| constructor.fields.as_slice());
        if let Some(inspection) =
            constructor.and_then(|constructor| constructor.inspection.as_ref())
        {
            self.shapes
                .register_struct_inspection(&expected, inspection.clone());
        }
        let members = self.shapes.alternatives(&entry.ty).to_vec();
        let mut outputs = Vec::new();
        let mut layouts = Vec::new();
        for member in members {
            let layout = match self.shapes.get(member).cloned() {
                Some(Shape::Struct { module, .. }) => {
                    if module == expected {
                        outputs.push(member);
                    }
                    ConstructorLayout::Struct(module)
                }
                Some(Shape::Map(Some((domain, storage)), known))
                    if self.shapes.map_keys_overlap(domain, Type::ATOM) =>
                {
                    let tag = match &known {
                        Some(known) => known.get("__struct__").copied(),
                        None => Some(storage),
                    };
                    if let Some(tag) = tag.filter(|tag| {
                        self.shapes
                            .alternatives(tag)
                            .iter()
                            .any(|member| member.is_atom())
                    }) {
                        let fields = known.as_ref().zip(declared).and_then(|(known, declared)| {
                            if known.len() != declared.len() + 1
                                || !declared.iter().all(|name| known.contains_key(name))
                            {
                                return None;
                            }
                            Some(
                                known
                                    .iter()
                                    .filter(|(name, _)| *name != "__struct__")
                                    .map(|(name, ty)| constructor_field(name, domain, storage, *ty))
                                    .collect::<Vec<_>>(),
                            )
                        });
                        let output = if let Some(fields) = &fields {
                            let layout = fields
                                .iter()
                                .map(|field| (field.name.clone(), field.ty))
                                .collect();
                            self.shapes.struct_type(
                                expected.clone(),
                                layout,
                                declared.expect("known field declaration"),
                            )
                        } else {
                            member
                        };
                        outputs.push(output);
                        ConstructorLayout::Map {
                            tag: constructor_field("__struct__", domain, storage, tag),
                            output,
                            fields,
                        }
                    } else {
                        ConstructorLayout::Invalid
                    }
                }
                _ => ConstructorLayout::Invalid,
            };
            layouts.push(layout);
        }
        let output = if outputs.is_empty() {
            Type::ATOM
        } else {
            self.shapes.union(outputs)
        };
        self.record_capability(Capability::TYPED_STRUCT, "struct constructor validation");
        Ok((
            output,
            ExprKind::ValidateStructResult(Box::new(ConstructorResult {
                operands,
                expected,
                layouts,
            })),
        ))
    }
}

fn constructor_field(name: &str, domain: Type, storage: Type, ty: Type) -> ConstructorField {
    ConstructorField {
        name: name.to_owned(),
        access: MapFieldAccess::Map {
            domain,
            storage,
            field: ty,
        },
        ty,
    }
}
