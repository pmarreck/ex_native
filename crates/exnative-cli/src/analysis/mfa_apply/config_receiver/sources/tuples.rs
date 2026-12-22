//! Keep projections through tuple construction and synthetic pairs.
use super::{Source, Sources, TypeKey};
// System state queries have no application-level request or callback.
// They must not share a reply with an ordinary call carrying an atom.
#[cfg(feature = "independent")]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in super::super) enum Response {
    Call(TypeKey),
    Replacement(TypeKey),
    ChangeCode(TypeKey),
    State,
}

// A helper can unpack both its pid argument and the returned tuple.
// Keep the two positions distinct until the caller supplies the pid.
#[cfg(feature = "independent")]
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(in super::super) struct Pending {
    pub(in super::super) arg: usize,
    pub(in super::super) pid_field: Option<usize>,
    pub(in super::super) response: Response,
    pub(in super::super) reply_fields: Vec<usize>,
    pub(in super::super) depth: usize,
}

// Keep an unpacked configuration field symbolic until the write
// summaries are available. Local tuples already know their members.
// Use the same finite depth bound as map projections for recursive calls.
pub(in super::super) fn projected_field(
    index: usize,
    values: &Sources,
    paths: &super::Paths,
) -> Sources {
    select(index, values, Some(paths))
}

#[cfg(feature = "independent")]
pub(in super::super) fn field(index: usize, values: &Sources) -> Sources {
    select(index, values, None)
}

fn select(index: usize, values: &Sources, paths: Option<&super::Paths>) -> Sources {
    values
        .iter()
        .filter_map(|value| match value {
            Source::Guarded(tests, inner) => select(index, &Sources::from([*inner.clone()]), paths)
                .into_iter()
                .next()
                .and_then(|value| value.try_guarded(tests.iter().cloned())),
            Source::Via(directory) if index == 1 => Some(*directory.clone()),
            Source::Fetched(cell) if index == 1 => {
                Some(Source::Cell(*cell, None, Vec::new(), None))
            }
            Source::TupleField(position, _, source) => {
                (*position == index).then(|| *source.clone())
            }
            #[cfg(feature = "independent")]
            Source::Pending(reply, keys)
                if keys.is_empty() && reply.reply_fields.len() < reply.depth =>
            {
                let mut step = reply.clone();
                step.reply_fields.push(index);
                Some(Source::Pending(step, Vec::new()))
            }
            Source::Parameter(arg, keys) if keys.is_empty() => {
                Some(Source::FieldParameter(*arg, index, Vec::new()))
            }
            Source::Cell(..)
            | Source::FieldParameter(..)
            | Source::Entry(..)
            | Source::Parameter(..) => match paths {
                Some(paths) => {
                    value.project(super::Key::Literal(super::super::tuple_slot(index)), paths)
                }
                None => Some(Source::Unknown),
            },
            _ => Some(Source::Unknown),
        })
        .collect()
}

// A synthetic pair (such as a map take result) can cross a helper.
pub(in super::super) fn pair(index: usize, values: Sources) -> Sources {
    tuple_field(index, None, values)
}

// A literal tuple can contain another tuple. As with map insertion,
// stop a recursive summary from nesting the same layout again.
pub(in super::super) fn tuple_field(
    index: usize,
    layout: Option<TypeKey>,
    values: Sources,
) -> Sources {
    values
        .into_iter()
        .filter_map(|source| {
            source.try_transform(|source| {
                Some(match source {
                    Source::TupleField(..) | Source::Via(_) if layout.is_none() => Source::Unknown,
                    other if layout.is_some_and(|ty| other.contains_layout(ty)) => Source::Unknown,
                    other => Source::TupleField(index, layout, Box::new(other)),
                })
            })
        })
        .collect()
}
