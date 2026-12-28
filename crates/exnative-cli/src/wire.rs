mod module_id;
use crate::diagnostic::{Diagnostic, Span};
#[cfg(feature = "independent")]
pub(crate) use module_id::{ADAPTER_MODULES, module_id};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::io::{self, Read};

#[cfg(feature = "independent")]
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct KeywordNames {
    pub atoms: std::collections::BTreeSet<String>,
    pub unknown: bool,
}
#[cfg(feature = "independent")]
#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct KeywordAssignment {
    pub guaranteed: BTreeMap<String, KeywordNames>,
    // Every assignment is a known map literal or an atom update of
    // this setting. A None key can match any atom field.
    pub map_insertions: Option<BTreeMap<Option<String>, KeywordNames>>,
    // Presence also matters when the inserted value is not an atom.
    pub updates_same_map: bool,
    // A computed fetch! can see a key present in only one assignment.
    // None means a list could introduce keys we cannot enumerate.
    pub possible: Option<BTreeMap<String, KeywordNames>>,
    // A known key with a non-atom value cannot be used for
    // dispatch. Its presence does not affect lookups of other keys.
    pub non_atoms: std::collections::BTreeSet<String>,
    // A numeric update at an unrestricted atom key can invalidate
    // any ordinary lookup, even one absent at startup.
    pub any_non_atom: bool,
}
#[cfg(feature = "independent")]
type MutableSettings = BTreeMap<(String, String), KeywordAssignment>;

