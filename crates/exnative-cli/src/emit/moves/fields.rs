//! Fields that a value does not have to keep.
//!
//! In `%{state | buffer: state.buffer <> more}` the old state holds the buffer
//! while the longer one is built, so that has to be a copy. But nothing reads the
//! field of the old state any more, as the update replaces it. The state can give
//! the field up once it has been read.

use crate::analysis::{
    ExprKind, MapReplacement, Projection, Replacement, ReplacementOrigin, TypedExpr,
};
use std::collections::{BTreeMap, BTreeSet};

/// A variable, or None for the accumulator of the innermost reduction.
pub(in crate::emit) type Place = Option<u32>;

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(in crate::emit) enum Field {
    /// A key of a map or a struct.
    Name(String),
    /// A position in a tuple, from zero.
    Element(usize),
}

/// The variables that later code needs, each with the fields that it does not
/// need.
#[derive(Clone, Default)]
pub(super) struct Live(BTreeMap<Place, BTreeSet<Field>>);

impl Live {
    /// Needs all of a variable. Returns whether nothing needed any of it.
    pub(super) fn insert(&mut self, place: Place) -> bool {
        self.0.insert(place, BTreeSet::new()).is_none()
    }

    /// Needs a variable apart from some fields.
    pub(super) fn insert_without(&mut self, place: Place, fields: BTreeSet<Field>) {
        self.0.insert(place, fields);
    }

    pub(super) fn remove(&mut self, place: Place) -> Option<BTreeSet<Field>> {
        self.0.remove(&place)
    }

    pub(super) fn contains(&self, place: Place) -> bool {
        self.0.contains_key(&place)
    }

    /// The fields of a variable that later code does not need.
    pub(super) fn unneeded(&self, place: Place) -> BTreeSet<Field> {
        self.0.get(&place).cloned().unwrap_or_default()
    }

    /// Needs a field that nothing needed so far. Returns whether that was so.
    pub(super) fn need_field(&mut self, place: Place, field: &Field) -> bool {
        self.0
            .get_mut(&place)
            .is_some_and(|unneeded| unneeded.remove(field))
    }

    /// Needs what either of two paths does.
    pub(super) fn append(&mut self, other: &Self) {
        for (place, unneeded) in &other.0 {
            self.0
                .entry(*place)
                .and_modify(|fields| fields.retain(|field| unneeded.contains(field)))
                .or_insert_with(|| unneeded.clone());
        }
    }
}

pub(super) fn place_of(expr: &TypedExpr) -> Option<Place> {
    match expr.kind {
        ExprKind::Variable(binding) => Some(Some(binding)),
        ExprKind::ForAccumulator => Some(None),
        _ => None,
    }
}

fn atom_key(key: &TypedExpr) -> Option<Field> {
    match &key.kind {
        ExprKind::Atom(name) if name != "__struct__" => Some(Field::Name(name.clone())),
        _ => None,
    }
}

/// The variable and the field that an expression reads, if that is all that it
/// does.
pub(super) fn field_read(expr: &TypedExpr) -> Option<(&TypedExpr, Field)> {
    let (value, field) = match &expr.kind {
        ExprKind::Project {
            value,
            projection: Projection::TupleElement(index),
        } => (value, Field::Element(*index)),
        ExprKind::Project {
            value,
            projection: Projection::StructField(name),
        }
        | ExprKind::MapField { value, name, .. }
            if name != "__struct__" =>
        {
            (value, Field::Name(name.clone()))
        }
        ExprKind::MapGetRequired { map, key, .. }
        | ExprKind::MapGet {
            map,
            key,
            default: None,
            ..
        } => (map, atom_key(key)?),
        _ => return None,
    };
    place_of(value).map(|_| (&**value, field))
}

/// An expression that is a value with one field replaced.
pub(super) struct Overwrite<'a> {
    pub(super) base: &'a TypedExpr,
    pub(super) field: Field,
    /// The other operands, in their order.
    pub(super) operands: Vec<&'a TypedExpr>,
}

/// Only updates that cannot fail after they have their operands, or that then
/// report the key and not the value. Nobody may see a value without its field.
pub(super) fn overwrite(expr: &TypedExpr) -> Option<Overwrite<'_>> {
    let (base, field, operands) = match &expr.kind {
        ExprKind::MapPut {
            map, key, value, ..
        } => (&**map, atom_key(key)?, vec![&**key, &**value]),
        ExprKind::TupleSet {
            tuple,
            index,
            value,
        } => (&**tuple, Field::Element(*index), vec![&**value]),
        ExprKind::MapReplace(replacement) => {
            let MapReplacement {
                operands: [key, value, map],
                layouts,
                origin,
                ..
            } = &**replacement;
            let is_silent = layouts.iter().all(|layout| match layout {
                Replacement::Struct { fields, tag } => {
                    tag.is_none()
                        && fields
                            .as_ref()
                            .is_some_and(|fields| fields.literal_index.is_some())
                }
                Replacement::Map(_) => *origin == ReplacementOrigin::Syntax,
                Replacement::BadMap | Replacement::Missing => false,
            });
            if !is_silent {
                return None;
            }
            (map, atom_key(key)?, vec![key, value])
        }
        _ => return None,
    };
    Some(Overwrite {
        base,
        field,
        operands,
    })
}

/// The fields that the body of a case replaces in one of its subjects, if that
/// is the only way in which it uses the subject.
pub(super) fn replaced_in_subject(body: &TypedExpr, subject: usize) -> Option<BTreeSet<Field>> {
    let mut fields = BTreeSet::new();
    let mut value = body;
    while let Some(update) = overwrite(value) {
        let mut reads = false;
        for operand in update.operands {
            operand.walk(&mut |expr| {
                reads |= matches!(&expr.kind, ExprKind::CaseValue { subject: read, .. } if *read == subject);
                reads |= matches!(expr.kind, ExprKind::Case { .. });
            });
        }
        if reads {
            return None;
        }
        fields.insert(update.field);
        value = update.base;
    }
    let is_subject = matches!(
        &value.kind,
        ExprKind::CaseValue { subject: read, steps } if *read == subject && steps.is_empty()
    );
    (is_subject && !fields.is_empty()).then_some(fields)
}
