use super::{Analyzer, ExprKind, Type, TypedExpr};
use crate::analysis::Capability;

/// What a search in a binary returns. All matches are from left to right, and do not overlap.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum BinaryMatchKind {
    /// The first match, or `:nomatch`
    First,
    /// All matches
    All,
    /// The parts between all matches
    Split,
    /// The binary with all matches replaced
    Replace,
}

impl BinaryMatchKind {
    const KINDS: [Self; 4] = [Self::First, Self::All, Self::Split, Self::Replace];

    pub fn name(self) -> &'static str {
        match self {
            Self::First => "exnative_bif.binary_first_match/4",
            Self::All => "exnative_bif.binary_all_matches/4",
            Self::Split => "exnative_bif.binary_split_all/4",
            Self::Replace => "exnative_bif.binary_replace_all/5",
        }
    }

    pub fn named(function: &str, arity: usize) -> Option<Self> {
        let name = format!("exnative_bif.{function}/{arity}");
        Self::KINDS.into_iter().find(|kind| kind.name() == name)
    }
}

/// The arguments are the binary, the patterns, the start and the end, and what replaces a
/// match.
pub struct BinaryMatchCall {
    pub args: Vec<TypedExpr>,
    pub match_tuple: Type,
    pub kind: BinaryMatchKind,
}

impl Analyzer<'_> {
    pub(super) fn binary_match(
        &mut self,
        args: Vec<TypedExpr>,
        kind: BinaryMatchKind,
    ) -> (Type, ExprKind) {
        let match_tuple = self.shapes.tuple(vec![Type::Integer, Type::Integer]);
        let result = match kind {
            BinaryMatchKind::First => self.shapes.union([Type::ATOM, match_tuple]),
            BinaryMatchKind::All => self.shapes.list(Some(match_tuple)),
            BinaryMatchKind::Split => self.shapes.list(Some(Type::Binary)),
            BinaryMatchKind::Replace => Type::Binary,
        };
        if matches!(kind, BinaryMatchKind::Split | BinaryMatchKind::Replace) {
            self.record_capability(Capability::BINARY_CUT, kind.name());
        }
        let call = BinaryMatchCall {
            args,
            match_tuple,
            kind,
        };
        (result, ExprKind::BinaryMatch(Box::new(call)))
    }
}
