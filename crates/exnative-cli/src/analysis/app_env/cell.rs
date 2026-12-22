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
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MapDefault {
    pub atom_guard: bool,
    pub cell: usize,
    // None means an unrestricted atom key. A finite map can always miss it.
    pub keys: Option<BTreeSet<String>>,
    // Compare identities only during this pass over an immutable graph.
    // Two lowered fetches can share a source span or a synthetic id.
    pub read: usize,
}

#[cfg(feature = "independent")]
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct WrittenAtom {
    // Set only on this use of an atom as a lookup default. Other uses
    // of the same source occurrence remain independent.
    pub map_default: Option<MapDefault>,
    pub name: String,
    pub file: String,
    pub line: usize,
    pub column: usize,
}

#[cfg(feature = "independent")]
impl WrittenAtom {
    pub(in crate::analysis) fn record_map_default(
        &mut self,
        cell: usize,
        keys: Option<&BTreeSet<String>>,
        read: *const TypedExpr,
        atom_guard: bool,
    ) {
        self.map_default = Some(MapDefault {
            atom_guard,
            cell,
            keys: keys.cloned(),
            read: read.addr(),
        });
    }
}

/// Each dispatch needs its own evidence, even when several expressions
/// read the same keyword. More than one path can reach a single dispatch.
#[cfg(feature = "independent")]
pub(in crate::analysis) struct DeferredServerModule {
    pub span: crate::diagnostic::Span,
    pub branches: BTreeSet<String>,
    pub failure: &'static str,
    pub invalid_exports: BTreeMap<String, crate::diagnostic::Diagnostic>,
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
    pub(in crate::analysis) deferred_server_modules:
        BTreeMap<(crate::analysis::FunctionId, String, Vec<String>), DeferredServerModule>,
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
    // This alias is a caller-provided argument, not a configured field.
    #[cfg(feature = "independent")]
    LookupDefault(WrittenAtom),
    // Only a direct read of a new field can propose branches.
    // Final receiver verification checks every reaching write.
    #[cfg(feature = "independent")]
    MapCandidates(String, Option<BTreeSet<String>>),
    Fixed {
        key: String,
        atom: String,
        direct: bool,
    },
    #[cfg(feature = "independent")]
    Written {
        key: String,
        direct: bool,
    },
    #[cfg(feature = "independent")]
    Startup {
        key: String,
        direct: bool,
    },
    #[cfg(feature = "independent")]
    Computed {
        keys: BTreeSet<String>,
        direct: bool,
    },
}

pub(in crate::analysis) type ReceiverOrigins = BTreeSet<(usize, ReceiverSource)>;
