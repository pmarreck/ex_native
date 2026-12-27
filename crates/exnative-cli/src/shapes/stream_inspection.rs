use super::{Shape, Shapes, Type};

/// The fields of a `%Stream{}` that its inspection shows.
pub struct StreamFields {
    pub source: Type,
    pub stage: Type,
}

/// The stages whose amount decides what Elixir's `%Stream{}` holds. With an
/// amount of zero, a stage of `EMPTY_AT_ZERO` has no source, and one of
/// `WHOLE_AT_ZERO` keeps its source as it is, even another stream.
pub const EMPTY_AT_ZERO: [&str; 2] = ["take", "take_every"];
pub const WHOLE_AT_ZERO: [&str; 2] = ["drop_every", "map_every"];

/// The field of a stream's value that holds its source, and its stages.
pub const SOURCE_FIELD: usize = 1;
pub const STAGES_FIELD: usize = 2;

impl Shapes {
    pub fn stream_fields(&self, ty: Type) -> Option<StreamFields> {
        let Some(Shape::Struct { module, fields, .. }) = self.get(ty) else {
            return None;
        };
        if module != "Elixir.Stream" {
            return None;
        }
        let [_, (_, source), (_, stages)] = fields.as_slice() else {
            return None;
        };
        match self.get(*stages) {
            Some(Shape::List(Some(stage))) => Some(StreamFields {
                source: *source,
                stage: *stage,
            }),
            _ => None,
        }
    }

    /// Whether a stage of this layout has a tag and an amount. Streams with
    /// different tags share one layout, and so one printer.
    pub fn stage_has_amount(&self, stage: Type) -> bool {
        match self.get(stage) {
            Some(Shape::Tuple(fields)) => {
                fields.len() > 1 && fields[0].is_atom() && fields[1].is_integer()
            }
            _ => false,
        }
    }

    /// The layouts that the inspection of a stream shows besides functions.
    /// `None` if it would differ from Elixir's: a stage that hands its source
    /// to a function of the library does not keep it.
    pub(super) fn inspected_sources(&self, ty: Type) -> Option<Vec<Type>> {
        let StreamFields { source, stage } = self.stream_fields(ty)?;
        let mut whole = false;
        for &member in self.alternatives(&stage) {
            // Only the stage of Stream.map/2 has no tag, and holds a function.
            let tagged = !matches!(self.get(member), Some(Shape::Tuple(fields))
                if fields.first().is_some_and(|field| !field.is_atom()));
            if tagged && self.may_have_tuple_tag(stage, member, "delegated") {
                return None;
            }
            whole |= self.stage_has_amount(member);
        }
        let mut shown = if whole { vec![source] } else { Vec::new() };
        for &member in self.alternatives(&source) {
            match self.get(member) {
                Some(Shape::Struct { module, .. }) if module == "Elixir.Stream" => {
                    shown.extend(self.inspected_sources(member)?);
                }
                _ => shown.push(member),
            }
        }
        Some(shown)
    }
}
