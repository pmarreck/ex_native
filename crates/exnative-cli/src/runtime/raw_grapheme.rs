#[derive(Clone, Copy, PartialEq, Eq)]
enum BreakClass {
    Other,
    Control,
    CarriageReturn,
    Prepend,
    Extend,
    SpacingMark,
    Joiner,
    Regional,
    L,
    V,
    T,
    Lv,
    Lvt,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum IndicClass {
    Consonant,
    Linker,
}

fn grapheme_class(point: u32) -> BreakClass {
    if (0xac00..=0xd7a3).contains(&point) {
        if (point - 0xac00).is_multiple_of(28) {
            return BreakClass::Lv;
        }
        return BreakClass::Lvt;
    }
    let index = BREAK_CLASSES.partition_point(|&(_, end, _)| end < point);
    BREAK_CLASSES
        .get(index)
        .filter(|&&(start, _, _)| start <= point)
        .map_or(BreakClass::Other, |&(_, _, class)| class)
}

fn is_pictograph(point: u32) -> bool {
    let index = PICTOGRAPHS.partition_point(|&(_, end)| end < point);
    PICTOGRAPHS
        .get(index)
        .is_some_and(|&(start, _)| start <= point)
}

fn indic_class(point: u32) -> Option<IndicClass> {
    let index = INDIC_CLASSES.partition_point(|&(_, end, _)| end < point);
    INDIC_CLASSES
        .get(index)
        .filter(|&&(start, _, _)| start <= point)
        .map(|&(_, _, class)| class)
}

#[derive(Clone, Copy)]
enum ClusterState {
    Prefix,
    LineBreak,
    Terminal,
    Pictograph,
    PictographJoin,
    Indic { linked: bool },
    Regional,
    Hangul(BreakClass),
    Extending,
}

impl ClusterState {
    fn start(point: u32, class: BreakClass) -> Self {
        match class {
            BreakClass::Prepend => Self::Prefix,
            BreakClass::CarriageReturn => Self::LineBreak,
            BreakClass::Control => Self::Terminal,
            BreakClass::Regional => Self::Regional,
            BreakClass::L | BreakClass::V | BreakClass::T | BreakClass::Lv | BreakClass::Lvt => {
                Self::Hangul(class)
            }
            _ if is_pictograph(point) => Self::Pictograph,
            _ if indic_class(point) == Some(IndicClass::Consonant) => Self::Indic { linked: false },
            _ => Self::Extending,
        }
    }

    fn next(self, point: u32, class: BreakClass) -> Option<Self> {
        use BreakClass::*;
        let extends = matches!(class, Extend | SpacingMark | Joiner);
        match self {
            Self::Prefix if !matches!(class, CarriageReturn | Control) => {
                Some(Self::start(point, class))
            }
            Self::LineBreak if point == 0xa => Some(Self::Terminal),
            Self::Pictograph if class == Joiner => Some(Self::PictographJoin),
            Self::Pictograph if extends => Some(Self::Pictograph),
            Self::PictographJoin if is_pictograph(point) => Some(Self::Pictograph),
            Self::Indic { linked } => match indic_class(point) {
                Some(IndicClass::Linker) => Some(Self::Indic { linked: true }),
                _ if extends => Some(self),
                Some(IndicClass::Consonant) if linked => Some(Self::Indic { linked: false }),
                _ => None,
            },
            Self::Regional if class == Regional || extends => Some(Self::Extending),
            Self::Hangul(previous) => match (previous, class) {
                (L, L | V | Lv | Lvt) | (V | Lv, V | T) | (T | Lvt, T) => Some(Self::Hangul(class)),
                _ if extends => Some(Self::Extending),
                _ => None,
            },
            Self::Extending if extends => Some(Self::Extending),
            _ => None,
        }
    }
}

enum GraphemeTail {
    Binary,
    EndOfList,
    InvalidInList,
}

enum RawGrapheme {
    Empty,
    Invalid,
    BadArgument,
    Cluster {
        width: usize,
        first: u32,
        tail: GraphemeTail,
    },
}

fn binary_grapheme(bytes: &[u8]) -> RawGrapheme {
    let Some((first, mut width)) = first_utf8_codepoint(bytes) else {
        return if bytes.is_empty() {
            RawGrapheme::Empty
        } else {
            RawGrapheme::Invalid
        };
    };
    if first < 0x80 && first != 0xd && bytes.get(width).is_some_and(u8::is_ascii) {
        return RawGrapheme::Cluster {
            width,
            first,
            tail: GraphemeTail::Binary,
        };
    }

    let mut state = ClusterState::start(first, grapheme_class(first));
    // A leading Prepend sequence wraps the following cluster. The malformed
    // remainder's shape depends on the scan of that following cluster.
    let mut core_width = usize::from(!matches!(state, ClusterState::Prefix));
    let tail = loop {
        let rest = &bytes[width..];
        if rest.is_empty() {
            break if matches!(state, ClusterState::Prefix) {
                GraphemeTail::EndOfList
            } else {
                GraphemeTail::Binary
            };
        }
        let Some((point, step)) = first_utf8_codepoint(rest) else {
            break match state {
                ClusterState::Pictograph | ClusterState::PictographJoin => {
                    return RawGrapheme::BadArgument;
                }
                ClusterState::Extending | ClusterState::Hangul(_) if core_width > 1 => {
                    GraphemeTail::InvalidInList
                }
                _ => GraphemeTail::Binary,
            };
        };
        let Some(next) = state.next(point, grapheme_class(point)) else {
            break GraphemeTail::Binary;
        };
        width += step;
        state = next;
        core_width += usize::from(!matches!(state, ClusterState::Prefix));
    };
    RawGrapheme::Cluster { width, first, tail }
}
