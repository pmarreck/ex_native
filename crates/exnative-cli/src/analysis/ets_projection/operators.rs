use super::{Shape, Shapes, Type};

// Failed body operations and predicate results are atoms. Other
// operations can also return data from the last operand.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Last,
    Head,
    Tail,
    MapValue,
    Element,
}

const SOURCES: &[(&[&str], Source)] = &[
    (&["andalso", "orelse"], Source::Last),
    (&["hd"], Source::Head),
    (&["tl"], Source::Tail),
    (&["element"], Source::Element),
    (&["map_get"], Source::MapValue),
];

pub(super) struct Projection {
    literal: bool,
    sources: Vec<Source>,
}

impl Projection {
    pub(super) fn infer(shapes: &Shapes, body: Type, member: Type, operator: Type) -> Option<Self> {
        for &(names, source) in SOURCES {
            if shapes.tuple_tags_covered(body, member, names) {
                return Some(Self {
                    literal: false,
                    sources: vec![source],
                });
            }
        }
        let mut sources = Vec::new();
        let mut literal = false;
        for name in shapes.exact_atoms(operator)? {
            if name == "const" {
                literal = true;
                continue;
            }
            if ets_boolean_expression(name) {
                continue;
            }
            let &(_, source) = SOURCES
                .iter()
                .find(|(names, _)| names.contains(&name.as_str()))?;
            if !sources.contains(&source) {
                sources.push(source);
            }
        }
        Some(Self { literal, sources })
    }

    pub(super) fn result(
        self,
        shapes: &mut Shapes,
        raw: Type,
        last: impl FnOnce(&mut Shapes) -> Option<Type>,
    ) -> Option<Type> {
        // const suppresses evaluation, including variable substitution.
        // Combine the literal and evaluated layouts only when both
        // operations are possible at this call site.
        let mut results = vec![Type::ATOM];
        if self.literal {
            results.push(raw);
        }
        if self.sources.is_empty() {
            return Some(shapes.union(results));
        }
        let value = last(shapes)?;
        for source in self.sources {
            for &member in shapes.alternatives(&value) {
                match source {
                    Source::Last => results.push(member),
                    Source::Head => results.extend(shapes.list_element(member).flatten()),
                    Source::Tail => {
                        if shapes.list_element(member).is_some() {
                            results.push(member);
                        }
                    }
                    Source::MapValue => {
                        if let Some(Shape::Map(Some((_, item)), _)) = shapes.get(member) {
                            results.push(*item);
                        }
                    }
                    Source::Element => {
                        if let Some(Shape::Tuple(fields)) = shapes.get(member) {
                            results.extend(fields);
                        }
                    }
                }
            }
        }
        Some(shapes.union(results))
    }
}

// A literal one-based position can identify a single field. Out-of-range
// positions and non-tuples yield EXIT. Dynamic indices use all fields.
pub(super) fn literal_element(shapes: &mut Shapes, value: Type, position: Option<usize>) -> Type {
    let index = position.and_then(|i| i.checked_sub(1));
    let fields = shapes
        .alternatives(&value)
        .iter()
        .map(|&member| match shapes.get(member) {
            Some(Shape::Tuple(fields)) => index
                .and_then(|i| fields.get(i).copied())
                .unwrap_or(Type::ATOM),
            _ => Type::ATOM,
        })
        .collect::<Vec<_>>();
    shapes.union(fields)
}

fn ets_boolean_expression(name: &str) -> bool {
    matches!(
        name,
        "and" | "or" | "not" | "xor" | "=:=" | "=/=" | "==" | "/=" | ">" | "<" | ">=" | "=<"
    ) || name.starts_with("is_")
}
