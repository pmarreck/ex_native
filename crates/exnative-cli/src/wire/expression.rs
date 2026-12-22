//! Expression, pattern and clause nodes shared by frontend lowerings.
use super::{EnumerableSource, StructInspection, WithFailureFrame};
use crate::diagnostic::Span;
use serde::Deserialize;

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
        #[serde(default)]
        error_info: bool,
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
