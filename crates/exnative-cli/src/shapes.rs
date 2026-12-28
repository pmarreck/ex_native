mod atoms;
pub use atoms::AtomSet;
mod inspection;
mod join;
mod key;
mod mailbox;
mod recursive_cons;
mod recursive_tuple;
pub(crate) use key::TypeKey;
mod repr;
mod stream_inspection;
pub(crate) use repr::Repr;
pub use stream_inspection::{
    EMPTY_AT_ZERO, SOURCE_FIELD, STAGES_FIELD, StreamFields, WHOLE_AT_ZERO,
};

use crate::analysis::{FunctionId, Type};
use crate::wire::StructInspection;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

// The pinned runtime enumerates these fixed heap-limit keys in lexical
// order. This also permits inspecting them inside default process info.
pub const HEAP_LIMIT_KEYS: [&str; 4] = ["error_logger", "include_shared_binaries", "kill", "size"];

#[derive(Clone, Copy, Eq, PartialEq)]
enum EncodedTerm {
    MapKey,
    Ets,
    PortableHash,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Shape<T = Type> {
    Union(Vec<T>),
    Tuple(Vec<T>),
    List(Option<T>),
    RecursiveList(T),
    ImproperCons {
        head: T,
        tail: T,
    },
    ImproperList {
        item: T,
        terminal: T,
    },
    ListPrefix {
        element: T,
        facts: ListFacts<T>,
    },
    // The second component describes field types if present. A map
    // can keep its layout after an entry has been removed.
    Map(Option<(T, T)>, Option<BTreeMap<String, T>>),
    Function {
        id: FunctionId,
        remote: bool,
        module_atom: Option<String>,
    },
    Closure {
        id: FunctionId,
        captures: Vec<T>,
        captures_after_arguments: bool,
        literal_captures: BTreeMap<usize, String>,
    },
    RegexProgram,
    BinaryPatternReference,
    ActorPid,
    ActorReference,
    TcpSocket,
    RawFile {
        binary: bool,
    },
    UdpSocket,
    ForeignHandle(String),
    StreamIterate {
        initial: T,
        next: T,
    },
    StreamUnfold {
        initial: T,
        next: T,
    },
    StreamResource {
        start: T,
        next: T,
        after: T,
    },
    Struct {
        module: String,
        fields: Vec<(String, T)>,
        declaration_order: Vec<usize>,
    },
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct ListFacts<T = Type> {
    pub head: Vec<T>,
    pub rest: Option<T>,
}

impl ListFacts {
    pub fn field(&self, index: usize) -> Option<Type> {
        self.head.get(index).copied().or(self.rest)
    }

    pub fn after(&self, length: usize) -> Self {
        Self {
            head: self.head.iter().skip(length).copied().collect(),
            rest: self.rest,
        }
    }
}

#[derive(Default)]
pub struct Shapes {
    atoms: atoms::AtomSets,
    parameters: BTreeMap<Repr, Type>,
    mailbox: mailbox::Mailbox,
    storage: repr::Storage,
    shapes: Vec<ShapeLayout>,
    ids: BTreeMap<ShapeLayout<TypeKey>, usize>,
    recursive_tuple_fields: BTreeMap<TypeKey, (usize, Type)>,
    recursive_cons_unions: BTreeMap<(TypeKey, TypeKey), Type>,
    recursive_maps: BTreeMap<TypeKey, Type>,
    recursive_actor_exit: Option<(Type, Type)>,
    recursive_source_stack: Option<(Type, Type)>,
    struct_inspections: BTreeMap<String, StructInspection>,
    /// Structs with an Inspect implementation in the program, which may
    /// leave out what must not be shown.
    own_inspections: BTreeSet<String>,
    function_metadata: BTreeMap<TypeKey, FunctionMetadata>,
}

#[derive(Default)]
struct FunctionMetadata {
    inspection: Option<String>,
    module_atom: Option<String>,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ConfiguredField {
    pub name: String,
    pub app: String,
    pub key: String,
    pub offset: usize,
}

pub(super) type StartTargets = BTreeSet<(String, String, usize)>;

pub(crate) type ConfiguredFields = std::sync::Arc<[ConfiguredField]>;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct ShapeLayout<T = Type> {
    shape: Shape<T>,
    first_tuple_atom: Option<String>,
    // A union alternative may have a known set of first tuple elements.
    // These facts constrain the alternative without changing its storage.
    tuple_tags: BTreeMap<TypeKey, BTreeSet<String>>,
    // Exact targets from child start tuples. These refine values only.
    start_targets: Option<Arc<StartTargets>>,
    io_scan_callback: Option<(String, String)>,
    // Keep literal map fields distinct when they carry a configured list
    // through storage. A new map layout starts without the old evidence.
    configured_fields: Option<ConfiguredFields>,
    recursive_map: Option<Box<RecursiveMapKey>>,
    // Retain the ISO inspection proof without changing the runtime struct fields.
    iso_inspection: bool,
    distinct_float_keys: bool,
    // A map can keep this proof when its alternatives have different field sets.
    no_struct_tag: bool,
    // Set after maps:remove/maps:take so known field types narrow a hit
    // without claiming the key is guaranteed present.
    partial_fields: bool,
    // Whether a socket is an IPv6 one, which decides the addresses that it
    // reports. The sockets of both families share one Rust type.
    ipv6_socket: bool,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct RecursiveMapKey {
    source: FunctionId,
    arguments: Vec<TypeKey>,
    field: usize,
}

/// Semantic index. Only a storage index may be printed as a Rust name.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct ShapeId(usize);

impl Shapes {
    pub(crate) fn with_modules<'a>(modules: impl Iterator<Item = &'a str>) -> Self {
        Self {
            atoms: atoms::AtomSets::compiled(modules),
            ..Self::default()
        }
    }

    pub fn get(&self, ty: Type) -> Option<&Shape> {
        if let Some(body) = self
            .recursive_actor_exit_body(ty)
            .or_else(|| self.recursive_source_stack_body(ty))
        {
            return self.get(body);
        }
        match ty {
            Type::Shape(id) => {
                let layout = &self.shapes[id.0];
                if layout.recursive_map.is_some() {
                    return self
                        .recursive_maps
                        .get(&ty.canonical_key())
                        .and_then(|&body| self.get(body));
                }
                Some(&layout.shape)
            }
            _ => None,
        }
    }

    pub fn reserve_recursive_actor_exit(&mut self, body: Type) -> Type {
        // Ordinary unions are nonempty. This slot holds the recursive name
        // independently of the alternatives discovered during refinement.
        let slot = self.intern(Shape::Union(Vec::new()));
        self.bind_recursive_actor_exit(slot, body);
        slot
    }

    pub fn bind_recursive_actor_exit(&mut self, slot: Type, body: Type) {
        assert_ne!(
            slot.canonical_key(),
            body.canonical_key(),
            "the exit slot must have a concrete body"
        );
        self.recursive_actor_exit = Some((slot, body));
    }

    pub fn recursive_actor_exit_body(&self, ty: Type) -> Option<Type> {
        self.recursive_actor_exit
            .and_then(|(slot, body)| (slot.canonical_key() == ty.canonical_key()).then_some(body))
    }

    pub fn reserve_recursive_source_stack(&mut self, body: Type) -> Type {
        let Type::Shape(index) = body else {
            unreachable!("a source stack has a list shape");
        };
        let slot = Type::Shape(ShapeId(self.shapes.len()));
        // Give the recursive stack a distinct identity from the interned list.
        self.storage.reserve(self.shapes.len());
        self.shapes.push(self.shapes[index.0].clone());
        self.bind_recursive_source_stack(slot, body);
        slot
    }

    pub fn bind_recursive_source_stack(&mut self, slot: Type, body: Type) {
        assert_ne!(
            slot.canonical_key(),
            body.canonical_key(),
            "a recursive source stack needs its concrete list body"
        );
        self.recursive_source_stack = Some((slot, body));
    }

    pub fn recursive_source_stack_body(&self, ty: Type) -> Option<Type> {
        self.recursive_source_stack
            .and_then(|(slot, body)| (slot.canonical_key() == ty.canonical_key()).then_some(body))
    }

    pub fn layout_contains(&self, root: Type, field: Type) -> bool {
        self.layout_reaches(root, |ty| ty.canonical_key() == field.canonical_key())
    }

    fn collect_superset_additions(
        &self,
        candidate: Type,
        earlier: &[Type],
        additions: &mut BTreeSet<TypeKey>,
    ) {
        if let Some(Shape::Union(members)) = self.get(candidate)
            && earlier.iter().all(|member| {
                members
                    .iter()
                    .any(|ty| ty.canonical_key() == member.canonical_key())
            })
        {
            additions.extend(
                members
                    .iter()
                    .map(|ty| ty.canonical_key())
                    .filter(|key| !earlier.iter().any(|ty| ty.canonical_key() == *key)),
            );
        }
    }

    pub fn union_superset_additions(
        &self,
        candidate: Type,
        earlier: Type,
    ) -> impl Iterator<Item = Type> + use<> {
        let earlier = self.alternatives(&earlier);
        let mut additions = BTreeSet::new();
        if earlier.len() > 1 {
            self.collect_superset_additions(candidate, earlier, &mut additions);
        }
        additions.into_iter().map(TypeKey::ty)
    }

    pub fn wrapped_union_additions(
        &self,
        root: Type,
        earlier: Type,
    ) -> impl Iterator<Item = Type> + use<> {
        let earlier = self.alternatives(&earlier);
        let mut additions = BTreeSet::new();
        if earlier.len() > 1 {
            self.layout_reaches(root, |ty| {
                if ty.canonical_key() != root.canonical_key() {
                    self.collect_superset_additions(ty, earlier, &mut additions);
                }
                false
            });
        }
        additions.into_iter().map(TypeKey::ty)
    }

    pub fn reserve_recursive_map(
        &mut self,
        source: FunctionId,
        arguments: Vec<Type>,
        field: usize,
    ) -> Type {
        self.intern_layout(ShapeLayout {
            shape: Shape::Map(None, None),
            first_tuple_atom: None,
            tuple_tags: BTreeMap::new(),
            start_targets: None,
            io_scan_callback: None,
            configured_fields: None,
            recursive_map: Some(Box::new(RecursiveMapKey {
                source,
                arguments: arguments.into_iter().map(Type::canonical_key).collect(),
                field,
            })),
            iso_inspection: false,
            distinct_float_keys: false,
            no_struct_tag: false,
            partial_fields: false,
            ipv6_socket: false,
        })
    }

    pub fn bind_recursive_map(&mut self, variable: Type, body: Type) -> bool {
        if variable.canonical_key() == body.canonical_key()
            || self.recursive_maps.contains_key(&body.canonical_key())
            || !matches!(self.get(body), Some(Shape::Map(..)))
        {
            return false;
        }
        self.recursive_maps.insert(variable.canonical_key(), body);
        true
    }

    pub fn clear_recursive_maps(&mut self) {
        self.recursive_maps.clear();
    }

    pub fn recursive_map_body(&self, variable: Type) -> Option<Type> {
        self.recursive_maps.get(&variable.canonical_key()).copied()
    }

    pub fn has_recursive_map_slots(&self) -> bool {
        self.shapes
            .iter()
            .any(|layout| layout.recursive_map.is_some())
    }

    pub fn reaches_unbound_recursive_map(&self, ty: Type) -> bool {
        self.layout_reaches(ty, |ty| {
            matches!(ty, Type::Shape(id) if self.shapes[id.0].recursive_map.is_some())
                && !self.recursive_maps.contains_key(&ty.canonical_key())
        })
    }

    pub fn foreign_handle(&mut self, tag: &str) -> Type {
        self.intern(Shape::ForeignHandle(tag.into()))
    }

    pub fn contains_foreign_handle(&self, ty: Type) -> bool {
        self.layout_reaches(ty, |ty| {
            matches!(self.get(ty), Some(Shape::ForeignHandle(_)))
        })
    }

    fn layout_reaches(&self, root: Type, predicate: impl FnMut(Type) -> bool) -> bool {
        self.walk_layout(root, predicate, false)
    }

    pub(crate) fn contains_call_frame(&self, root: Type, frame: Type) -> bool {
        self.walk_layout(root, |ty| ty.canonical_key() == frame.canonical_key(), true)
    }

    fn walk_layout(
        &self,
        root: Type,
        mut predicate: impl FnMut(Type) -> bool,
        stop_at_exit: bool,
    ) -> bool {
        let mut pending = vec![root];
        let mut visited = BTreeSet::new();
        while let Some(ty) = pending.pop() {
            if !visited.insert(ty.canonical_key()) {
                continue;
            }
            if predicate(ty) {
                return true;
            }
            if stop_at_exit && self.recursive_actor_exit_body(ty).is_some() {
                continue;
            }
            match self.get(ty) {
                Some(
                    Shape::Union(fields)
                    | Shape::Tuple(fields)
                    | Shape::Closure {
                        captures: fields, ..
                    },
                ) => pending.extend(fields),
                Some(Shape::Struct { fields, .. }) => {
                    pending.extend(fields.iter().map(|(_, ty)| ty))
                }
                Some(
                    Shape::Map(Some((key, value)), _)
                    | Shape::ImproperCons {
                        head: key,
                        tail: value,
                    }
                    | Shape::ImproperList {
                        item: key,
                        terminal: value,
                    },
                ) => pending.extend([*key, *value]),
                Some(
                    Shape::List(Some(element))
                    | Shape::ListPrefix { element, .. }
                    | Shape::RecursiveList(element),
                ) => pending.push(*element),
                Some(
                    Shape::StreamIterate { initial, next } | Shape::StreamUnfold { initial, next },
                ) => pending.extend([*initial, *next]),
                Some(Shape::StreamResource { start, next, after }) => {
                    pending.extend([*start, *next, *after])
                }
                Some(
                    Shape::ActorPid
                    | Shape::ActorReference
                    | Shape::TcpSocket
                    | Shape::RawFile { .. }
                    | Shape::UdpSocket
                    | Shape::Function { .. }
                    | Shape::List(None)
                    | Shape::Map(None, _)
                    | Shape::RegexProgram
                    | Shape::BinaryPatternReference
                    | Shape::ForeignHandle(_),
                )
                | None => {}
            }
        }
        false
    }

    pub fn alternatives<'a>(&'a self, ty: &'a Type) -> &'a [Type] {
        match self.get(*ty) {
            Some(Shape::Union(types)) => types,
            _ => std::slice::from_ref(ty),
        }
    }

    pub fn function_arity(&self, ty: Type) -> Option<usize> {
        match self.get(ty) {
            Some(Shape::Function { id, .. }) => Some(id.arity),
            Some(Shape::Closure { id, captures, .. }) => Some(id.arity - captures.len()),
            Some(
                Shape::StreamIterate { .. }
                | Shape::StreamUnfold { .. }
                | Shape::StreamResource { .. },
            ) => Some(2),
            _ => None,
        }
    }

    pub fn is_scalar(&self, ty: Type) -> bool {
        self.alternatives(&ty)
            .iter()
            .all(|ty| ty.comparison_rank().is_some())
    }

    /// Whether values of `ty` have a term order that native comparison can
    /// compute: numbers, atoms and bitstrings, and tuples, proper lists and
    /// unions of such values. Maps, functions and processes have a place in
    /// Erlang's term order too, but comparing two of them is not native yet.
    pub fn is_orderable(&self, ty: Type) -> bool {
        self.orderable(ty, &mut BTreeSet::new())
    }

    fn orderable(&self, ty: Type, seen: &mut BTreeSet<TypeKey>) -> bool {
        if self.is_scalar(ty) {
            return true;
        }
        // A recursive type is orderable if the rest of it is.
        if !seen.insert(ty.canonical_key()) {
            return true;
        }
        match self.get(ty) {
            Some(Shape::Union(members)) => {
                members.iter().all(|&member| self.orderable(member, seen))
            }
            Some(Shape::Tuple(fields)) => fields.iter().all(|&field| self.orderable(field, seen)),
            Some(Shape::List(element)) => {
                element.is_none_or(|element| self.orderable(element, seen))
            }
            Some(Shape::Map(entries, _)) => entries.is_none_or(|(key, value)| {
                self.orderable(key, seen) && self.orderable(value, seen)
            }),
            Some(Shape::Struct { fields, .. }) => {
                fields.iter().all(|&(_, field)| self.orderable(field, seen))
            }
            Some(Shape::ActorPid) => true,
            _ => false,
        }
    }

    pub fn register_struct_inspection(&mut self, module: &str, inspection: StructInspection) {
        self.struct_inspections
            .entry(module.to_owned())
            .or_insert(inspection);
    }

    pub fn register_own_inspection(&mut self, module: String) {
        self.own_inspections.insert(module);
    }

    pub fn has_own_inspection(&self, module: &str) -> bool {
        self.own_inspections.contains(module)
    }

    pub fn struct_inspection(&self, module: &str) -> Option<&StructInspection> {
        self.struct_inspections.get(module)
    }

    pub fn register_function_metadata(
        &mut self,
        ty: Type,
        inspection: Option<&str>,
        module_atom: Option<&str>,
    ) -> bool {
        if inspection.is_none() && module_atom.is_none() {
            return true;
        }
        let metadata = self
            .function_metadata
            .entry(ty.canonical_key())
            .or_default();
        for (field, value) in [
            (&mut metadata.inspection, inspection),
            (&mut metadata.module_atom, module_atom),
        ] {
            if let Some(value) = value
                && field.get_or_insert_with(|| value.to_owned()).as_str() != value
            {
                return false;
            }
        }
        true
    }

    pub fn function_inspection(&self, ty: Type) -> Option<&str> {
        self.function_metadata
            .get(&ty.canonical_key())?
            .inspection
            .as_deref()
    }

    pub fn function_module(&self, ty: Type) -> Option<&str> {
        self.function_metadata
            .get(&ty.canonical_key())?
            .module_atom
            .as_deref()
    }

    pub fn is_jit_regex(&self, ty: Type) -> bool {
        matches!(self.get(ty), Some(Shape::Struct { module, fields, .. })
            if module == "Elixir.ExNative.Regex"
                && matches!(fields.as_slice(), [(name, field)]
                    if name == "program" && matches!(self.get(*field), Some(Shape::RegexProgram))))
    }

    pub fn regex_inspection_fields(&self, ty: Type) -> Option<[usize; 2]> {
        let Shape::Struct { module, fields, .. } = self.get(ty)? else {
            return None;
        };
        if module != "Elixir.Regex" {
            return None;
        }
        let source = fields
            .iter()
            .position(|(name, ty)| name == "source" && ty.is_binary())?;
        let options = fields
            .iter()
            .position(|(name, ty)| name == "opts" && self.list_element(*ty).is_some())?;
        Some([source, options])
    }

    /// Whether each value of this layout is known to have fields that
    /// `Calendar.ISO` can print.
    pub fn has_iso_inspection(&self, ty: Type) -> bool {
        matches!(ty, Type::Shape(id) if self.shapes[id.0].iso_inspection)
    }

    fn iso_inspection_fields(&self, ty: Type, expected_module: &str) -> Option<&[(String, Type)]> {
        let Type::Shape(id) = ty else {
            return None;
        };
        let Shape::Struct { module, fields, .. } = &self.shapes[id.0].shape else {
            return None;
        };
        (module == expected_module
            && fields
                .first()
                .is_some_and(|(name, ty)| name == "calendar" && ty.is_atom()))
        .then_some(fields.as_slice())
    }

    pub fn iso_date_inspection_fields(&self, ty: Type) -> Option<[usize; 3]> {
        let [_, day, month, year] = self.iso_inspection_fields(ty, "Elixir.Date")? else {
            return None;
        };
        Self::has_iso_date_fields([day, month, year]).then_some([3, 2, 1])
    }

    fn has_iso_date_fields([day, month, year]: [&(String, Type); 3]) -> bool {
        day.0 == "day"
            && day.1.is_integer()
            && month.0 == "month"
            && month.1.is_integer()
            && year.0 == "year"
            && year.1.is_integer()
    }

    pub fn iso_time_inspection_fields(&self, ty: Type) -> Option<[usize; 4]> {
        let [_, hour, microsecond, minute, second] =
            self.iso_inspection_fields(ty, "Elixir.Time")?
        else {
            return None;
        };
        self.has_iso_time_fields([hour, minute, second, microsecond])
            .then_some([1, 3, 4, 2])
    }

    fn has_iso_time_fields(
        &self,
        [hour, minute, second, microsecond]: [&(String, Type); 4],
    ) -> bool {
        let Some(Shape::Tuple(parts)) = self.get(microsecond.1) else {
            return false;
        };
        hour.0 == "hour"
            && hour.1.is_integer()
            && microsecond.0 == "microsecond"
            && parts.len() == 2
            && parts.iter().all(|ty| ty.is_integer())
            && minute.0 == "minute"
            && minute.1.is_integer()
            && second.0 == "second"
            && second.1.is_integer()
    }

    pub fn iso_naive_datetime_inspection_fields(
        &self,
        ty: Type,
    ) -> Option<([usize; 3], [usize; 4])> {
        let [_, day, hour, microsecond, minute, month, second, year] =
            self.iso_inspection_fields(ty, "Elixir.NaiveDateTime")?
        else {
            return None;
        };
        (Self::has_iso_date_fields([day, month, year])
            && self.has_iso_time_fields([hour, minute, second, microsecond]))
        .then_some(([7, 5, 1], [2, 4, 6, 3]))
    }

    pub fn iso_datetime_inspection_fields(
        &self,
        ty: Type,
    ) -> Option<([usize; 3], [usize; 4], [usize; 4])> {
        let [
            _,
            day,
            hour,
            microsecond,
            minute,
            month,
            second,
            std_offset,
            time_zone,
            utc_offset,
            year,
            zone_abbr,
        ] = self.iso_inspection_fields(ty, "Elixir.DateTime")?
        else {
            return None;
        };
        (Self::has_iso_date_fields([day, month, year])
            && self.has_iso_time_fields([hour, minute, second, microsecond])
            && std_offset.0 == "std_offset"
            && std_offset.1.is_integer()
            && time_zone.0 == "time_zone"
            && time_zone.1.is_binary()
            && utc_offset.0 == "utc_offset"
            && utc_offset.1.is_integer()
            && zone_abbr.0 == "zone_abbr"
            && zone_abbr.1.is_binary())
        .then_some(([10, 5, 1], [2, 4, 6, 3], [8, 11, 9, 7]))
    }

    pub fn version_inspection_fields(&self, ty: Type) -> Option<[usize; 5]> {
        let Shape::Struct { module, fields, .. } = self.get(ty)? else {
            return None;
        };
        if module != "Elixir.Version" {
            return None;
        }
        let [build, major, minor, patch, pre] = fields.as_slice() else {
            return None;
        };
        let version_number = |ty| {
            self.alternatives(&ty)
                .iter()
                .all(|ty| matches!(ty, Type::Integer | Type::Atom(_)))
        };
        (build.0 == "build"
            && self
                .alternatives(&build.1)
                .iter()
                .all(|ty| matches!(ty, Type::Atom(_) | Type::Binary))
            && major.0 == "major"
            && version_number(major.1)
            && minor.0 == "minor"
            && version_number(minor.1)
            && patch.0 == "patch"
            && version_number(patch.1)
            && pre.0 == "pre"
            && self.alternatives(&pre.1).iter().all(|&ty| {
                self.list_element(ty).is_some_and(|element| {
                    element.is_none_or(|ty| {
                        self.alternatives(&ty)
                            .iter()
                            .all(|ty| matches!(ty, Type::Integer | Type::Binary))
                    })
                })
            }))
        .then_some([1, 2, 3, 4, 0])
    }

    pub fn version_requirement_source(&self, ty: Type) -> Option<usize> {
        let Shape::Struct { module, fields, .. } = self.get(ty)? else {
            return None;
        };
        let [lexed, source] = fields.as_slice() else {
            return None;
        };
        (module == "Elixir.Version.Requirement"
            && lexed.0 == "lexed"
            && source.0 == "source"
            && source.1.is_binary())
        .then_some(1)
    }

    pub fn is_inspect_sort_key(&self, ty: Type) -> bool {
        if self.is_mailbox_slot(ty) {
            return false;
        }
        // Elixir sorts whole entries with ordinary term ordering. These key
        // layouts agree with exact map order and no two distinct keys tie.
        match self.get(ty) {
            Some(Shape::Tuple(fields) | Shape::Union(fields)) => {
                fields.iter().all(|&field| self.is_inspect_sort_key(field))
            }
            Some(Shape::List(element)) => {
                element.is_none_or(|element| self.is_inspect_sort_key(element))
            }
            Some(Shape::ListPrefix { element, .. } | Shape::RecursiveList(element)) => {
                self.is_inspect_sort_key(*element)
            }
            Some(Shape::ImproperCons { head, tail }) => {
                self.is_inspect_sort_key(*head) && self.is_inspect_sort_key(*tail)
            }
            Some(Shape::ImproperList { item, terminal }) => {
                self.is_inspect_sort_key(*item) && self.is_inspect_sort_key(*terminal)
            }
            _ => matches!(
                ty,
                Type::Atom(_) | Type::Integer | Type::Binary | Type::BinaryList | Type::Bitstring
            ),
        }
    }

    pub(crate) fn has_distinct_float_keys(&self, ty: Type) -> bool {
        matches!(ty, Type::Shape(id) if self.shapes[id.0].distinct_float_keys)
    }

    pub fn is_map_key(&self, ty: Type) -> bool {
        self.is_encoded_term(ty, EncodedTerm::MapKey)
    }

    pub fn is_ets_term(&self, ty: Type) -> bool {
        self.is_encoded_term(ty, EncodedTerm::Ets)
    }

    pub fn is_portable_hash_term(&self, ty: Type) -> bool {
        self.is_encoded_term(ty, EncodedTerm::PortableHash)
    }

    fn is_encoded_term(&self, ty: Type, kind: EncodedTerm) -> bool {
        self.encodable(ty, kind, &mut BTreeSet::new())
    }

    fn encodable(&self, ty: Type, kind: EncodedTerm, seen: &mut BTreeSet<TypeKey>) -> bool {
        if self.is_mailbox_slot(ty) {
            // Map keys and ETS records use the same generated encoder.
            // It has one function per layout, so a back edge can call
            // that function again on a smaller value at runtime.
            if kind == EncodedTerm::PortableHash || !self.is_server_storage(ty) {
                return false;
            }
            if !seen.insert(ty.canonical_key()) {
                return true;
            }
        }
        match self.get(ty) {
            Some(Shape::Map(fields, _)) if kind != EncodedTerm::MapKey => {
                fields.is_none_or(|(key, value)| {
                    self.encodable(key, kind, seen) && self.encodable(value, kind, seen)
                })
            }
            Some(Shape::Union(members) | Shape::Tuple(members)) => members
                .iter()
                .all(|&member| self.encodable(member, kind, seen)),
            Some(Shape::List(element)) => {
                element.is_none_or(|element| self.encodable(element, kind, seen))
            }
            Some(Shape::ListPrefix { element, .. } | Shape::RecursiveList(element)) => {
                self.encodable(*element, kind, seen)
            }
            Some(Shape::ImproperCons { head, tail }) => {
                self.encodable(*head, kind, seen) && self.encodable(*tail, kind, seen)
            }
            Some(Shape::ImproperList { item, terminal }) => {
                self.encodable(*item, kind, seen) && self.encodable(*terminal, kind, seen)
            }
            Some(Shape::ActorPid) => true,
            Some(Shape::ActorReference) => matches!(kind, EncodedTerm::MapKey | EncodedTerm::Ets),
            Some(Shape::BinaryPatternReference) => kind == EncodedTerm::Ets,
            Some(Shape::Function {
                remote: true,
                module_atom: Some(_),
                ..
            }) => kind == EncodedTerm::Ets,
            _ => ty.is_binary_list() || ty.comparison_rank().is_some(),
        }
    }

    pub fn uses_encoded_keys(&self, ty: Type) -> bool {
        !self
            .alternatives(&ty)
            .iter()
            .all(|&ty| self.is_fixed_key(ty, false))
    }

    fn is_fixed_key(&self, ty: Type, allow_bitstring: bool) -> bool {
        match self.get(ty) {
            Some(Shape::Tuple(fields)) => {
                fields.len() <= 12
                    && fields
                        .iter()
                        .all(|&ty| self.is_fixed_key(ty, allow_bitstring))
            }
            _ => ty.comparison_rank().is_some() && (allow_bitstring || !ty.is_bitstring_type()),
        }
    }

    // Key equality is independent of a list's element layout, the
    // representation of a bit sequence, and the path through a union.
    pub fn map_keys_overlap(&self, left: Type, right: Type) -> bool {
        self.key_overlap(left, right, Self::alternatives_overlap)
    }

    /// A generated lookup or equality helper serves all values of a layout.
    /// Its first caller cannot constrain later callers to the same atom set.
    pub fn map_key_layouts_overlap(&self, left: Type, right: Type) -> bool {
        self.key_overlap(left, right, Self::same_repr)
    }

    fn key_overlap(
        &self,
        left: Type,
        right: Type,
        compatible: fn(&Self, Type, Type) -> bool,
    ) -> bool {
        if compatible(self, left, right) {
            return true;
        }
        match (self.get(left), self.get(right)) {
            (Some(Shape::Union(members)), _) => members
                .iter()
                .any(|&ty| self.key_overlap(ty, right, compatible)),
            (_, Some(Shape::Union(members))) => members
                .iter()
                .any(|&ty| self.key_overlap(left, ty, compatible)),
            (Some(Shape::Tuple(left)), Some(Shape::Tuple(right))) => {
                left.len() == right.len()
                    && left
                        .iter()
                        .zip(right)
                        .all(|(&a, &b)| self.key_overlap(a, b, compatible))
            }
            (
                Some(Shape::ImproperCons { .. } | Shape::ImproperList { .. }),
                Some(Shape::ImproperCons { .. } | Shape::ImproperList { .. }),
            ) => true,
            (left_shape, right_shape) => {
                let proper = |ty: Type, shape: Option<&Shape>| {
                    ty.is_binary_list()
                        || matches!(
                            shape,
                            Some(
                                Shape::List(_) | Shape::ListPrefix { .. } | Shape::RecursiveList(_)
                            )
                        )
                };
                (left.is_bit_sequence() && right.is_bit_sequence())
                    || (proper(left, left_shape) && proper(right, right_shape))
            }
        }
    }

    // lists:keyfind ignores terms without a first tuple element.
    // Keep opaque native representations out of this proof.
    pub(crate) fn lacks_tuple_key(&self, ty: Type) -> bool {
        match self.get(ty) {
            None => ty.comparison_rank().is_some() || ty.is_binary_list(),
            Some(Shape::Tuple(items)) => items.is_empty(),
            Some(
                Shape::List(_)
                | Shape::ListPrefix { .. }
                | Shape::ImproperList { .. }
                | Shape::ImproperCons { .. }
                | Shape::RecursiveList(_)
                | Shape::Map(..)
                | Shape::Struct { .. }
                | Shape::Function { .. }
                | Shape::Closure { .. }
                | Shape::ActorPid
                | Shape::ActorReference,
            ) => true,
            _ => false,
        }
    }

    pub fn is_list_domain(&self, ty: Type) -> bool {
        self.alternatives(&ty)
            .iter()
            .all(|member| self.list_element(*member).is_some())
    }

    pub fn is_chardata(&self, ty: Type) -> bool {
        // This fast path emits a finite conversion for each nesting level.
        // Recursive layouts need the general Unicode conversion path.
        if self.is_cons_slot(ty) {
            return false;
        }
        match self.get(ty) {
            Some(Shape::Union(types)) => types.iter().all(|ty| self.is_chardata(*ty)),
            Some(Shape::List(element)) => element.is_none_or(|element| self.is_chardata(element)),
            Some(Shape::ListPrefix { element, .. }) => self.is_chardata(*element),
            _ => matches!(ty, Type::Integer | Type::Binary | Type::BinaryList),
        }
    }

    pub fn has_exact_hash(&self, ty: Type) -> bool {
        if self.is_mailbox_slot(ty) {
            return false;
        }
        if self
            .recursive_actor_exit
            .into_iter()
            .chain(self.recursive_source_stack)
            .any(|(slot, _)| self.layout_contains(ty, slot))
        {
            return false;
        }
        match self.get(ty) {
            Some(Shape::Union(members)) => {
                members
                    .iter()
                    .all(|&member| self.is_fixed_key(member, true))
                    || members.iter().all(|member| member.is_bit_sequence())
            }
            Some(Shape::Tuple(fields)) => {
                fields.len() <= 12 && fields.iter().all(|field| self.has_exact_hash(*field))
            }
            Some(Shape::Struct { fields, .. }) => {
                fields.len() <= 12 && fields.iter().all(|(_, field)| self.has_exact_hash(*field))
            }
            Some(Shape::List(field)) => field.is_none_or(|field| self.has_exact_hash(field)),
            Some(Shape::ListPrefix { element, .. }) => self.has_exact_hash(*element),
            Some(
                Shape::RecursiveList(_) | Shape::ImproperCons { .. } | Shape::ImproperList { .. },
            ) => false,
            Some(Shape::Map(..)) => false,
            Some(Shape::Closure { .. }) => false,
            Some(
                Shape::RegexProgram
                | Shape::BinaryPatternReference
                | Shape::StreamIterate { .. }
                | Shape::StreamUnfold { .. }
                | Shape::StreamResource { .. },
            ) => false,
            Some(Shape::Function { .. }) => true,
            Some(
                Shape::ActorPid
                | Shape::ActorReference
                | Shape::TcpSocket
                | Shape::RawFile { .. }
                | Shape::UdpSocket
                | Shape::ForeignHandle(_),
            ) => false,
            None => ty.comparison_rank().is_some() || ty.is_binary_list(),
        }
    }

    pub fn is_sendable(&self, ty: Type) -> bool {
        if self.has_mailbox_slots()
            || self.recursive_actor_exit.is_some()
            || self.recursive_source_stack.is_some()
        {
            return !self.contains_foreign_handle(ty);
        }
        match self.get(ty) {
            Some(Shape::ForeignHandle(_)) => false,
            // Actor messages share immutable PCRE2 code inside one process.
            Some(Shape::RegexProgram) => true,
            Some(
                Shape::Union(types)
                | Shape::Tuple(types)
                | Shape::Closure {
                    captures: types, ..
                },
            ) => types.iter().all(|&ty| self.is_sendable(ty)),
            Some(Shape::Struct { fields, .. }) => {
                fields.iter().all(|(_, ty)| self.is_sendable(*ty))
            }
            Some(Shape::List(inner)) => inner.is_none_or(|ty| self.is_sendable(ty)),
            Some(Shape::ListPrefix { element, .. }) => self.is_sendable(*element),
            Some(Shape::RecursiveList(element)) => self.is_sendable(*element),
            Some(
                Shape::ImproperCons { head, tail }
                | Shape::ImproperList {
                    item: head,
                    terminal: tail,
                },
            ) => self.is_sendable(*head) && self.is_sendable(*tail),
            Some(Shape::Map(fields, _)) => {
                fields.is_none_or(|(key, value)| self.is_sendable(key) && self.is_sendable(value))
            }
            Some(
                Shape::StreamIterate { initial, next } | Shape::StreamUnfold { initial, next },
            ) => self.is_sendable(*initial) && self.is_sendable(*next),
            Some(Shape::StreamResource { start, next, after }) => [*start, *next, *after]
                .into_iter()
                .all(|ty| self.is_sendable(ty)),
            Some(
                Shape::Function { .. }
                | Shape::ActorPid
                | Shape::ActorReference
                | Shape::BinaryPatternReference
                | Shape::TcpSocket
                | Shape::RawFile { .. }
                | Shape::UdpSocket,
            )
            | None => true,
        }
    }

    /// Intersection of individual union alternatives. Atoms overlap when
    /// their possible values intersect. Shape alternatives have distinct ids,
    /// even where two different containers can hold equal keys (handled by
    /// map_keys_overlap and may_match_exactly).
    fn alternatives_overlap(&self, left: Type, right: Type) -> bool {
        match left {
            Type::Atom(a) => matches!(right, Type::Atom(b) if self.atoms.intersects(a, b)),
            Type::Integer => right.is_integer(),
            Type::Float => right.is_float(),
            Type::Binary => right.is_binary(),
            Type::Bitstring => right.is_bitstring_type(),
            Type::BinaryList => right.is_binary_list(),
            Type::Shape(id) => matches!(right, Type::Shape(other) if id == other),
        }
    }

    pub fn overlaps(&self, left: Type, right: Type) -> bool {
        let right = self.alternatives(&right);
        self.alternatives(&left)
            .iter()
            .any(|&a| right.iter().any(|&b| self.alternatives_overlap(a, b)))
    }

    pub fn may_match_exactly(&self, left: Type, right: Type) -> bool {
        self.alternatives(&left).iter().copied().any(|left| {
            self.alternatives(&right)
                .iter()
                .copied()
                .any(|right| match (left, right) {
                    (Type::Atom(_) | Type::Integer | Type::Float, _)
                    | (_, Type::Atom(_) | Type::Integer | Type::Float) => {
                        self.alternatives_overlap(left, right)
                    }
                    _ if left.is_bit_sequence() || right.is_bit_sequence() => {
                        left.is_bit_sequence() && right.is_bit_sequence()
                    }
                    _ => match (self.get(left), self.get(right)) {
                        // A PID in an EXIT message cannot match the reference
                        // pinned in a reply pattern, even if the tag is unknown.
                        (Some(Shape::ActorPid | Shape::ActorReference), _)
                        | (_, Some(Shape::ActorPid | Shape::ActorReference)) => {
                            self.alternatives_overlap(left, right)
                        }
                        _ => true,
                    },
                })
        })
    }

    /// The only list layout that has no element type. Non-list values
    /// have no list layout at all and must not pass this test.
    pub fn is_empty_list(&self, ty: Type) -> bool {
        matches!(self.list_element(ty), Some(None))
    }

    pub fn list_element(&self, ty: Type) -> Option<Option<Type>> {
        match (ty, self.get(ty)) {
            (Type::BinaryList, _) => Some(Some(Type::Binary)),
            (_, Some(Shape::List(element))) => Some(*element),
            (_, Some(Shape::ListPrefix { element, .. })) => Some(Some(*element)),
            _ => None,
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (usize, &Shape)> {
        self.storage
            .witnesses()
            .map(|i| &self.shapes[i].shape)
            .enumerate()
    }

    pub fn union(&mut self, types: impl IntoIterator<Item = Type>) -> Type {
        self.union_with_tags(types.into_iter().map(|ty| (ty, None)))
    }

    pub fn union_with_tags<'a>(
        &mut self,
        types: impl IntoIterator<Item = (Type, Option<&'a str>)>,
    ) -> Type {
        let mut members = join::Members::default();
        let mut recursive_slot = None;
        for (ty, explicit_tag) in types {
            let tagged_type = match self
                .recursive_actor_exit_body(ty)
                .or_else(|| self.mailbox_body(ty))
            {
                Some(body) if explicit_tag.is_none() => {
                    recursive_slot = Some((ty, body));
                    body
                }
                _ => ty,
            };
            for &member in self.alternatives(&ty) {
                // A stream is written as a tuple of its start value and its
                // function, but it is none.
                let stream = matches!(
                    self.get(member),
                    Some(Shape::StreamIterate { .. } | Shape::StreamUnfold { .. })
                );
                let tags = if let Some(tag) = explicit_tag.filter(|_| !stream) {
                    debug_assert!(
                        matches!(self.get(member), Some(Shape::Tuple(fields)) if fields.first().is_some_and(|field| field.is_atom())),
                        "only a tuple has a tag"
                    );
                    Some(BTreeSet::from([tag.to_owned()]))
                } else {
                    self.tuple_tags(tagged_type, member).cloned()
                };
                members.insert(self.repr(member), member, tags);
            }
        }
        let members = members.finish(self);
        // A receive can join a recursive exit or mailbox with a message
        // whose reason is already covered. Keep the recursive name when the
        // join adds no alternatives or tags.
        if let Some((slot, body)) = recursive_slot
            && members.len() == self.alternatives(&body).len()
            && self.alternatives(&body).iter().all(|&member| {
                members.get(&self.repr(member)).is_some_and(|(ty, tags)| {
                    ty.canonical_key() == member.canonical_key()
                        && tags.as_ref() == self.tuple_tags(body, member)
                })
            })
        {
            return slot;
        }
        let types: Vec<_> = members.values().map(|(ty, _)| *ty).collect();
        match types.as_slice() {
            [ty] => *ty,
            [] => unreachable!("union needs at least one member"),
            _ => self.intern_layout(ShapeLayout {
                shape: Shape::Union(types),
                first_tuple_atom: None,
                tuple_tags: members
                    .into_values()
                    .filter_map(|(ty, tags)| tags.map(|tags| (ty.canonical_key(), tags)))
                    .collect(),
                start_targets: None,
                io_scan_callback: None,
                configured_fields: None,
                recursive_map: None,
                iso_inspection: false,
                distinct_float_keys: false,
                no_struct_tag: false,
                partial_fields: false,
                ipv6_socket: false,
            }),
        }
    }

    pub(crate) fn has_tuple_tags(&self, ty: Type) -> bool {
        matches!(ty, Type::Shape(id) if !self.shapes[id.0].tuple_tags.is_empty())
    }

    pub fn may_have_tuple_tag(&self, union: Type, member: Type, tag: &str) -> bool {
        let literal = match member {
            Type::Shape(id) => self.shapes[id.0].first_tuple_atom.as_deref(),
            _ => None,
        };
        literal.is_none_or(|known| known == tag)
            && self
                .tuple_tags(union, member)
                .is_none_or(|tags| tags.contains(tag))
    }

    pub fn tuple_tags_covered(&self, union: Type, member: Type, handled: &[&str]) -> bool {
        let Type::Shape(id) = member else {
            return false;
        };
        if let Some(tag) = self.shapes[id.0].first_tuple_atom.as_deref() {
            return handled.contains(&tag);
        }
        self.tuple_tags(union, member)
            .is_some_and(|tags| tags.iter().all(|tag| handled.contains(&tag.as_str())))
    }

    pub fn restrict_union(&mut self, source: Type, members: Vec<Type>) -> Type {
        let source = self.recursive_actor_exit_body(source).unwrap_or(source);
        let Type::Shape(id) = source else {
            unreachable!("a restricted union has a shape");
        };
        debug_assert!(members.len() > 1);
        debug_assert!(members.iter().all(|member| {
            self.alternatives(&source)
                .iter()
                .any(|ty| ty.canonical_key() == member.canonical_key())
        }));
        let mut layout = self.shapes[id.0].clone();
        // The tags belong to this union, rather than to the members' layouts.
        // Filtering alternatives cannot make a tagged member lose that fact.
        layout
            .tuple_tags
            .retain(|member, _| members.iter().any(|ty| ty.canonical_key() == *member));
        layout.shape = Shape::Union(members);
        self.intern_layout(layout)
    }

    fn tuple_tags(&self, union: Type, member: Type) -> Option<&BTreeSet<String>> {
        let Type::Shape(id) = union else {
            return None;
        };
        self.shapes[id.0].tuple_tags.get(&member.canonical_key())
    }

    pub fn map(&mut self, fields: Option<(Type, Type)>) -> Type {
        self.intern(Shape::Map(fields, None))
    }

    pub fn map_literal(
        &mut self,
        fields: Option<(Type, Type)>,
        atoms: Option<BTreeMap<String, Type>>,
        distinct_float_keys: bool,
    ) -> Type {
        let facts = atoms.filter(|atoms| {
            fields.is_some_and(|(key, storage)| {
                // A singleton is order-independent even inside another value.
                // Inspect also needs to recognize a possible struct tag.
                atoms.len() == 1
                    || (key.is_atom()
                        && self
                            .alternatives(&storage)
                            .iter()
                            .any(|member| member.is_atom()))
                    || atoms
                        .values()
                        .any(|&field| field.canonical_key() != storage.canonical_key())
            })
        });
        self.intern_layout(ShapeLayout {
            shape: Shape::Map(fields, facts),
            first_tuple_atom: None,
            tuple_tags: BTreeMap::new(),
            start_targets: None,
            io_scan_callback: None,
            configured_fields: None,
            recursive_map: None,
            iso_inspection: false,
            distinct_float_keys,
            no_struct_tag: false,
            partial_fields: false,
            ipv6_socket: false,
        })
    }

    pub(crate) fn retain_configured_fields(&mut self, map: Type, fields: ConfiguredFields) -> Type {
        let Type::Shape(id) = map else { unreachable!() };
        let mut layout = self.shapes[id.0].clone();
        debug_assert!(matches!(layout.shape, Shape::Map(..)));
        layout.configured_fields = Some(fields);
        self.intern_layout(layout)
    }

    pub(crate) fn configured_fields(&self, map: Type) -> Option<&[ConfiguredField]> {
        // A map pattern excludes arguments such as [], but can match a
        // struct. Every possible map must agree on the field's origin.
        let mut candidates = self.alternatives(&map).iter().filter_map(|&ty| {
            let Type::Shape(id) = ty else { return None };
            let layout = &self.shapes[id.0];
            matches!(layout.shape, Shape::Map(..) | Shape::Struct { .. })
                .then_some(layout.configured_fields.as_deref())
        });
        let fields = candidates.next()??;
        candidates
            .all(|other| other == Some(fields))
            .then_some(fields)
    }

    pub fn tuple(&mut self, fields: Vec<Type>) -> Type {
        self.intern(Shape::Tuple(fields))
    }

    pub fn tagged_tuple(&mut self, fields: Vec<Type>, tag: &str) -> Type {
        debug_assert!(fields.first().is_some_and(|field| field.is_atom()));
        self.intern_layout(ShapeLayout {
            shape: Shape::Tuple(fields),
            first_tuple_atom: Some(tag.to_owned()),
            tuple_tags: BTreeMap::new(),
            start_targets: None,
            io_scan_callback: None,
            configured_fields: None,
            recursive_map: None,
            iso_inspection: false,
            distinct_float_keys: false,
            no_struct_tag: false,
            partial_fields: false,
            ipv6_socket: false,
        })
    }

    pub fn io_scan_request(&mut self, fields: Vec<Type>, module: String, function: String) -> Type {
        debug_assert!(matches!(fields.len(), 5 | 6) && fields[0].is_atom());
        self.intern_layout(ShapeLayout {
            shape: Shape::Tuple(fields),
            first_tuple_atom: Some("get_until".into()),
            tuple_tags: BTreeMap::new(),
            start_targets: None,
            io_scan_callback: Some((module, function)),
            configured_fields: None,
            recursive_map: None,
            iso_inspection: false,
            distinct_float_keys: false,
            no_struct_tag: false,
            partial_fields: false,
            ipv6_socket: false,
        })
    }

    pub fn io_scan_callback(&self, ty: Type) -> Option<&(String, String)> {
        let Type::Shape(id) = ty else {
            return None;
        };
        self.shapes[id.0].io_scan_callback.as_ref()
    }

    pub fn list(&mut self, element: Option<Type>) -> Type {
        self.intern(Shape::List(element))
    }

    pub fn cons_prefix(&self, mut ty: Type) -> (Vec<Type>, Type) {
        let mut heads = Vec::new();
        while let Some(Shape::ImproperCons { head, tail }) = self.get(ty) {
            heads.push(*head);
            ty = *tail;
        }
        (heads, ty)
    }

    pub fn improper_cons(&mut self, head: Type, tail: Type) -> Type {
        self.intern(Shape::ImproperCons { head, tail })
    }

    pub fn improper_list(&mut self, item: Type, terminal: Type) -> Type {
        self.intern(Shape::ImproperList { item, terminal })
    }

    pub fn is_elixir_list(&self, ty: Type) -> bool {
        self.alternatives(&ty).iter().all(|&member| {
            self.list_element(member).is_some()
                || matches!(
                    self.get(member),
                    Some(
                        Shape::RecursiveList(_)
                            | Shape::ImproperCons { .. }
                            | Shape::ImproperList { .. }
                    )
                )
        })
    }

    pub fn recursive_list(&mut self, leaf: Type) -> Type {
        self.intern(Shape::RecursiveList(leaf))
    }

    pub fn is_flattenable_list(&self, ty: Type) -> bool {
        self.alternatives(&ty).iter().all(|&member| {
            self.list_element(member).is_some()
                || matches!(self.get(member), Some(Shape::RecursiveList(_)))
        })
    }

    pub fn cons_list(
        &mut self,
        element: Option<Type>,
        front: impl Iterator<Item = Type>,
        tail: Type,
    ) -> Type {
        const PREFIX_LIMIT: usize = 2;
        let Some(element) = element else {
            return self.list(None);
        };
        let Some(mut facts) = self.list_facts(tail) else {
            return self.list(Some(element));
        };
        let mut head: Vec<_> = front.chain(facts.head).collect();
        if head.len() > PREFIX_LIMIT {
            facts.rest = Some(self.union(head.drain(PREFIX_LIMIT..).chain(facts.rest)));
        }
        facts.head = head;
        self.list_layout(element, facts)
    }

    pub fn list_layout(&mut self, element: Type, facts: ListFacts) -> Type {
        let homogeneous = facts
            .head
            .iter()
            .all(|&ty| ty.canonical_key() == element.canonical_key());
        if homogeneous
            && (facts
                .rest
                .is_some_and(|ty| ty.canonical_key() == element.canonical_key())
                || (!facts.head.is_empty() && facts.rest.is_none()))
        {
            self.list(Some(element))
        } else {
            self.intern(Shape::ListPrefix { element, facts })
        }
    }

    fn list_facts(&self, ty: Type) -> Option<ListFacts> {
        if let Some(Shape::ListPrefix { facts, .. }) = self.get(ty) {
            return Some(facts.clone());
        }
        self.list_element(ty).map(|rest| ListFacts {
            head: Vec::new(),
            rest,
        })
    }

    pub fn struct_type(
        &mut self,
        module: String,
        fields: Vec<(String, Type)>,
        declared: &[String],
    ) -> Type {
        self.struct_type_with_iso_inspection(module, fields, declared, false)
    }

    pub fn struct_type_with_iso_inspection(
        &mut self,
        module: String,
        fields: Vec<(String, Type)>,
        declared: &[String],
        iso_inspection: bool,
    ) -> Type {
        let order: Option<Vec<_>> = declared
            .iter()
            .map(|field| fields.binary_search_by(|(name, _)| name.cmp(field)).ok())
            .collect();
        let declaration_order = order
            .filter(|order| order.len() == fields.len())
            .unwrap_or_else(|| (0..fields.len()).collect());
        self.intern_layout(ShapeLayout {
            shape: Shape::Struct {
                module,
                fields,
                declaration_order,
            },
            first_tuple_atom: None,
            tuple_tags: BTreeMap::new(),
            start_targets: None,
            io_scan_callback: None,
            configured_fields: None,
            recursive_map: None,
            iso_inspection,
            distinct_float_keys: false,
            no_struct_tag: false,
            partial_fields: false,
            ipv6_socket: false,
        })
    }

    pub fn function(&mut self, id: FunctionId, remote: bool) -> Type {
        self.captured_function(id, remote, None)
    }

    // Module spelling belongs to the identity, even if two remote targets
    // have the same shortened backend ID.
    pub fn captured_function(&mut self, id: FunctionId, remote: bool, atom: Option<&str>) -> Type {
        self.intern(Shape::Function {
            id,
            remote,
            module_atom: atom.map(str::to_owned),
        })
    }

    pub fn closure(
        &mut self,
        id: FunctionId,
        captures: Vec<Type>,
        literal_captures: BTreeMap<usize, String>,
    ) -> Type {
        self.intern(Shape::Closure {
            id,
            captures,
            captures_after_arguments: false,
            literal_captures,
        })
    }

    pub fn bind_trailing_arguments(&mut self, id: FunctionId, captures: Vec<Type>) -> Type {
        self.intern(Shape::Closure {
            id,
            captures,
            captures_after_arguments: true,
            literal_captures: BTreeMap::new(),
        })
    }

    pub fn regex_program(&mut self) -> Type {
        self.intern(Shape::RegexProgram)
    }

    pub fn binary_pattern_reference(&mut self) -> Type {
        self.intern(Shape::BinaryPatternReference)
    }

    pub fn is_reference(&self, ty: Type) -> bool {
        matches!(
            self.get(ty),
            Some(Shape::ActorReference | Shape::BinaryPatternReference)
        )
    }

    pub fn actor_pid(&mut self) -> Type {
        self.intern(Shape::ActorPid)
    }

    pub fn actor_reference(&mut self) -> Type {
        self.intern(Shape::ActorReference)
    }

    pub fn tcp_socket(&mut self, ipv6: bool) -> Type {
        self.socket(Shape::TcpSocket, ipv6)
    }

    pub fn raw_file(&mut self, binary: bool) -> Type {
        self.intern(Shape::RawFile { binary })
    }

    pub fn udp_socket(&mut self, ipv6: bool) -> Type {
        self.socket(Shape::UdpSocket, ipv6)
    }

    fn socket(&mut self, shape: Shape, ipv6: bool) -> Type {
        self.intern_layout(ShapeLayout {
            shape,
            first_tuple_atom: None,
            tuple_tags: BTreeMap::new(),
            start_targets: None,
            io_scan_callback: None,
            configured_fields: None,
            recursive_map: None,
            iso_inspection: false,
            distinct_float_keys: false,
            no_struct_tag: false,
            partial_fields: false,
            ipv6_socket: ipv6,
        })
    }

    pub fn is_ipv6_socket(&self, ty: Type) -> bool {
        matches!(ty, Type::Shape(id) if self.shapes[id.0].ipv6_socket)
    }

    pub fn stream_iterate(&mut self, initial: Type, next: Type) -> Type {
        self.intern(Shape::StreamIterate { initial, next })
    }

    pub fn stream_unfold(&mut self, initial: Type, next: Type) -> Type {
        self.intern(Shape::StreamUnfold { initial, next })
    }

    pub fn stream_resource(&mut self, start: Type, next: Type, after: Type) -> Type {
        self.intern(Shape::StreamResource { start, next, after })
    }

    fn intern(&mut self, shape: Shape) -> Type {
        self.intern_layout(ShapeLayout {
            shape,
            first_tuple_atom: None,
            tuple_tags: BTreeMap::new(),
            start_targets: None,
            io_scan_callback: None,
            configured_fields: None,
            recursive_map: None,
            iso_inspection: false,
            distinct_float_keys: false,
            no_struct_tag: false,
            partial_fields: false,
            ipv6_socket: false,
        })
    }

    fn intern_layout(&mut self, layout: ShapeLayout) -> Type {
        let id = *self.ids.entry(layout.canonical_key()).or_insert_with(|| {
            let id = self.shapes.len();
            self.storage.record(id, &layout);
            self.shapes.push(layout);
            id
        });
        Type::Shape(ShapeId(id))
    }
}

impl Shapes {
    pub(crate) fn plain_map(&mut self, ty: Type) -> Type {
        let Type::Shape(index) = ty else {
            unreachable!()
        };
        let mut layout = self.shapes[index.0].clone();
        assert!(matches!(layout.shape, Shape::Map(_, None)));
        layout.no_struct_tag = true;
        self.intern_layout(layout)
    }

    pub(crate) fn has_partial_fields(&self, ty: Type) -> bool {
        self.alternatives(&ty).iter().any(
            |&member| matches!(member, Type::Shape(index) if self.shapes[index.0].partial_fields),
        )
    }

    pub(crate) fn with_partial_fields(&mut self, ty: Type) -> Type {
        let members = self.alternatives(&ty).to_vec();
        let mut changed = false;
        let updated: Vec<_> = members
            .into_iter()
            .map(|member| {
                let Type::Shape(index) = member else {
                    return member;
                };
                if matches!(self.shapes[index.0].shape, Shape::Map(_, Some(_)))
                    && !self.shapes[index.0].partial_fields
                {
                    let mut layout = self.shapes[index.0].clone();
                    layout.partial_fields = true;
                    changed = true;
                    self.intern_layout(layout)
                } else {
                    member
                }
            })
            .collect();
        if !changed {
            return ty;
        }
        if updated.len() == 1 {
            updated[0]
        } else {
            self.union(updated)
        }
    }
}
impl Shapes {
    // Lists normally lose their length when all elements have the same
    // representation. A child start tuple must choose one exact arity.
    // Keep a closed prefix without changing the list's native storage.
    pub(crate) fn fixed_arguments(&mut self, list: Type, head: Vec<Type>) -> Type {
        let Some(Some(element)) = self.list_element(list) else {
            return list;
        };
        if !(1..=255).contains(&head.len()) {
            return list;
        }
        self.intern(Shape::ListPrefix {
            element,
            facts: ListFacts { head, rest: None },
        })
    }
}
