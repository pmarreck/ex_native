use super::{Repr, Shape, Shapes, Type, TypeKey};
use std::collections::{BTreeMap, BTreeSet};

impl Shapes {
    pub fn inspect_layouts(
        &self,
        ty: Type,
        layouts: &mut BTreeMap<Repr, Type>,
        sorted_maps: bool,
        custom: &mut impl FnMut(Type) -> bool,
    ) -> bool {
        self.inspect_type(ty, layouts, sorted_maps, custom, &mut BTreeSet::new())
    }

    fn inspect_type(
        &self,
        ty: Type,
        layouts: &mut BTreeMap<Repr, Type>,
        sorted_maps: bool,
        custom: &mut impl FnMut(Type) -> bool,
        checked: &mut BTreeSet<TypeKey>,
    ) -> bool {
        // Emit one renderer per storage layout. Validate every distinct
        // type, since nested maps can share storage but differ in whether
        // their keys can include __struct__.
        if !checked.insert(ty.canonical_key()) {
            return true;
        }
        layouts.insert(self.repr(ty), ty);
        if custom(ty) {
            return true;
        }
        let mut inspect = |field| self.inspect_type(field, layouts, sorted_maps, custom, checked);
        match self.get(ty) {
            Some(Shape::Tuple(fields) | Shape::Union(fields)) => {
                fields.iter().all(|&field| inspect(field))
            }
            Some(
                Shape::List(Some(element))
                | Shape::ListPrefix { element, .. }
                | Shape::RecursiveList(element),
            ) => inspect(*element),
            Some(Shape::ImproperCons { .. }) => {
                let (heads, tail) = self.cons_prefix(ty);
                heads.into_iter().chain([tail]).all(inspect)
            }
            Some(Shape::ImproperList { item, terminal }) => inspect(*item) && inspect(*terminal),
            Some(Shape::Map(None, _)) => true,
            Some(Shape::Map(Some((key, value)), _))
                if (!sorted_maps
                    || self.is_inspect_sort_key(*key)
                    || self.has_distinct_float_keys(ty))
                    && self.excludes_struct_tag(ty) =>
            {
                inspect(*key) && inspect(*value)
            }
            Some(Shape::Struct { .. })
                if (self.has_iso_inspection(ty)
                    && (self.iso_date_inspection_fields(ty).is_some()
                        || self.iso_time_inspection_fields(ty).is_some()
                        || self.iso_naive_datetime_inspection_fields(ty).is_some()
                        || self.iso_datetime_inspection_fields(ty).is_some()))
                    || self.version_requirement_source(ty).is_some() =>
            {
                true
            }
            Some(Shape::Struct { fields, .. })
                if let Some(order) = self.version_inspection_fields(ty) =>
            {
                order.into_iter().all(|index| inspect(fields[index].1))
            }
            Some(Shape::Struct { module, fields, .. }) if module == "Elixir.Range" => {
                fields.len() == 3
                    && fields
                        .iter()
                        .zip(["first", "last", "step"])
                        .all(|((name, ty), field)| name == field && ty.is_integer())
                    && inspect(Type::Integer)
            }
            Some(Shape::Struct { module, .. }) if module == "Elixir.Stream" => self
                .inspected_sources(ty)
                .is_some_and(|sources| sources.into_iter().all(inspect)),
            Some(Shape::RegexProgram) => true,
            Some(Shape::Struct { .. }) if self.is_jit_regex(ty) => true,
            Some(Shape::Struct { fields, .. })
                if let Some([_, options]) = self.regex_inspection_fields(ty) =>
            {
                inspect(fields[options].1)
            }
            Some(Shape::Struct { module, fields, .. })
                if let Some(inspection) = self.struct_inspection(module) =>
            {
                fields
                    .iter()
                    .filter(|(field, _)| inspection.shows(field))
                    .all(|(field, ty)| inspection.labels.contains_key(field) && inspect(*ty))
            }
            Some(Shape::List(None)) => true,
            Some(Shape::ActorPid | Shape::ActorReference | Shape::RawFile { .. }) => true,
            Some(
                Shape::Closure { .. }
                | Shape::Function { remote: false, .. }
                | Shape::StreamIterate { .. }
                | Shape::StreamUnfold { .. }
                | Shape::StreamResource { .. },
            ) => true,
            Some(Shape::Function { remote: true, .. }) => self.function_inspection(ty).is_some(),
            None if ty.is_binary_list() => inspect(Type::Binary),
            _ => ty.comparison_rank().is_some(),
        }
    }
}

impl Shapes {
    // A struct requires the specific key __struct__ and an atom value
    // at that key. A map with a numeric __struct__ field stays ordinary
    // when a different field gets an atom. This cannot establish the presence
    // or absence of a particular field.
    pub(crate) fn excludes_struct_tag(&self, ty: Type) -> bool {
        let has_atom = |value: &Type| self.alternatives(value).iter().any(|t| t.is_atom());
        self.alternatives(&ty).iter().all(|&member| match self.get(member) {
            Some(Shape::Map(None, _)) => true,
            Some(Shape::Map(Some((key, value)), fields)) => {
                !has_atom(value)
                    || !self.alternatives(key).iter().any(|&k| {
                        k.is_atom() && self.can_be_atom(k, "__struct__")
                    })
                    || fields.as_ref().is_some_and(|fields| {
                        fields.get("__struct__").is_none_or(|v| !has_atom(v))
                    })
                    || matches!(member, Type::Shape(index) if self.shapes[index.0].no_struct_tag)
            }
            _ => false,
        })
    }
}
