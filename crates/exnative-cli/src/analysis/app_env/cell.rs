//! Storage, source locations and receiver projections for environment cells.
use super::{BTreeMap, BTreeSet, Type, TypedExpr};
use crate::analysis::dictionary::DictionaryKey;

/// A cell's identity: an application environment key, or a process
/// dictionary key represented by its literal term.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum EnvKey {
    Application(String, String),
    Dictionary(DictionaryKey),
    PersistentTerm(DictionaryKey),
    LoggerPrimary,
    LoggerModuleLevels,
    LoggerHandlers,
}

#[cfg(feature = "independent")]
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct WrittenAtom {
    pub name: String,
    pub file: String,
    pub line: usize,
    pub column: usize,
}

/// Each dispatch needs its own evidence, even when several expressions
/// read the same keyword. More than one path can reach a single dispatch.
#[cfg(feature = "independent")]
pub(in crate::analysis) struct DeferredDirectory {
    pub span: crate::diagnostic::Span,
    pub branches: BTreeSet<String>,
    pub verified: bool,
}

pub struct EnvCell {
    #[cfg(feature = "independent")]
    pub replaced_defaults: BTreeSet<Vec<String>>,
    #[cfg(feature = "independent")]
    pub written_receivers: BTreeSet<WrittenAtom>,
    /// A reached application write outside the generated startup loader.
    #[cfg(feature = "independent")]
    pub(in crate::analysis) written_by_application: bool,
    #[cfg(feature = "independent")]
    pub(in crate::analysis) keyword_assignments: Option<crate::wire::KeywordAssignment>,
    #[cfg(feature = "independent")]
    pub(in crate::analysis) keyword_read: bool,
    #[cfg(feature = "independent")]
    pub(in crate::analysis) deferred_directories:
        BTreeMap<(crate::analysis::FunctionId, String, String), DeferredDirectory>,
    /// Individual write layouts retain field choices lost in a storage union.
    #[cfg(feature = "independent")]
    pub(in crate::analysis) application_writes:
        BTreeSet<(Option<crate::shapes::TypeKey>, crate::shapes::TypeKey)>,
    /// An application configuration value used as the module in apply/3.
    pub module_receivers: BTreeMap<Vec<String>, BTreeSet<String>>,
    /// Distinguish duplicate fields even when their atom values are equal.
    pub keyword_receivers: BTreeMap<Vec<String>, BTreeSet<(Option<bool>, usize)>>,
    /// Only the exact field used for dispatch counts, even with repeated atoms.
    pub element_receivers: BTreeMap<(usize, Option<usize>), String>,
    pub name: EnvKey,
    /// Storage layout: the configured value and every stored value.
    pub layout: Type,
    /// The configured starting value, typed by its own layout.
    pub initial: Option<TypedExpr>,
    pub defaults: Option<TypedExpr>,
    pub persisted: Option<TypedExpr>,
}

/// A startup projection may have no build-time atom. Its choices come
/// from the final loader writes, never from an unrelated keyword value.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::analysis) enum ReceiverSource {
    Setting,
    Fixed {
        key: String,
        atom: String,
    },
    #[cfg(feature = "independent")]
    Written {
        key: String,
        direct: bool,
    },
    #[cfg(feature = "independent")]
    Startup {
        key: String,
    },
}

pub(in crate::analysis) type ReceiverOrigins = BTreeSet<(usize, ReceiverSource)>;
