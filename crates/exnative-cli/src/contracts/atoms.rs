//! Joining branches can store several atom names in a single native type.
//! Check the names separately without manufacturing dispatch facts.
use super::{Shape, Shapes, SpecType, Type, TypedExpr, ValueScope};

impl SpecType {
    // A tuple expression can contain a computed tag. A member matching
    // that tag must also accept the other fields, including visible signs.
    pub(super) fn accepts_tuple(
        &self,
        items: &[TypedExpr],
        shapes: &Shapes,
        scope: Option<&ValueScope<'_>>,
    ) -> bool {
        let Self::Union { members } = self else {
            return false;
        };
        let accepts = |member: &SpecType, tag: Option<(usize, &str)>| match member {
            Self::Any => true,
            Self::Tuple { fields } if fields.len() == items.len() => fields
                .iter()
                .zip(items)
                .enumerate()
                .all(|(i, (field, item))| {
                    if let Some((index, name)) = tag
                        && i == index
                    {
                        field.covers_name(name)
                    } else {
                        field.accepts_value(item, shapes, scope)
                    }
                }),
            Self::Union { .. } => member.accepts_tuple(items, shapes, scope),
            _ => false,
        };
        members.iter().any(|member| accepts(member, None))
            || items.iter().enumerate().any(|(i, item)| {
                shapes.exact_atoms(item.ty).is_some_and(|names| {
                    names.len() > 1
                        && names.iter().all(|name| {
                            members
                                .iter()
                                .any(|member| accepts(member, Some((i, name))))
                        })
                })
            })
    }

    fn covers_name(&self, actual: &str) -> bool {
        match self {
            Self::Atom | Self::Any => true,
            Self::LiteralAtom { name } => name == actual,
            Self::Union { members } => members.iter().any(|member| member.covers_name(actual)),
            _ => false,
        }
    }

    fn covers_tag(&self, types: &[Type], index: usize, tag: &str, shapes: &Shapes) -> bool {
        match self {
            Self::Tuple { fields } => {
                fields.len() == types.len()
                    && fields[index].covers_name(tag)
                    && fields
                        .iter()
                        .zip(types)
                        .enumerate()
                        .all(|(i, (field, ty))| {
                            i == index
                                || match shapes.exact_atoms(*ty) {
                                    Some(names) => names.iter().any(|name| field.covers_name(name)),
                                    None => field.accepts(*ty, shapes),
                                }
                        })
            }
            Self::Union { members } => members
                .iter()
                .any(|m| m.covers_tag(types, index, tag, shapes)),
            _ => false,
        }
    }

    pub(super) fn covers_atom_alternatives(&self, actual: Type, shapes: &Shapes) -> bool {
        if let Some(names) = shapes.exact_atoms(actual) {
            return names.iter().all(|name| self.covers_name(name));
        }
        // The join has discarded correlations between fields. Every
        // possible name needs at least one compatible row whose other
        // fields overlap the inferred ones. Visible branches are checked
        // separately, before a join can hide a mismatch.
        let Some(Shape::Tuple(types)) = shapes.get(actual) else {
            return false;
        };
        let mut joined = false;
        for (index, ty) in types.iter().enumerate() {
            if let Some(names) = shapes.exact_atoms(*ty)
                && names.len() > 1
            {
                joined = true;
                if !names
                    .iter()
                    .all(|name| self.covers_tag(types, index, name, shapes))
                {
                    return false;
                }
            }
        }
        joined
    }
}
