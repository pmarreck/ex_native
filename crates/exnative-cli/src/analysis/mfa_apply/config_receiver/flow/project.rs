//! Track receiver positions through destructuring, including the
//! number of items consumed by a prefix before binding its tail.
use super::MatchStep;
use super::{Source, Sources, Trace, field};
impl Trace<'_, '_> {
    pub(super) fn project(&self, values: &Sources, steps: &[MatchStep]) -> Sources {
        // Variant tests choose a representation. Only a field
        // projection removes the success tuple around the value.
        let mut projected = values.clone();
        for step in steps {
            match step {
                MatchStep::Variant(_) | MatchStep::Variants(_) | MatchStep::TupleFields(_) => (),
                #[cfg(feature = "independent")]
                MatchStep::ListTail { prefix } => {
                    let Some((skip, roots)) = self.prefixes.get(prefix) else {
                        return Sources::from([Source::Unknown]);
                    };
                    projected = Source::tail(roots.clone(), *skip, self.paths);
                }
                #[cfg(feature = "independent")]
                MatchStep::ListItem { index, prefix } | MatchStep::ListField { index, prefix } => {
                    let Some((_, roots)) = self.prefixes.get(prefix) else {
                        return Sources::from([Source::Unknown]);
                    };
                    projected = Source::project_item(
                        roots,
                        *index,
                        Some(crate::analysis::ListEnd::First),
                        self.paths,
                    );
                }
                MatchStep::Field(i @ (0 | 1)) => projected = field(*i, &projected),
                MatchStep::MapValue(id) | MatchStep::OwnedMapValue(id) => {
                    projected = self.map_fields.get(id).cloned().unwrap_or_default();
                }
                _ => return Sources::from([Source::Unknown]),
            }
        }
        projected
    }
}
