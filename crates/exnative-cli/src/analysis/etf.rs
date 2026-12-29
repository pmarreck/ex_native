use super::{Analyzer, EtfSchema, ExprKind, Type, TypedExpr};
use crate::analysis::Capability;
use crate::diagnostic::Diagnostic;
use crate::shapes::Shape;
use std::collections::BTreeSet;

impl Analyzer<'_> {
    pub(super) fn etf_atoms(&self, domain: &TypedExpr) -> Result<Vec<String>, Diagnostic> {
        let invalid = |expr: &TypedExpr| {
            self.reject(
                "EXN-ETF",
                "the ETF atom domain must be a literal list of atoms",
                &expr.span,
            )
        };
        let ExprKind::List { items, tail: None } = &domain.kind else {
            return Err(invalid(domain));
        };
        let mut atoms = BTreeSet::new();
        for atom in items {
            let ExprKind::Atom(name) = &atom.kind else {
                return Err(invalid(atom));
            };
            atoms.insert(name.clone());
        }
        Ok(atoms.into_iter().collect())
    }

    pub(super) fn etf_schema(
        &mut self,
        expression: &TypedExpr,
    ) -> Result<(EtfSchema, Type), Diagnostic> {
        match &expression.kind {
            ExprKind::Atom(name) if name == "int64" => {
                return Ok((EtfSchema::Int64, Type::Integer));
            }
            ExprKind::Atom(name) if name == "integer" => {
                self.record_capability(
                    Capability::ETF_WIDE_INTEGER,
                    "ETF schema admits arbitrary integers",
                );
                return Ok((EtfSchema::Integer, Type::Integer));
            }
            ExprKind::Atom(name) if name == "binary" => {
                self.record_capability(
                    Capability::ETF_OWNED_BINARY,
                    "ETF schema admits binary payloads",
                );
                return Ok((EtfSchema::Binary, Type::Binary));
            }
            ExprKind::Tuple(fields)
                if let [tag, children @ ..] = fields.as_slice()
                    && let ExprKind::Atom(name) = &tag.kind =>
            {
                match (name.as_str(), children) {
                    ("atom", [domain]) => {
                        return Ok((EtfSchema::Atom(self.etf_atoms(domain)?), Type::ATOM));
                    }
                    ("tuple", [fields])
                        if let ExprKind::List { items, tail: None } = &fields.kind =>
                    {
                        let (fields, types): (Vec<_>, Vec<_>) = items
                            .iter()
                            .map(|item| self.etf_schema(item))
                            .collect::<Result<Vec<_>, _>>()?
                            .into_iter()
                            .unzip();
                        return Ok((EtfSchema::Tuple(fields), self.shapes.tuple(types)));
                    }
                    ("list", [element]) => {
                        let (element, ty) = self.etf_schema(element)?;
                        return Ok((
                            EtfSchema::List(Box::new(element)),
                            self.shapes.list(Some(ty)),
                        ));
                    }
                    ("map", [key, value]) => {
                        let (key_schema, key_ty) = self.etf_schema(key)?;
                        if !self.shapes.is_map_key(key_ty) {
                            return Err(self.reject(
                                "EXN-ETF",
                                "an ETF map key needs an exact native key layout",
                                &key.span,
                            ));
                        }
                        let (value_schema, value_ty) = self.etf_schema(value)?;
                        return Ok((
                            EtfSchema::Map {
                                key: Box::new(key_schema),
                                key_type: key_ty,
                                value: Box::new(value_schema),
                            },
                            self.shapes.map(Some((key_ty, value_ty))),
                        ));
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        Err(self.reject(
            "EXN-ETF",
            "unsupported literal ETF schema",
            &expression.span,
        ))
    }

    pub(super) fn etf_output_type(&self, ty: Type) -> bool {
        if self.shapes.recursive_map_body(ty).is_some() {
            return false;
        }
        if let Some(element) = self.shapes.list_element(ty) {
            return element.is_none_or(|element| self.etf_output_type(element));
        }
        match self.shapes.get(ty) {
            Some(Shape::Tuple(fields) | Shape::Union(fields)) => {
                fields.iter().all(|&field| self.etf_output_type(field))
            }
            Some(Shape::Map(fields, _)) => fields.is_none_or(|(key, value)| {
                self.etf_output_type(key) && self.etf_output_type(value)
            }),
            None => matches!(ty, Type::Integer | Type::Binary | Type::Atom(_)),
            _ => false,
        }
    }
}