const VERSION: u16 = 2;
// Bounds the allocation for a frame header read from an untrusted file. A
// generated Phoenix application with its reachable dependency code needs
// roughly 130 MB.
const MAX_FRAME: usize = 512 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum Packet {
    // Boxed so the frontend's large success payload does not size the enum.
    Ok(Box<OkPacket>),
    SourceError { diagnostics: Vec<Diagnostic> },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OkPacket {
    pub functions: Vec<Function>,
    pub diagnostics: Vec<Diagnostic>,
    #[serde(default)]
    pub script_entry: Option<Box<ScriptEntry>>,
    #[serde(default)]
    pub applications: Vec<String>,
    #[serde(default)]
    pub application_specs: Vec<ApplicationSpec>,
    #[serde(default)]
    pub application_env: Vec<ApplicationEnv>,
    #[serde(default)]
    pub runtime_config: Option<String>,
    #[serde(default)]
    pub runtime_config_error: Option<String>,
    #[serde(default)]
    pub runtime_loader: Option<String>,
    #[serde(default)]
    pub static_atoms: Vec<String>,
    #[serde(default)]
    pub available_modules: Vec<String>,
    #[serde(default)]
    pub frontend_directory: Option<String>,
}

pub const LOAD_CHECK: &str = "__exnative_load_check__";

/// A Mix project's applications and the environment a release starts with.
#[derive(Default)]
pub struct Project {
    /// Source paths from non-root Mix applications. A dependency can be
    /// inside the root directory or elsewhere, including a path dependency.
    pub dependency_sources: std::collections::BTreeSet<String>,
    /// Modules with a private startup check, in project load order.
    pub on_load: Vec<String>,
    #[cfg(feature = "independent")]
    pub tuple_sites: TupleSites,
    /// Exact source declarations, including empty modules shadowing the library.
    #[cfg(feature = "independent")]
    pub source_modules: std::collections::BTreeSet<String>,
    /// Exact write destinations of a native runtime loader. A captured
    /// loader has no such proof, so keep it distinct from an empty set.
    #[cfg(feature = "independent")]
    pub runtime_writes: std::rc::Rc<[crate::direct::BootWrite]>,
    #[cfg(feature = "independent")]
    pub mutable_settings: Option<MutableSettings>,
    #[cfg(feature = "independent")]
    pub runtime_settings: Option<std::collections::BTreeSet<(String, String)>>,
    #[cfg(feature = "independent")]
    pub standalone: bool,
    /// Runtime dependencies of the Mix root. Build tools remain available
    /// during expansion but are absent from the embedded release.
    #[cfg(feature = "independent")]
    pub release_apps: Option<std::collections::BTreeSet<String>>,
    pub applications: Vec<String>,
    pub application_specs: Vec<ApplicationSpec>,
    pub application_env: Vec<ApplicationEnv>,
    /// config/runtime.exs when it cannot be evaluated natively, and why.
    pub runtime_config: Option<String>,
    pub runtime_config_error: Option<String>,
    /// The module whose load/0 evaluates config/runtime.exs before the entry.
    pub runtime_loader: Option<String>,
    pub static_atoms: Vec<String>,
    /// Modules a BEAM node running the project could load, for
    /// UndefinedFunctionError messages.
    pub available_modules: Vec<String>,
    /// The directory of the frontend that wrote the frame, whose files
    /// source-map.json names relative to it.
    pub frontend_directory: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApplicationSpec {
    pub app: String,
    pub dependencies: Vec<String>,
    #[serde(default)]
    pub included: Vec<String>,
    pub start: Option<ApplicationStart>,
    #[serde(default)]
    pub modules: Vec<String>,
    #[serde(default)]
    pub metadata: BTreeMap<String, Expr>,
    #[serde(default)]
    pub defaults: BTreeMap<String, Expr>,
    #[serde(default)]
    pub persisted: BTreeMap<String, Expr>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApplicationStart {
    pub module: String,
    pub argument: Expr,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApplicationEnv {
    pub app: String,
    pub key: String,
    pub value: Expr,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScriptEntry {
    pub module: String,
    pub name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Function {
    pub module: String,
    #[serde(default)]
    pub entry_source: Option<String>,
    #[serde(default)]
    pub module_atom: Option<String>,
    pub name: String,
    pub arity: usize,
    #[serde(default)]
    pub function_mfa: Option<String>,
    #[serde(default)]
    pub inspect_ignores_options: bool,
    #[serde(default)]
    pub adapter_fallback: bool,
    /// A compiler-provided definition, rather than part of the input project.
    #[serde(default)]
    pub native_helper: bool,
    /// Where original Elixir or Erlang code came from, if it did.
    #[serde(default)]
    pub provenance: Option<String>,
    /// Verified standard macro expansions attributed to this definition.
    #[serde(default)]
    pub original_macro_expansions: Option<BTreeMap<String, u64>>,
    pub public: bool,
    #[serde(default)]
    pub direct_float_frame: Option<DirectFloatFrame>,
    #[serde(default)]
    pub native_frame_file: Option<String>,
    #[serde(default)]
    pub lifted: bool,
    #[serde(default)]
    pub stack_origin: Option<StackOrigin>,
    #[serde(default)]
    pub enumerable_source: Option<EnumerableSource>,
    #[serde(default)]
    pub enumerable_reduce_wrapper: bool,
    #[serde(default)]
    pub enumerable_completion: Option<EnumerableCompletion>,
    #[serde(default)]
    pub enumerable_origin: Option<String>,
    /// Argument positions that are receivers of `receiver.name(args)` calls.
    #[serde(default)]
    pub module_params: Vec<usize>,
    /// Non-receiver atoms whose values select a clause, function or map key.
    /// Keep these out of configuration module provenance.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub literal_params: Vec<usize>,
    /// Parameters forwarded as OTP registration tuples. The tuple is data,
    /// even when its directory field selects a callback module.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub registration_params: Vec<usize>,
    /// Parameters supplying the argument list to apply/3. Its length
    /// selects an export even when all arguments share a layout.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub apply_args: Vec<usize>,
    /// Application and key arguments forwarded to environment reads.
    #[serde(default)]
    pub read_params: Vec<usize>,
    /// Positions forwarded as a whole value to a configuration write.
    /// Derived by the independent frontend, never accepted from a frame.
    #[cfg(feature = "independent")]
    #[serde(skip)]
    pub write_params: Vec<usize>,
    #[serde(default)]
    pub struct_constructor: Option<StructConstructor>,
    pub span: Span,
    #[serde(default)]
    pub specs: Vec<Spec>,
    pub implementation: Option<Implementation>,
}

impl Function {
    pub fn native_keyword_fetch(&self) -> bool {
        self.native_helper && self.module == "Keyword" && self.name == "fetch!" && self.arity == 2
    }

    pub fn specializes_atom(&self, index: usize) -> bool {
        self.module_params.contains(&index) || self.literal_params.contains(&index)
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DirectFloatFrame {
    Bare,
    Multiply,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StructConstructor {
    pub fields: Vec<String>,
    pub inspection: Option<StructInspection>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StackOrigin {
    pub name: String,
    pub arity: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WithFailureFrame {
    pub name: String,
    pub arity: usize,
    pub caller: Option<StackOrigin>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnumerableSource {
    List,
    Range,
    ListOrRange,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnumerableCompletion {
    Success,
    Result,
    Transform,
    Always,
    Mixed,
    Scoped(Box<EnumerableCompletion>),
}

impl EnumerableCompletion {
    pub fn observes_result(&self) -> bool {
        match self {
            Self::Scoped(nested) => nested.observes_result(),
            Self::Result | Self::Transform => true,
            Self::Success | Self::Always | Self::Mixed => false,
        }
    }

    pub fn transforms_result(&self) -> bool {
        match self {
            Self::Scoped(nested) => nested.transforms_result(),
            Self::Transform => true,
            Self::Success | Self::Result | Self::Always | Self::Mixed => false,
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Spec {
    Signature {
        span: Span,
        arguments: Vec<SpecRoot>,
        result: SpecRoot,
    },
    Unsupported {
        span: Span,
        description: String,
    },
}

/// Several signatures can share an argument or result type. Captures
/// still contain an ordinary type in each position.
#[derive(Clone, Deserialize)]
#[serde(from = "SpecType")]
pub struct SpecRoot(std::rc::Rc<SpecType>);

impl From<SpecType> for SpecRoot {
    fn from(ty: SpecType) -> Self {
        Self(std::rc::Rc::new(ty))
    }
}

impl std::ops::Deref for SpecRoot {
    type Target = SpecType;

    fn deref(&self) -> &SpecType {
        &self.0
    }
}

impl Spec {
    pub fn span(&self) -> &Span {
        match self {
            Self::Signature { span, .. } | Self::Unsupported { span, .. } => span,
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SpecType {
    Pid,
    Reference,
    Any,
    Atom,
    /// Constructed directly from an expanded literal. No change to EXNF.
    #[cfg(feature = "independent")]
    #[serde(skip)]
    LiteralAtom {
        name: String,
    },
    Binary,
    AnyMap,
    EmptyMap,
    Float,
    Integer,
    NonNegInteger,
    PosInteger,
    NegInteger,
    Number,
    /// The result of a function that never returns.
    NoReturn,
    List {
        element: Box<SpecType>,
    },
    Map {
        key: Box<SpecType>,
        value: Box<SpecType>,
    },
    Tuple {
        fields: Vec<SpecType>,
    },
    Union {
        members: Vec<SpecType>,
    },
    Unsupported {
        description: String,
    },
}

mod expression;
pub use expression::*;
mod inspection;
pub use inspection::*;

/// A frame is the EXNF magic, a protocol version, and two sections, each a
/// big-endian u32 length and JSON: the file table, an array of paths that
/// spans refer to by index, then the packet.
pub fn decode(mut frame: impl Read) -> io::Result<Packet> {
    let mut header = [0; 6];
    frame.read_exact(&mut header)?;
    let [a, b, c, d, version_hi, version_lo] = header;
    if [a, b, c, d] != *b"EXNF" {
        return Err(invalid("invalid frontend frame header"));
    }
    let version = u16::from_be_bytes([version_hi, version_lo]);
    if version != VERSION {
        return Err(invalid(format!(
            "unsupported frontend protocol version {version}"
        )));
    }
    let files = section(&mut frame)?;
    let packet = section(&mut frame)?;
    if frame.read(&mut [0])? != 0 {
        return Err(invalid("unexpected bytes after the frontend frame"));
    }
    let files: Vec<String> =
        serde_json::from_slice(&files).map_err(|error| invalid(error.to_string()))?;
    crate::diagnostic::with_frame_files(files, || {
        serde_json::from_slice(&packet).map_err(|error| invalid(error.to_string()))
    })
}

fn section(frame: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut size = [0; 4];
    frame.read_exact(&mut size)?;
    let size = u32::from_be_bytes(size) as usize;
    if size > MAX_FRAME {
        return Err(invalid(format!(
            "frontend frame section of {size} bytes exceeds {MAX_FRAME} bytes"
        )));
    }
    let mut payload = vec![0; size];
    frame.read_exact(&mut payload)?;
    Ok(payload)
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

// An expanded pair can assign the same span to both atoms. Preserve
// the exact token for receiver analysis separately from the enclosing
// expression's diagnostic span. Synthetic ids may repeat across files.
#[cfg(feature = "independent")]
#[derive(Default)]
pub(crate) struct TupleSites(BTreeMap<String, Vec<TupleAlias>>);

#[cfg(feature = "independent")]
struct TupleAlias {
    file: String,
    span: (u32, u32),
    name: String,
    token: (usize, usize),
}

#[cfg(feature = "independent")]
impl TupleSites {
    pub fn record(&mut self, expr: &Expr, token: (usize, usize)) {
        if let Node::Atom { value, .. } = &expr.node {
            self.0.entry(expr.id.clone()).or_default().push(TupleAlias {
                file: expr.span.file.clone(),
                span: (expr.span.line, expr.span.column),
                name: value.clone(),
                token,
            });
        }
    }

    pub fn take_from(&mut self, other: &mut Self) {
        for (id, aliases) in std::mem::take(&mut other.0) {
            self.0.entry(id).or_default().extend(aliases);
        }
    }

    pub fn token(&self, id: &str, span: &Span, name: &str) -> Option<(usize, usize)> {
        let mut matching = self.0.get(id)?.iter().filter(|a| {
            a.file == span.file && a.span == (span.line, span.column) && a.name == name
        });
        let token = matching.next()?.token;
        matching.all(|a| a.token == token).then_some(token)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILES: &[u8] = br#"["lib/a.ex"]"#;

    fn frame(version: u16, size: u32, payload: &[u8]) -> Vec<u8> {
        [
            b"EXNF",
            &version.to_be_bytes()[..],
            &(FILES.len() as u32).to_be_bytes()[..],
            FILES,
            &size.to_be_bytes()[..],
            payload,
        ]
        .concat()
    }

    #[test]
    fn independently_framed_packet_and_corrupt_controls() {
        let bytes = br#"{"status":"ok","diagnostics":[],"functions":[]}"#;
        let size = bytes.len() as u32;
        assert!(matches!(
            decode(&frame(2, size, bytes)[..]),
            Ok(Packet::Ok(_))
        ));
        for bad in [
            frame(1, size, bytes),
            frame(2, MAX_FRAME as u32 + 1, b""),
            frame(2, size - 1, bytes),
            frame(2, size + 1, bytes),
            frame(2, size, &bytes[..size as usize - 1]),
        ] {
            assert!(decode(&bad[..]).is_err());
        }
    }

    #[test]
    fn spans_refer_to_the_file_table() {
        let packet = |file: &str| {
            format!(
                r#"{{"status":"ok","functions":[],"diagnostics":[{{"code":"EXN-T","severity":"error","message":"m","path":[],"span":{{"file":{file},"line":2,"column":3}}}}]}}"#
            )
        };
        let indexed = packet("0");
        let Ok(Packet::Ok(decoded)) =
            decode(&frame(2, indexed.len() as u32, indexed.as_bytes())[..])
        else {
            panic!("an indexed span decodes");
        };
        let diagnostics = decoded.diagnostics;
        let span = diagnostics[0].span.as_ref().expect("span");
        assert_eq!(
            (span.file.as_str(), span.line, span.end_line),
            ("lib/a.ex", 2, None)
        );
        let unknown = packet("1");
        assert!(decode(&frame(2, unknown.len() as u32, unknown.as_bytes())[..]).is_err());
    }

    #[test]
    fn unknown_node_variants_and_unbounded_nesting_fail() {
        let unknown = br#"{"kind":"unassigned","items":[]}"#;
        assert!(serde_json::from_slice::<Node>(unknown).is_err());
        let deeply_nested = format!("{}0{}", "[".repeat(512), "]".repeat(512));
        let packet = format!(r#"{{"status":"ok","diagnostics":[],"functions":{deeply_nested}}}"#);
        assert!(decode(&frame(2, packet.len() as u32, packet.as_bytes())[..]).is_err());
    }
}
