use crate::diagnostic::{Diagnostic, Span};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::io::{self, Read};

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

/// A Mix project's applications and the environment a release starts with.
#[derive(Default)]
pub struct Project {
    /// Exact write destinations of a native runtime loader. A captured
    /// loader has no such proof, so keep it distinct from an empty set.
    #[cfg(feature = "independent")]
    pub runtime_settings: Option<std::collections::BTreeSet<(String, String)>>,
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
    /// Application and key arguments forwarded to environment reads.
    #[serde(default)]
    pub read_params: Vec<usize>,
    #[serde(default)]
    pub struct_constructor: Option<StructConstructor>,
    pub span: Span,
    #[serde(default)]
    pub specs: Vec<Spec>,
    pub implementation: Option<Implementation>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DirectFloatFrame {
    Bare,
    Multiply,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StructInspection {
    pub name: String,
    pub labels: BTreeMap<String, String>,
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
        arguments: Vec<SpecType>,
        result: SpecType,
    },
    Unsupported {
        span: Span,
        description: String,
    },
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
    Any,
    Atom,
    Binary,
    AnyMap,
    EmptyMap,
    Float,
    Integer,
    NonNegInteger,
    PosInteger,
    NegInteger,
    Number,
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

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Implementation {
    Direct {
        params: Vec<u32>,
        body: Expr,
    },
    Clauses {
        #[serde(default)]
        captures: Vec<u32>,
        clauses: Vec<Clause>,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expr {
    pub id: String,
    pub span: Span,
    pub node: Node,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Node {
    Stacktrace,
    AtomWords {
        value: Box<Expr>,
    },
    Atom {
        value: String,
        #[serde(default)]
        inspected: Option<String>,
        #[serde(default)]
        ansi: Option<String>,
    },
    Integer {
        decimal: String,
    },
    Float {
        bits: String,
    },
    Binary {
        hex: String,
    },
    RegexProgram {
        source: String,
        options: Vec<RegexOption>,
        exported: bool,
    },
    Bitstring {
        bit_length: usize,
        hex: String,
    },
    BitBuild {
        segments: Vec<BuildSegment>,
    },
    Variable {
        version: u32,
    },
    Block {
        items: Vec<Expr>,
    },
    EnumerableDelegate {
        source: Box<Expr>,
        domain: EnumerableSource,
    },
    Assignment {
        pattern: Box<Pattern>,
        value: Box<Expr>,
    },
    Case {
        subject: Box<Expr>,
        clauses: Vec<Clause>,
    },
    Receive {
        clauses: Vec<Clause>,
        timeout: Option<(Box<Expr>, Box<Expr>)>,
        #[serde(default)]
        beam_timeout_span: Option<Span>,
    },
    Cond {
        entries: Vec<(Expr, Expr)>,
    },
    With {
        steps: Vec<WithStep>,
        success: Box<Expr>,
        otherwise: Option<Vec<Clause>>,
        #[serde(default)]
        failure_frame: Option<WithFailureFrame>,
    },
    Try {
        body: Box<Expr>,
        success: Option<Vec<Clause>>,
        cleanup: Option<Box<Expr>>,
        rescues: Vec<RescueClause>,
        #[serde(default)]
        catches: Vec<Clause>,
        #[serde(default)]
        exits: Vec<Clause>,
        #[serde(default)]
        errors: Vec<Clause>,
    },
    Raise {
        message: Box<Expr>,
    },
    For {
        steps: Vec<ForStep>,
        result: Box<ForResult>,
        #[serde(default)]
        source_reducer: Option<Box<Expr>>,
    },
    Call {
        module: Option<String>,
        name: String,
        args: Vec<Expr>,
    },
    FunctionRef {
        module: Option<String>,
        #[serde(default)]
        module_atom: Option<String>,
        name: String,
        arity: usize,
        #[serde(default)]
        inspected: Option<String>,
    },
    Closure {
        name: String,
        arity: usize,
        captures: Vec<Expr>,
    },
    Invoke {
        callee: Box<Expr>,
        args: Vec<Expr>,
    },
    /// `receiver.name(args)` with a receiver computed at run time.
    DynamicCall {
        receiver: Box<Expr>,
        name: String,
        arity: usize,
        args: Vec<Expr>,
    },
    Tuple {
        items: Vec<Expr>,
    },
    Map {
        entries: Vec<(Expr, Expr)>,
    },
    MapUpdate {
        map: Box<Expr>,
        key: Box<Expr>,
        value: Box<Expr>,
    },
    MapUpdateBatch {
        map: Box<Expr>,
        entries: Vec<(Expr, Expr)>,
        /// Update order after evaluating the entries in source order.
        order: Vec<usize>,
    },
    Struct {
        module: String,
        fields: Vec<(String, Expr)>,
        declared: Vec<String>,
        #[serde(default)]
        inspection: Option<StructInspection>,
    },
    Field {
        receiver: Box<Expr>,
        name: String,
    },
    List {
        items: Vec<Expr>,
        tail: Option<Box<Expr>>,
    },
    Unsupported {
        description: String,
    },
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegexOption {
    Caseless,
    Dotall,
    Dupnames,
    Extended,
    Export,
    Firstline,
    Multiline,
    NewlineAnyCrlf,
    Ucp,
    Ungreedy,
    Unicode,
}

impl RegexOption {
    pub fn from_atom(name: &str) -> Option<Self> {
        [
            Self::Caseless,
            Self::Dotall,
            Self::Dupnames,
            Self::Extended,
            Self::Export,
            Self::Firstline,
            Self::Multiline,
            Self::Ucp,
            Self::Ungreedy,
            Self::Unicode,
        ]
        .into_iter()
        .find(|option| option.atom_name() == Some(name))
    }

    pub fn atom_name(self) -> Option<&'static str> {
        Some(match self {
            Self::Caseless => "caseless",
            Self::Dotall => "dotall",
            Self::Dupnames => "dupnames",
            Self::Extended => "extended",
            Self::Export => "export",
            Self::Firstline => "firstline",
            Self::Multiline => "multiline",
            Self::Ucp => "ucp",
            Self::Ungreedy => "ungreedy",
            Self::Unicode => "unicode",
            Self::NewlineAnyCrlf => return None,
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RescueClause {
    pub classes: Option<Vec<String>>,
    pub version: Option<u32>,
    pub body: Expr,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clause {
    pub patterns: Vec<Pattern>,
    pub guards: Vec<Expr>,
    pub body: Expr,
    #[serde(default)]
    pub head: Option<ClauseHead>,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClauseHead {
    pub patterns: Vec<String>,
    pub guards: Vec<GuardHead>,
}

#[derive(Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum GuardHead {
    Boolean {
        operator: GuardOperator,
        parenthesized: bool,
        left: Box<GuardHead>,
        right: Box<GuardHead>,
    },
    Check {
        text: String,
    },
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuardOperator {
    And,
    Or,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum WithStep {
    Generator {
        pattern: Pattern,
        guards: Vec<Expr>,
        value: Expr,
    },
    Assignment {
        pattern: Pattern,
        value: Expr,
        span: Option<Span>,
    },
    Effect {
        value: Expr,
    },
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ForStep {
    Generator {
        binary: bool,
        // Boxed so a generator step is not twice the size of a filter.
        pattern: Box<Pattern>,
        guards: Vec<Expr>,
        value: Expr,
    },
    Filter {
        value: Expr,
        check_truth: bool,
    },
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ForResult {
    Collect {
        body: Expr,
        into: Option<Expr>,
        unique: bool,
    },
    Reduce {
        initial: Expr,
        clauses: Vec<Clause>,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pattern {
    pub span: Span,
    pub node: PatternNode,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PatternNode {
    Alias {
        left: Box<Pattern>,
        right: Box<Pattern>,
    },
    Variable {
        version: Option<u32>,
    },
    Wildcard,
    AtomOnly {
        pattern: Box<Pattern>,
    },
    Pin {
        version: Option<u32>,
    },
    Literal {
        value: Expr,
    },
    Tuple {
        items: Vec<Pattern>,
    },
    Fields {
        entries: Vec<(Pattern, Pattern)>,
    },
    List {
        items: Vec<Pattern>,
        tail: Option<Box<Pattern>>,
    },
    Segments {
        segments: Vec<BitSegment>,
    },
    Unsupported {
        description: String,
    },
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum BitSegment {
    Integer {
        span: Span,
        size: NumericBitSize,
        order: BitOrder,
        signed: bool,
        pattern: Pattern,
    },
    Float {
        span: Span,
        size: NumericBitSize,
        order: BitOrder,
        pattern: Pattern,
    },
    Unicode {
        span: Span,
        encoding: BitEncoding,
        order: BitOrder,
        pattern: Pattern,
    },
    LiteralBinary {
        span: Span,
        hex: String,
    },
    Slice {
        span: Span,
        size: Option<Expr>,
        unit: usize,
        pattern: Pattern,
    },
    Unsupported {
        span: Span,
        description: String,
    },
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum NumericBitSize {
    Fixed { width: usize },
    // Boxed so a variable size is not many times the size of a fixed one.
    Variable { value: Box<Expr>, unit: usize },
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum BuildSegment {
    Literal {
        value: Expr,
    },
    Integer {
        value: Expr,
        size: NumericBitSize,
        order: BitOrder,
    },
    Float {
        value: Expr,
        size: NumericBitSize,
        order: BitOrder,
    },
    Unicode {
        value: Expr,
        encoding: BitEncoding,
        order: BitOrder,
    },
    Slice {
        value: Expr,
        size: Option<Expr>,
        unit: usize,
    },
    Unsupported {
        span: Span,
        description: String,
    },
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BitEncoding {
    Utf8,
    Utf16,
    Utf32,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BitOrder {
    Big,
    Little,
    Native,
}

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
