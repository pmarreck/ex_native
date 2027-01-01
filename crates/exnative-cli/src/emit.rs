use crate::analysis::Capability;
mod actor_frames;
mod app_env;
mod append;
mod application;
mod arithmetic_blame;
mod binary_atoms;
mod binary_pattern;
mod binary_search;
mod bit_build;
mod case;
mod case_label;
mod certain_rescue;
mod clause_report;
mod comprehension;
mod cons_loop;
mod decode_packet;
mod default_value;
mod diagnostic_text;
mod equality;
mod erlang_error;
mod etf;
mod ets;
mod ets_projection;
mod exception;
mod exit_text;
mod failure_site;
mod file_handle;
mod file_info;
mod filelib_name;
mod flat_codepoint;
mod frame_file;
mod gen_server;
mod host_name;
mod inet;
mod inet_text;
mod inspect;
mod iodata;
mod layout;
mod library_frames;
mod list_myers;
mod live_callers;
mod local_nodes;
mod loop_label;
mod map_keys;
mod map_replacement;
mod maps;
mod math;
mod message_inspection;
mod moves;
mod nested_codepoint;
mod nested_grapheme;
mod order;
mod otp_frame;
mod path_chardata;
mod persistent_term;
mod portable_term_hash;
mod posix_time;
mod process_flags;
mod process_info;
mod process_monitor;
mod process_names;
mod process_spawn;
mod process_timer;
mod prune;
mod raw_grapheme;
mod references;
mod regex_raw;
mod resource;
mod send_file;
mod socket_active;
mod socket_options;
mod source_map;
mod source_stack;
mod split_keyword;
mod strict_float;
mod string_utf8;
mod struct_construction;
mod supervisor;
mod system_info;
mod tail;
mod tcp;
mod time_warnings;
mod tls;
mod traced_atom;
mod tuple_set;
mod udp;
mod unicode_conversion;
mod unique_integer;
mod unread;
mod vacate;
mod view;
mod wildcard;
mod window;

use crate::analysis::UnitSource;
use crate::analysis::atom_words::{self, Domains, WordError};
use crate::analysis::{
    Active, ActorIdentityKind, AtomSpelling, CatchErrorLayout, CatchReason, DecodePacketCall,
    FailureLayout, GivenOption, HttpLineTypes, HttpTypes, InetCall, InetOperation, InetTextCall,
    InetTextOperation, IpFamily, LibraryException, MathLibrary, OptionLiteral, PacketType,
    RawErrorKind, SocketMessages, SocketOption, SocketOptionsCall, SystemEnvOp,
    UNSUPPORTED_PACKET_TYPES, UdpCall, UdpOperation, UriTypes,
};
use crate::analysis::{
    ActorFailures, Adapter, BitPosition, BooleanOp, ChardataMode, Clock, CollectionArm,
    CollectorValue, DotFieldAccess, DotFieldFailure, EtfPayload, ExprKind, Filename, ForDomain,
    FunctionId, FunctionTail, GraphemeOp, GraphemeRange, ListAccess, ListDomain, ListEnd,
    ListFallback, ListOperation, ListPredicate, MatchException, MatchStep, NATIVE_TIME_PARTS,
    OutputChannel, Program, Projection, RadixOp, RaiseKind, RandomAlgorithm, RegexCapture,
    RegexRun, RescueMessage, SpawnSignal, StringCaseMode, StringCaseTransform, StringMatch, Target,
    TcpCall, TcpOperation, TransferKind, TrimOp, Type, TypedExpr, actor_division_name,
    cond_failure_span, puts_types,
};
use crate::command_line::ApplicationProfile;
use crate::compare::Comparison;
use crate::diagnostic::Span;
use crate::ffi::{Callback, Parameter, Prototype, Scalar, Value as CValue};
use crate::map_order::MapOrder;
use crate::shapes::{Repr, Shape, Shapes};
use crate::type_predicate::TypePredicate;
use crate::wire::{BitOrder, RegexOption};
use equality::{Equality, map_lookup, needs_structural};
use serde::Serialize;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::Path;

const MANIFEST: &str = r#"[package]
name = "exnative-application"
version = "0.0.0"
edition = "2024"
publish = false

[profile.release]
opt-level = "s"
lto = "fat"
codegen-units = 1
panic = "abort"
strip = "symbols"
"#;

const LOCK: &str = r#"version = 4

[[package]]
name = "exnative-application"
version = "0.0.0"
"#;

// A separate application package keeps the compiler's Cargo workspace and
// feature resolution out of the application build.
const WORKSPACE: &str = "\n[workspace]\n";
const BIGINT_DEPENDENCY: &str =
    "ibig = { version = \"=0.3.6\", default-features = false, features = [\"std\"] }";
const GRAPHEME_DEPENDENCY: &str = "unicode-segmentation = \"=1.12.0\"";
const DLMALLOC_DEPENDENCY: &str = "dlmalloc = { version = \"=0.2.14\", features = [\"global\"] }";
const TOKIO_DEPENDENCY: &str = "tokio = { version = \"=1.48.0\", default-features = false, features = [\"rt-multi-thread\", \"sync\", \"time\"] }";
const TOKIO_NET_DEPENDENCY: &str = "tokio = { version = \"=1.48.0\", default-features = false, features = [\"net\", \"rt-multi-thread\", \"sync\", \"time\"] }";
// Tokio needs all of its features too.
const SOCKET2_DEPENDENCY: &str =
    "socket2 = { version = \"=0.6.5\", default-features = false, features = [\"all\"] }";
const LIBC_DEPENDENCY: &str = "libc = { version = \"=0.2.191\", default-features = false }";
pub(crate) const REGEX_FEATURES: &[&str] = &["regex-jit"];
pub(crate) const ACTOR_CAPABILITY_FEATURES: &[&str] = &[
    "tcp",
    "udp",
    "active-sockets",
    "send-file",
    "actor-aliases",
    "actor-global",
    "application-environment-controller",
    "actor-timers",
    "actor-saved-calls",
    "actor-status",
    "actor-location",
    "actor-random",
    "actor-client-frames",
    "actor-ets",
    "actor-raw-file",
    "actor-group-leader",
    "actor-application-groups",
    "actor-kernel-group-leader",
];

#[derive(Clone, Copy)]
struct Representation<'a> {
    traced_atom: bool,
    outline_raises: bool,
    cons: Option<&'a cons_loop::Plan<'a>>,
    diagnostic_shapes: &'a std::cell::RefCell<BTreeSet<usize>>,
    /// Whether an error of this program shows a value on lines of its own.
    lays_out_terms: &'a std::cell::Cell<bool>,
    /// The struct layouts whose own inspector an error message calls.
    message_inspections: &'a BTreeMap<usize, TypedExpr>,
    /// Inside of what such an inspector calls (emit/message_inspection.rs).
    in_message: bool,
    map_order: MapOrder,
    owned_binary: bool,
    chardata: bool,
    bigint: bool,
    integer_runtime: bool,
    native_arithmetic: bool,
    float_diagnostic_text: bool,
    shapes: &'a Shapes,
    transfer_type: Type,
    match_exception_terms: &'a [Type],
    atom_words: &'a Domains,
    atom_table: bool,
    suspending: &'a BTreeSet<FunctionId>,
    boxed_futures: &'a BTreeSet<FunctionId>,
    asynchronous_push: bool,
    actor_context: bool,
    server_stack: bool,
    track_function: bool,
    reading_process_dictionary: bool,
    hibernation: bool,
    active_sockets: bool,
    record_calls: bool,
    application_start: bool,
    application_lifecycle: bool,
    environment_controller: bool,
    inside_environment_controller: bool,
    actor_message: Option<Type>,
    ets_row: Option<Type>,
    actor_exit: Type,
    actor_failures: Option<&'a ActorFailures>,
    /// Whether each error keeps its place: an actor program reports those of
    /// every process, and a handler may read the stack.
    locates_failures: bool,
    /// Whether reports name the place of every error, also of one without the
    /// frame of its built-in or library function.
    reports_places: bool,
    actor_frames: &'a actor_frames::Frames<'a>,
    handlers: &'a certain_rescue::Handlers,
    keeps_process: bool,
    /// The built-ins that are the last call of a function and leave no frame
    /// of it.
    replaced_callers: &'a actor_frames::Frames<'a>,
    client_frames: &'a actor_frames::Frames<'a>,
    compiled_frame_files: &'a BTreeMap<&'a FunctionId, (&'a str, &'a str)>,
    /// The frontend's directory, whose files a frame names relative to it.
    frontend_directory: Option<&'a str>,
    warning_callers: Option<&'a time_warnings::Callers>,
    paths: Option<&'a live_callers::Paths<'a>>,
    native_float_multiply: &'a actor_frames::FloatMultiplySites<'a>,
    /// The sites of arithmetic on an operand that may not be a number whose
    /// native report blames the operation (emit/arithmetic_blame.rs).
    arithmetic_blame: &'a actor_frames::ArithmeticBlameSites<'a>,
    optional_guard_bindings: Option<&'a BTreeMap<u32, usize>>,
    /// Each function's parameter layouts, which a recursive call can widen
    /// beyond its argument's layout.
    parameters: &'a BTreeMap<FunctionId, Vec<Type>>,
}

#[derive(Serialize)]
struct Mapping<'a> {
    generated_line: usize,
    node: &'a str,
    source: &'a Span,
}

pub fn package(
    program: &Program,
    directory: &Path,
    small_allocator: bool,
    profile: ApplicationProfile,
    preference: crate::runtime_alternatives::Preference,
    map_order: MapOrder,
    core_math: Option<&Path>,
) -> io::Result<Vec<u8>> {
    let indices: BTreeMap<_, _> = program
        .functions
        .keys()
        .enumerate()
        .map(|(index, id)| (id, index))
        .collect();
    let indices = &indices;
    let mut rust = String::new();
    let actors = program.target == Target::Actor;
    if actors {
        // Checking Send through GenServer's default report, Logger and
        // its asynchronous device crosses more than 256 nested trait
        // obligations. This is rustc's compile-time trait query depth.
        rust.push_str("#![recursion_limit = \"512\"]\n");
    }
    let file_info = program
        .reachability
        .capabilities
        .contains_key(&Capability::FILE_INFO);
    if file_info {
        rust.push_str("#![cfg_attr(windows, feature(windows_by_handle))]\n\n");
    }
    if program
        .reachability
        .capabilities
        .contains_key(&Capability::TAIL_BECOME)
    {
        rust.push_str("#![feature(explicit_tail_calls)]\n");
        rust.push_str("#![allow(incomplete_features, reason = \"functions that tail call each other are faster with it than with a dispatcher, and tests cover it\")]\n\n");
    }
    let records: BTreeMap<_, _> = program
        .foreign
        .values()
        .chain(&program.shared_foreign)
        .flat_map(Prototype::records)
        .map(|record| (&record.tag, record))
        .collect();
    for record in records.values() {
        let name = record.rust();
        writeln!(rust, "#[repr(C)]\nstruct {name} {{").unwrap();
        for (index, field) in record.fields.iter().enumerate() {
            let scalar = field.scalar.rust();
            let ty = field
                .count
                .map_or_else(|| scalar.to_owned(), |count| format!("[{scalar}; {count}]"));
            writeln!(rust, "    f{index}: {ty},").unwrap();
        }
        rust.push_str("}\n\n");
    }
    for prototype in program.foreign.values() {
        let parameters = prototype
            .parameters
            .iter()
            .enumerate()
            .map(|(index, parameter)| match parameter {
                Parameter::Value(value) => format!("arg{index}: {}", value.rust()),
                Parameter::BorrowedBytes => format!("arg{index}: *const u8, len{index}: usize"),
                Parameter::BorrowedArray { scalar, .. } => {
                    format!("arg{index}: *const {}", scalar.rust())
                }
                Parameter::Callback(signature) => format!(
                    "arg{index}: {}, context{index}: *mut std::ffi::c_void",
                    signature.rust()
                ),
            })
            .collect::<Vec<_>>()
            .join(", ");
        writeln!(rust, "unsafe extern \"C\" {{\n    #[link_name = {:?}]\n    fn exn_c_{}({parameters}) -> {};\n}}\n",
            prototype.symbol, prototype.symbol, prototype.result.rust()).unwrap();
    }
    if program
        .reachability
        .capabilities
        .contains_key(&Capability::SCOPED_C_CALLBACK)
    {
        let bridges: BTreeMap<_, _> = program
            .foreign
            .values()
            .chain(&program.shared_foreign)
            .flat_map(|prototype| &prototype.parameters)
            .filter_map(|parameter| match parameter {
                Parameter::Callback(signature) => Some((signature.bridge(), signature)),
                _ => None,
            })
            .collect();
        for (bridge, signature) in bridges {
            emit_callback_bridge(&mut rust, &bridge, signature);
        }
        rust.push_str(include_str!("runtime/foreign_callback.rs"));
        rust.push('\n');
    }
    if program
        .reachability
        .capabilities
        .contains_key(&Capability::C_FFI_OWNED)
    {
        rust.push_str(include_str!("runtime/foreign_handle.rs"));
        rust.push('\n');
    }
    if !program.shared_foreign.is_empty() {
        rust.push_str(include_str!("runtime/shared_library.rs"));
        rust.push('\n');
    }
    let actor_context = program
        .reachability
        .capabilities
        .contains_key(&Capability::ACTOR_CONTEXT);
    let shared_types = if actor_context {
        "std::sync::{Arc as ExnShared, OnceLock as ExnOnceCell}"
    } else {
        "std::{rc::Rc as ExnShared, cell::OnceCell as ExnOnceCell}"
    };
    writeln!(rust, "#[allow(unused_imports)]\nuse {shared_types};").unwrap();
    let mut mappings = Vec::new();
    let argv = program
        .reachability
        .adapters
        .contains_key(Adapter::Argv.name());
    let join = program
        .reachability
        .capabilities
        .contains_key(&Capability::BINARY_ASSEMBLY);
    let bigint = program.uses_bigint();
    let graphemes = program.uses_graphemes();
    let myers_difference = program
        .reachability
        .capabilities
        .contains_key(&Capability::STRING_MYERS_DIFFERENCE);
    let split_words = program
        .reachability
        .capabilities
        .contains_key(&Capability::SPLIT_WORDS);
    let replace_prefix = program
        .reachability
        .capabilities
        .contains_key(&Capability::BINARY_REPLACE_PREFIX);
    let split_pattern = program
        .reachability
        .capabilities
        .contains_key(&Capability::SPLIT_BINARY_PATTERN);
    let split_grapheme_pattern = program
        .reachability
        .capabilities
        .contains_key(&Capability::SPLIT_GRAPHEME_PATTERN);
    let trim_whitespace = program
        .reachability
        .capabilities
        .contains_key(&Capability::TRIM_WHITESPACE);
    let trim_pattern = program
        .reachability
        .capabilities
        .contains_key(&Capability::TRIM_PATTERN);
    let capabilities = &program.reachability.capabilities;
    let client_frames = actor_frames::clients(program);
    let posix_calendar = capabilities.contains_key(&Capability::POSIX_CALENDAR);
    let local_calendar = program.uses_local_calendar();
    let binary_jaro = capabilities.contains_key(&Capability::BINARY_JARO);
    let binary_titlecase = capabilities.contains_key(&Capability::BINARY_TITLECASE);
    let list_titlecase = capabilities.contains_key(&Capability::LIST_TITLECASE);
    if capabilities.contains_key(&Capability::SPLIT_KEYWORD_OPTIONS) {
        rust.push_str(include_str!("runtime/split_keyword.rs"));
        rust.push('\n');
    }
    if capabilities.contains_key(&Capability::UNIQUE_INTEGER) {
        rust.push_str(include_str!("runtime/unique_integer.rs"));
        rust.push('\n');
    }
    if capabilities.contains_key(&Capability::DYNAMIC_TUPLE_SET) {
        rust.push_str(include_str!("runtime/tuple_update.rs"));
        rust.push('\n');
    }
    let filesystem_wildcard = capabilities.contains_key(&Capability::FILESYSTEM_WILDCARD);
    let safe_relative = capabilities.contains_key(&Capability::FILESYSTEM_SAFE_RELATIVE);
    let filename_chardata = capabilities.contains_key(&Capability::FILENAME_CHARDATA);
    let filenames = capabilities.contains_key(&Capability::FILENAME)
        || filename_chardata
        || filesystem_wildcard
        || safe_relative;
    let ets_ordered = capabilities.contains_key(&Capability::ETS_ORDERED_KEYS);
    if ets_ordered || capabilities.contains_key(&Capability::ETS_PATTERN) {
        rust.push_str(include_str!("runtime/ets_variable.rs"));
        rust.push_str(include_str!("runtime/ets_pattern.rs"));
        rust.push('\n');
    }
    let ets_match_spec = capabilities.contains_key(&Capability::ETS_MATCH_SPEC);
    let ets_projection = capabilities.contains_key(&Capability::ETS_SELECT_PROJECTION);
    if ets_match_spec {
        rust.push_str(include_str!("runtime/ets_match_spec.rs"));
    }
    if ets_ordered || ets_match_spec {
        rust.push_str(include_str!("runtime/ets_term_order.rs"));
        let wide_float = if bigint {
            "let magnitude = IBig::from(ibig::UBig::from_le_bytes(magnitude));
             let integer = Integer::normalize(if negative { -magnitude } else { magnitude });
             compare_big_float(&integer, float)"
        } else {
            "let _ = (negative, magnitude, float); unreachable!(\"wide integer in fixed-width ETS\")"
        };
        writeln!(rust, "fn ets_compare_wide_float(negative: bool, magnitude: &[u8], float: f64) -> std::cmp::Ordering {{ {wide_float} }}").unwrap();
    }
    let string_case = capabilities.contains_key(&Capability::STRING_CASE_CONVERSION);
    let unicode_normalization = capabilities.contains_key(&Capability::UNICODE_NORMALIZATION);
    let compiled_binary_pattern = capabilities.contains_key(&Capability::COMPILED_BINARY_PATTERN);
    let binary_first_match = capabilities.contains_key(&Capability::BINARY_FIRST_MATCH);
    let binary_cut = capabilities.contains_key(&Capability::BINARY_CUT);
    let regex = program.uses_regex();
    let etf_worker = program
        .reachability
        .capabilities
        .contains_key(&Capability::ETF_WORKER);
    let random = program
        .reachability
        .capabilities
        .contains_key(&Capability::RANDOM);
    let random_bounded = capabilities.contains_key(&Capability::BOUNDED_RANDOM_UNIFORM);
    let random_integer =
        capabilities.contains_key(&Capability::LEGACY_RANDOM_UNIFORM) || random_bounded;
    let regex_replace = program
        .reachability
        .capabilities
        .contains_key(&Capability::REGEX_REPLACE);
    let regex_split = program
        .reachability
        .capabilities
        .contains_key(&Capability::REGEX_SPLIT);
    let regex_scan = program
        .reachability
        .capabilities
        .contains_key(&Capability::REGEX_SCAN);
    let regex_escape = program
        .reachability
        .capabilities
        .contains_key(&Capability::REGEX_ESCAPE);
    let float_text = program.uses_float_text();
    let float_parsing = program
        .reachability
        .capabilities
        .contains_key(&Capability::FLOAT_PARSING);
    let strict_float_parsing = capabilities.contains_key(&Capability::STRICT_FLOAT_PARSING);
    let repair_utf8 = capabilities.contains_key(&Capability::UTF8_STRING_REPAIR);
    let byte_slice_utf8 = capabilities.contains_key(&Capability::UTF8_BYTE_SLICE);
    let utf8_traits = capabilities.contains_key(&Capability::UTF8_CHARACTER_TRAITS);
    let float_round = program
        .reachability
        .capabilities
        .contains_key(&Capability::FLOAT_ROUND);
    let binary_part = program
        .reachability
        .capabilities
        .contains_key(&Capability::BINARY_PART);
    let binary_copy = program
        .reachability
        .capabilities
        .contains_key(&Capability::BINARY_COPY);
    let codepoints = program
        .reachability
        .capabilities
        .contains_key(&Capability::UTF8_CODEPOINTS);
    let grapheme_slices = program
        .reachability
        .capabilities
        .contains_key(&Capability::GRAPHEME_SLICES);
    let bit_writer = program
        .reachability
        .capabilities
        .contains_key(&Capability::BIT_WRITER);
    let bit_runtime = bit_writer
        || program
            .reachability
            .capabilities
            .contains_key(&Capability::BIT_SEGMENTS);
    let parsing = program
        .reachability
        .capabilities
        .contains_key(&Capability::INTEGER_PARSING);
    let integer_prefix = program
        .reachability
        .capabilities
        .contains_key(&Capability::INTEGER_PREFIX);
    let formatting = program
        .reachability
        .capabilities
        .contains_key(&Capability::INTEGER_FORMATTING);
    let chardata = program
        .reachability
        .capabilities
        .contains_key(&Capability::UTF8_CHARDATA);
    let scalar_inspection = filename_chardata
        || program
            .reachability
            .capabilities
            .contains_key(&Capability::SCALAR_INSPECTION);
    let exception_message = program
        .reachability
        .capabilities
        .contains_key(&Capability::EXCEPTION_MESSAGE);
    let match_exception_terms = program.match_exception_terms();
    let finite_atom_words = !program.atom_words.is_empty();
    let binary_atoms = capabilities.contains_key(&Capability::BINARY_ATOM_PARSING);
    let charlist_atoms = capabilities.contains_key(&Capability::CHARLIST_ATOM_PARSING);
    let atom_table = ets_projection || charlist_atoms || binary_atoms;
    let interned_atom_words = atom_table && finite_atom_words;
    let handlers = certain_rescue::Handlers::collect(program);
    let (actor_frames, native_arithmetic, native_float_multiply, arithmetic_blame) =
        actor_frames::collect(program);
    let replaced_callers = actor_frames::replaced_callers(program);
    let compiled_frame_files = program
        .functions
        .values()
        .filter_map(|function| {
            let file = function.native_frame_file.as_deref()?;
            Some((&function.origin, (function.span.file.as_str(), file)))
        })
        .collect();
    let paths = live_callers::Paths::collect(program);
    let warning_callers = capabilities
        .contains_key(&Capability::TIME_UNIT_WARNING)
        .then(|| time_warnings::collect(program));
    let nested_graphemes = capabilities.contains_key(&Capability::NESTED_UNICODE_GRAPHEME);
    let improper_codepoints = capabilities.contains_key(&Capability::IMPROPER_UNICODE_CODEPOINT);
    let parameters: BTreeMap<FunctionId, Vec<Type>> = program
        .functions
        .iter()
        .map(|(id, function)| {
            (
                id.clone(),
                function.params.iter().map(|(_, ty)| *ty).collect(),
            )
        })
        .collect();
    let socket_messages = program.socket_messages();
    // The exit reason of a process keeps the message of its exception.
    let exit_messages = program
        .actor_failures
        .as_ref()
        .is_some_and(|failures| !failures.raised.is_empty() || !failures.library.is_empty());
    let representation = Representation {
        traced_atom: traced_atom::needed(program),
        outline_raises: false,
        cons: None,
        diagnostic_shapes: &std::cell::RefCell::new(BTreeSet::new()),
        lays_out_terms: &std::cell::Cell::new(false),
        message_inspections: &program.message_inspections,
        in_message: false,
        map_order,
        owned_binary: exit_messages
            || chardata
            || nested_graphemes
            || improper_codepoints
            || capabilities.contains_key(&Capability::RAW_FILE)
            || file_info
            || capabilities.contains_key(&Capability::IODATA)
            || program
                .reachability
                .capabilities
                .contains_key(&Capability::OS_PROCESS_ID_BINARY)
            || ets_projection
            || program.uses_network()
            || program
                .reachability
                .adapters
                .contains_key("ExNative.ETF.serve_binary/1")
            || program
                .reachability
                .capabilities
                .contains_key(&Capability::ETF_OWNED_BINARY)
            || scalar_inspection
            || exception_message
            || program
                .reachability
                .capabilities
                .contains_key(&Capability::CATCH_ERROR)
            || finite_atom_words
            || split_words
            || filenames
            || capabilities.contains_key(&Capability::PACKET_DECODING)
            || capabilities.contains_key(&Capability::WORKING_DIRECTORY_BINARY)
            || capabilities.contains_key(&Capability::HOME_DIRECTORY_BINARY)
            || capabilities.contains_key(&Capability::READ_FILE)
            || capabilities.contains_key(&Capability::STANDARD_INPUT)
            || capabilities.contains_key(&Capability::REGISTRY_LOCK_IDENTITY)
            || capabilities.contains_key(&Capability::LIST_DIRECTORY)
            || capabilities.contains_key(&Capability::FILESYSTEM_MUTATION)
            || capabilities.contains_key(&Capability::WRITE_FILE)
            || capabilities.contains_key(&Capability::COPY_FILE)
            || capabilities.contains_key(&Capability::FILESYSTEM_TYPE)
            || capabilities.contains_key(&Capability::FILESYSTEM_READ_LINK)
            || capabilities.contains_key(&Capability::FILESYSTEM_CREATE_LINK)
            || capabilities.contains_key(&Capability::FILESYSTEM_RENAME)
            || replace_prefix
            || repair_utf8
            || byte_slice_utf8
            || split_pattern
            || trim_whitespace
            || trim_pattern
            || string_case
            || unicode_normalization
            || compiled_binary_pattern
            || binary_cut
            || argv
            || join
            || formatting
            || float_text
            || program
                .reachability
                .capabilities
                .contains_key(&Capability::FLOAT_SCIENTIFIC)
            || float_parsing
            || integer_prefix
            || bit_runtime
            || regex_replace
            || capabilities.contains_key(&Capability::REGEX_VERSION)
            || regex_split
            || regex_escape
            || binary_part
            || binary_copy
            || program
                .reachability
                .capabilities
                .contains_key(&Capability::REGEX_COMPILE)
            || program
                .reachability
                .capabilities
                .contains_key(&Capability::RESCUE_RUNTIME_ERROR)
            || program
                .reachability
                .capabilities
                .contains_key(&Capability::RESCUE_ARGUMENT_ERROR)
            || program
                .reachability
                .capabilities
                .contains_key(&Capability::RESCUE_SYSTEM_LIMIT_ERROR)
            || program
                .reachability
                .capabilities
                .contains_key(&Capability::RESCUE_REGEX_COMPILE_ERROR)
            || grapheme_slices
            || myers_difference
            || binary_jaro
            || codepoints
            || program
                .reachability
                .capabilities
                .contains_key(&Capability::REGEX_CAPTURES)
            || program
                .reachability
                .capabilities
                .contains_key(&Capability::FOR_BINARY_COLLECTION),
        bigint,
        chardata,
        integer_runtime: bigint
            || program
                .reachability
                .capabilities
                .contains_key(&Capability::INTEGER_ARITHMETIC),
        native_arithmetic,
        float_diagnostic_text: program.uses_float_diagnostic_text(),
        shapes: &program.shapes,
        transfer_type: program.transfer_type,
        match_exception_terms: &match_exception_terms,
        atom_words: &program.atom_words,
        atom_table,
        suspending: &program.suspending,
        boxed_futures: &program.boxed_futures,
        asynchronous_push: false,
        actor_context,
        server_stack: actor_context
            && capabilities.contains_key(&Capability::GEN_SERVER)
            && program
                .functions
                .values()
                .any(|f| f.body.uses_caught_stack()),
        track_function: capabilities.contains_key(&Capability::ACTOR_LOCATION),
        reading_process_dictionary: false,
        hibernation: capabilities.contains_key(&Capability::ACTOR_HIBERNATE),
        active_sockets: !socket_messages.is_empty(),
        record_calls: program
            .reachability
            .adapters
            .contains_key(Adapter::ActorSaveCalls.name()),
        application_start: capabilities.contains_key(&Capability::APPLICATION_START),
        application_lifecycle: !program.application_lifecycle.is_empty(),
        environment_controller: capabilities
            .contains_key(&Capability::APPLICATION_ENVIRONMENT_CONTROLLER),
        inside_environment_controller: false,
        actor_message: program.actor_message,
        ets_row: program.ets_row,
        actor_exit: program.actor_exit,
        actor_failures: program.actor_failures.as_ref(),
        reports_places: program.target == crate::analysis::Target::Actor,
        locates_failures: program.target == crate::analysis::Target::Actor
            || program.actor_failures.is_some(),
        actor_frames: &actor_frames,
        handlers: &handlers,
        keeps_process: clause_report::keeps_process(program),
        client_frames: &client_frames,
        compiled_frame_files: &compiled_frame_files,
        frontend_directory: program.frontend_directory.as_deref(),
        warning_callers: warning_callers.as_ref(),
        paths: paths.as_ref(),
        native_float_multiply: &native_float_multiply,
        arithmetic_blame: &arithmetic_blame,
        replaced_callers: &replaced_callers,
        optional_guard_bindings: None,
        parameters: &parameters,
    };
    let equality = Equality::collect(program, representation);
    let order = order::Order::collect(program, representation);
    let math = program.uses_math();
    let float_runtime = math
        || [
            Capability::FLOAT_ARITHMETIC,
            Capability::BIT_FLOAT_CONSTRUCTION,
        ]
        .iter()
        .any(|capability| program.reachability.capabilities.contains_key(capability));
    let pattern_runtime = [
        Capability::ORDERED_CASE,
        Capability::FUNCTION_CLAUSES,
        Capability::WITH,
        Capability::COND,
        Capability::BOOLEAN_SHORT_CIRCUIT,
        Capability::PATTERN_ASSIGNMENT,
        Capability::MAP_UPDATE,
        Capability::MAP_KEY_TYPE_CHECK,
        Capability::FOR_LIST,
        Capability::FOR_INTO,
        Capability::ENUM_MAP_JOIN,
        Capability::BIT_CONSTRUCTION,
        Capability::BIT_SIZE_TYPE_CHECK,
        Capability::TUPLE_ELEMENT_TYPE_CHECK,
        Capability::TUPLE_SIZE_TYPE_CHECK,
        Capability::TRY_AFTER,
        Capability::TRY_ELSE,
        Capability::TRY_RESCUE,
        Capability::TRY_CATCH,
        Capability::RAISE,
        Capability::THROW,
        Capability::EXIT,
        Capability::LIST_ACCESS,
        Capability::FUNCTION_APPLY,
        Capability::BAD_FUNCTION,
        Capability::FUNCTION_ARITY_TEST,
        Capability::RANGE_STEP,
        Capability::ATOM_TO_BINARY_TYPE_CHECK,
        Capability::GRAPHEME_RANGE,
        Capability::LIST_ENUMERATION,
        Capability::IMPROPER_LIST_TEST,
        Capability::INVALID_LIST_LENGTH,
        Capability::STREAM_CONSUMPTION,
        Capability::RESOURCE_CONSUMPTION,
    ]
    .iter()
    .any(|capability| program.reachability.capabilities.contains_key(capability));
    let mut output_types = puts_types(program);
    for channel in [OutputChannel::Stdout, OutputChannel::Stderr] {
        for newline in [false, true] {
            if output_types.contains(&(channel, Repr::Float, newline)) {
                output_types.insert((channel, Repr::Binary, newline));
            }
        }
    }
    let checked_graphemes = capabilities.contains_key(&Capability::CHECKED_GRAPHEMES);
    let binary_graphemes =
        checked_graphemes || capabilities.contains_key(&Capability::RAW_GRAPHEME);
    let charlist_graphemes = capabilities.contains_key(&Capability::RAW_CHARLIST_GRAPHEME);
    // A raised exception struct is reported through the structured runtime
    // errors even when nothing else in the program needs them.
    let undefined_function = program.undefined_exports.is_some();
    let structured_errors = regex
        || undefined_function
        || capabilities.contains_key(&Capability::RAISE_EXCEPTION)
        || capabilities.contains_key(&Capability::RAISE_KEY_ERROR)
        || capabilities.contains_key(&Capability::RAW_FILE)
        || etf_worker
        || !program.foreign.is_empty()
        || !program.shared_foreign.is_empty()
        || actor_context
        || !program.suspending.is_empty()
        || scalar_inspection
        || exception_message
        || finite_atom_words
        || binary_atoms
        || charlist_atoms
        || binary_part
        || binary_copy
        || trim_pattern
        || representation.integer_runtime
        || float_runtime
        || strict_float_parsing
        || repair_utf8
        || byte_slice_utf8
        || utf8_traits
        || capabilities.contains_key(&Capability::UTF8_STRING_VALIDATION)
        || parsing
        || capabilities.contains_key(&Capability::INET_ADDRESS_PARSING)
        || capabilities.contains_key(&Capability::PACKET_DECODING)
        || formatting
        || pattern_runtime
        || capabilities.contains_key(&Capability::DOT_FIELD_ERRORS)
        || capabilities.contains_key(&Capability::OS_ENVIRONMENT)
        || capabilities.contains_key(&Capability::WORKING_DIRECTORY_BINARY)
        || capabilities.contains_key(&Capability::FILENAME_JOIN_LIST)
        || capabilities.contains_key(&Capability::NATIVE_WAIT)
        || binary_graphemes
        || charlist_graphemes
        || nested_graphemes
        || posix_calendar
        || binary_titlecase
        || list_titlecase
        || capabilities.contains_key(&Capability::FLAT_UNICODE_CODEPOINT)
        || capabilities.contains_key(&Capability::NESTED_UNICODE_CODEPOINT)
        || chardata;
    let runtime_errors = structured_errors
        || output_types
            .iter()
            .any(|(_, ty, _)| matches!(ty, Repr::Binary));
    let unicode_atom_inspection =
        structured_errors || (runtime_errors && may_inspect_unicode_atom(program));
    if representation.owned_binary {
        rust.push_str(include_str!("runtime/binary.rs"));
        rust.push_str(include_str!("runtime/binary_pieces.rs"));
        rust.push('\n');
    }
    if repair_utf8 {
        rust.push_str(include_str!("runtime/repair_invalid_utf8.rs"));
        rust.push('\n');
    }
    if byte_slice_utf8 {
        rust.push_str(include_str!("runtime/byte_slice_utf8.rs"));
        rust.push('\n');
    }
    if etf_worker {
        rust.push_str("\nmod etf_runtime {\n");
        rust.push_str(include_str!("runtime/etf.rs"));
        rust.push_str("\n}\n");
    }
    if random {
        rust.push_str("\nmod random_runtime {\n");
        rust.push_str(include_str!("runtime/random.rs"));
        rust.push_str(if program.target == crate::analysis::Target::Actor {
            include_str!("runtime/random_process.rs")
        } else {
            include_str!("runtime/random_thread.rs")
        });
        if representation.bigint && random_bounded {
            rust.push_str(include_str!("runtime/random_big.rs"));
        }
        rust.push_str("\n}\n");
    }
    if split_words || trim_whitespace || interned_atom_words {
        rust.push_str(include_str!("runtime/whitespace.rs"));
        rust.push('\n');
    }
    if split_words {
        rust.push_str(include_str!("runtime/split_words.rs"));
        rust.push('\n');
    }
    if split_pattern {
        rust.push_str(include_str!("runtime/split_pattern.rs"));
        rust.push('\n');
    }
    if filenames {
        rust.push_str(include_str!("runtime/filename.rs"));
        rust.push('\n');
    }
    if filename_chardata {
        let message = include_str!("../../../frontend/native_helpers/list_to_string_argument.txt");
        writeln!(rust, "const LIST_TO_STRING_ARGUMENT: &str = {message:?};").unwrap();
        rust.push_str(include_str!("runtime/path_chardata.rs"));
        rust.push('\n');
    }
    if capabilities.contains_key(&Capability::FILENAME_ABSOLUTE_NAME) {
        rust.push_str(include_str!("runtime/filename_absolute.rs"));
        rust.push('\n');
    }
    if capabilities.contains_key(&Capability::OS_FIND_EXECUTABLE) {
        rust.push_str(include_str!("runtime/find_executable.rs"));
        rust.push('\n');
    }
    if capabilities.contains_key(&Capability::WORKING_DIRECTORY) {
        rust.push_str(include_str!("runtime/working_directory.rs"));
        rust.push('\n');
    }
    if posix_calendar || local_calendar || file_info {
        rust.push_str(include_str!("runtime/posix_time.rs"));
        rust.push('\n');
    }
    if local_calendar {
        rust.push_str(include_str!("runtime/local_time.rs"));
        rust.push('\n');
    }
    if capabilities.contains_key(&Capability::HOME_DIRECTORY) {
        rust.push_str(include_str!("runtime/home_directory.rs"));
        rust.push('\n');
    }
    let filesystem_mutation = capabilities.contains_key(&Capability::FILESYSTEM_MUTATION);
    let write_file = capabilities.contains_key(&Capability::WRITE_FILE);
    let copy_file = capabilities.contains_key(&Capability::COPY_FILE);
    let filesystem_type = capabilities.contains_key(&Capability::FILESYSTEM_TYPE) || file_info;
    let read_link = capabilities.contains_key(&Capability::FILESYSTEM_READ_LINK) || safe_relative;
    let create_link = capabilities.contains_key(&Capability::FILESYSTEM_CREATE_LINK);
    let raw_file = capabilities.contains_key(&Capability::RAW_FILE);
    let rename_file = capabilities.contains_key(&Capability::FILESYSTEM_RENAME);
    let filesystem_path = capabilities.contains_key(&Capability::READ_FILE)
        || capabilities.contains_key(&Capability::LIST_DIRECTORY)
        || filesystem_wildcard
        || filesystem_mutation
        || write_file
        || copy_file
        || filesystem_type
        || read_link
        || rename_file
        || create_link
        || raw_file
        || capabilities.contains_key(&Capability::SEND_FILE);
    if capabilities.contains_key(&Capability::WORKING_DIRECTORY) || filesystem_path {
        rust.push_str(include_str!("runtime/filesystem_error.rs"));
        rust.push('\n');
    }
    if filesystem_path {
        rust.push_str(include_str!("runtime/filesystem_path.rs"));
        rust.push('\n');
    }
    if capabilities.contains_key(&Capability::READ_FILE) {
        rust.push_str(include_str!("runtime/read_file.rs"));
        rust.push('\n');
    }
    if raw_file {
        rust.push_str("mod file_handle {\n");
        rust.push_str(include_str!("runtime/file_handle.rs"));
        rust.push_str("}\n");
    }
    if capabilities.contains_key(&Capability::STANDARD_INPUT) {
        rust.push_str("mod standard_input {\n");
        rust.push_str(include_str!("runtime/standard_input.rs"));
        if program.target == Target::Actor {
            rust.push_str(include_str!("runtime/actor_standard_input.rs"));
        }
        rust.push_str("}\n");
    }
    if capabilities.contains_key(&Capability::LIST_DIRECTORY) || filesystem_wildcard {
        rust.push_str(include_str!("runtime/list_directory.rs"));
        rust.push('\n');
    }
    if filesystem_wildcard {
        rust.push_str(include_str!("runtime/wildcard_pattern.rs"));
        rust.push_str(include_str!("runtime/filelib_wildcard.rs"));
        rust.push('\n');
    }
    if filesystem_mutation {
        rust.push_str(include_str!("runtime/filesystem_mutation.rs"));
        rust.push('\n');
    }
    if write_file {
        rust.push_str(include_str!("runtime/write_file.rs"));
        rust.push('\n');
    }
    if copy_file {
        rust.push_str(include_str!("runtime/copy_file.rs"));
        rust.push('\n');
    }
    if filesystem_type {
        rust.push_str(include_str!("runtime/file_type.rs"));
        rust.push('\n');
    }
    if file_info {
        rust.push_str(include_str!("runtime/file_info.rs"));
        rust.push_str(include_str!("runtime/unix_file_info.rs"));
        rust.push_str(include_str!("runtime/windows_file_info.rs"));
        rust.push_str(include_str!("runtime/windows_file_time.rs"));
        rust.push('\n');
    }
    if read_link {
        rust.push_str(include_str!("runtime/filesystem_links.rs"));
        rust.push('\n');
    }
    if safe_relative {
        rust.push_str(include_str!("runtime/safe_relative_path.rs"));
        rust.push('\n');
    }
    if create_link {
        rust.push_str(include_str!("runtime/create_file_link.rs"));
        rust.push('\n');
    }
    if rename_file {
        rust.push_str(include_str!("runtime/rename_file.rs"));
        rust.push('\n');
    }
    if capabilities.contains_key(&Capability::SPLIT_PATTERN_LIST) {
        rust.push_str(include_str!("runtime/split_pattern_list.rs"));
        rust.push('\n');
    }
    if split_grapheme_pattern {
        rust.push_str(include_str!("runtime/split_grapheme_pattern.rs"));
        rust.push('\n');
    }
    if trim_whitespace {
        rust.push_str(include_str!("runtime/trim_whitespace.rs"));
        rust.push('\n');
    }
    if trim_pattern {
        rust.push_str(include_str!("runtime/trim_pattern.rs"));
        rust.push('\n');
    }
    if string_case {
        rust.push_str(include_str!("runtime/binary_case.rs"));
        rust.push('\n');
        for (capability, data) in [
            (
                Capability::OTP_UPPER,
                include_str!(concat!(env!("EXN_UNICODE_CASE_DATA"), "/otp_upper.rs")),
            ),
            (
                Capability::OTP_LOWER,
                include_str!(concat!(env!("EXN_UNICODE_CASE_DATA"), "/otp_lower.rs")),
            ),
            (
                Capability::OTP_FOLD,
                include_str!(concat!(env!("EXN_UNICODE_CASE_DATA"), "/otp_fold.rs")),
            ),
            (
                Capability::UNICODE_UPCASE,
                include_str!(concat!(env!("EXN_UNICODE_CASE_DATA"), "/uppercase.rs")),
            ),
            (
                Capability::UNICODE_DOWNCASE,
                include_str!(concat!(env!("EXN_UNICODE_CASE_DATA"), "/lowercase.rs")),
            ),
            (
                Capability::GREEK_FINAL_SIGMA,
                include_str!(concat!(env!("EXN_UNICODE_CASE_DATA"), "/greek.rs")),
            ),
        ] {
            if capabilities.contains_key(&capability) {
                rust.push_str(data);
            }
        }
    }
    if replace_prefix {
        rust.push_str(include_str!("runtime/replace_prefix.rs"));
        rust.push('\n');
    }
    if unicode_normalization || unicode_atom_inspection {
        rust.push_str("\nmod unicode_normalization {\n");
        rust.push_str(include_str!("unicode_normalization.rs"));
        rust.push_str(include_str!(concat!(
            env!("EXN_UNICODE_CASE_DATA"),
            "/normalization.rs"
        )));
        rust.push_str(include_str!("runtime/unicode_normalization.rs"));
        rust.push_str("\n}\n");
    }
    if compiled_binary_pattern {
        rust.push_str(include_str!("runtime/compiled_binary_pattern.rs"));
        rust.push('\n');
    }
    if binary_first_match {
        rust.push_str(include_str!("runtime/binary_search.rs"));
        rust.push('\n');
    }
    if binary_cut {
        rust.push_str(include_str!("runtime/binary_cut.rs"));
        rust.push('\n');
    }
    if bit_runtime {
        rust.push_str(include_str!("runtime/bits.rs"));
        rust.push('\n');
        if program
            .reachability
            .capabilities
            .contains_key(&Capability::DECODED_BIT_SEGMENTS)
        {
            rust.push_str(include_str!("runtime/bits_decode.rs"));
            rust.push('\n');
        }
        if bigint {
            rust.push_str(include_str!("runtime/bits_big.rs"));
            rust.push('\n');
        }
        if bit_writer {
            rust.push_str(include_str!("runtime/bits_write.rs"));
            rust.push('\n');
            if program
                .reachability
                .capabilities
                .contains_key(&Capability::ENCODED_BIT_SEGMENTS)
            {
                rust.push_str(include_str!("runtime/bits_encode.rs"));
                rust.push('\n');
            }
            if bigint {
                rust.push_str(include_str!("runtime/bits_write_big.rs"));
                rust.push('\n');
            }
        }
    }
    if program
        .reachability
        .capabilities
        .contains_key(&Capability::NATIVE_WAIT)
    {
        rust.push_str(
            "// A receive without clauses in a native program: nothing can arrive.\nfn native_wait(milliseconds: Option<u64>) {\n    match milliseconds {\n        Some(milliseconds) => std::thread::sleep(std::time::Duration::from_millis(milliseconds)),\n        None => loop {\n            std::thread::park();\n        },\n    }\n}\n\n",
        );
    }
    if program
        .reachability
        .capabilities
        .contains_key(&Capability::FLOAT_SCIENTIFIC)
    {
        rust.push_str(include_str!("runtime/float_scientific.rs"));
        rust.push('\n');
    }
    if capabilities.contains_key(&Capability::LOCAL_NODE_LIST) {
        rust.push_str(include_str!("runtime/local_nodes.rs"));
        rust.push('\n');
    }
    if program
        .reachability
        .capabilities
        .contains_key(&Capability::TIME)
    {
        rust.push_str(include_str!("runtime/time.rs"));
        rust.push_str(include_str!("runtime/timer_range.rs"));
        rust.push('\n');
        if program.uses_bigint() {
            rust.push_str(include_str!("runtime/time_big.rs"));
            rust.push('\n');
        }
    }
    if capabilities.contains_key(&Capability::TIME_UNIT_WARNING) {
        rust.push_str(include_str!("runtime/time_unit_warning.rs"));
        rust.push('\n');
    }
    if capabilities.contains_key(&Capability::VM_CLOCK) {
        rust.push_str(include_str!("runtime/vm_clock.rs"));
        rust.push('\n');
    }
    if program
        .reachability
        .capabilities
        .contains_key(&Capability::OS_ENVIRONMENT)
    {
        rust.push_str(include_str!("runtime/os_env.rs"));
        rust.push('\n');
        if capabilities.contains_key(&Capability::OS_ENVIRONMENT_LIST) {
            rust.push_str(include_str!("runtime/os_environment_list.rs"));
            rust.push('\n');
        }
        if [Adapter::OsGetenv(false), Adapter::OsGetenv(true)]
            .into_iter()
            .any(|adapter| program.reachability.adapters.contains_key(adapter.name()))
        {
            rust.push_str(include_str!("runtime/os_getenv.rs"));
            rust.push('\n');
        }
        if [
            SystemEnvOp::Get,
            SystemEnvOp::GetDefault,
            SystemEnvOp::Fetch,
        ]
        .into_iter()
        .any(|op| {
            program
                .reachability
                .adapters
                .contains_key(Adapter::SystemEnv(op).name())
        }) {
            rust.push_str(include_str!("runtime/system_env.rs"));
            rust.push('\n');
        }
    }
    if argv {
        rust.push_str(include_str!("runtime/binary_list.rs"));
        rust.push('\n');
        rust.push_str(
            r#"fn system_argv() -> BinaryList {
    let items = std::env::args_os()
        .skip(1)
        .map(|argument| Binary::Owned(argument.into_encoded_bytes().into()))
        .collect::<Vec<_>>();
    BinaryList { items: items.into(), start: 0 }
}

"#,
        );
        if chardata {
            rust.push_str(
                r#"impl AppendUtf8 for BinaryList {
    fn append_utf8(&self, bytes: &mut ChardataBytes) -> Result<(), String> {
        for item in self.as_slice() {
            item.append_utf8(bytes)?;
        }
        Ok(())
    }
}

"#,
            );
        }
    }
    if chardata || filename_chardata || byte_slice_utf8 {
        rust.push_str(include_str!("runtime/utf8_prefix.rs"));
        rust.push('\n');
    }
    if chardata || filename_chardata {
        rust.push_str(include_str!("runtime/chardata.rs"));
        rust.push('\n');
        if bigint {
            rust.push_str(include_str!("runtime/chardata_big.rs"));
            rust.push('\n');
        }
    }
    if capabilities.contains_key(&Capability::UNICODE_CHARACTER_CONVERSION) {
        rust.push_str(include_str!("runtime/unicode_conversion.rs"));
        rust.push('\n');
    }
    if capabilities.contains_key(&Capability::PORTABLE_TERM_HASH) {
        rust.push_str(include_str!("runtime/portable_term_hash.rs"));
        rust.push('\n');
    }
    let nested_unicode =
        capabilities.contains_key(&Capability::NESTED_UNICODE_CHARACTER_CONVERSION);
    let improper_graphemes = capabilities.contains_key(&Capability::IMPROPER_UNICODE_GRAPHEME);
    if nested_unicode || improper_graphemes || improper_codepoints {
        rust.push_str(include_str!("runtime/deep_chardata.rs"));
        rust.push('\n');
    }
    if nested_unicode {
        rust.push_str(include_str!("runtime/unicode_nested.rs"));
        rust.push('\n');
        rust.push_str(include_str!("runtime/unicode_latin1_nested.rs"));
        rust.push('\n');
    }
    if myers_difference {
        rust.push_str(include_str!("runtime/myers_difference.rs"));
        rust.push('\n');
    }
    let nested_myers = program
        .reachability
        .capabilities
        .contains_key(&Capability::LIST_MYERS_NESTED);
    if myers_difference || nested_myers || capabilities.contains_key(&Capability::LIST_MYERS) {
        rust.push_str(include_str!("runtime/list_myers.rs"));
        rust.push('\n');
    }
    if nested_myers {
        rust.push_str(include_str!("runtime/list_myers_nested.rs"));
        rust.push('\n');
    }
    if graphemes {
        rust.push_str(include_str!("runtime/graphemes.rs"));
        rust.push('\n');
    }
    if checked_graphemes {
        rust.push_str(include_str!("runtime/grapheme_errors.rs"));
        rust.push('\n');
    }
    if binary_jaro || (runtime_errors && program.uses_key_hints()) {
        rust.push_str(include_str!("runtime/jaro_similarity.rs"));
        rust.push('\n');
    }
    if binary_jaro {
        rust.push_str(include_str!("runtime/binary_jaro.rs"));
        rust.push('\n');
    }
    if grapheme_slices {
        rust.push_str(include_str!("runtime/grapheme_slices.rs"));
        rust.push('\n');
    }
    if codepoints {
        rust.push_str(include_str!("runtime/codepoints.rs"));
        rust.push('\n');
    }
    if codepoints || binary_graphemes || nested_graphemes || binary_titlecase || utf8_traits {
        rust.push_str(include_str!("runtime/first_codepoint.rs"));
        rust.push('\n');
    }
    if utf8_traits {
        rust.push_str(include_str!("runtime/utf8_character_traits.rs"));
        rust.push('\n');
    }
    if capabilities.contains_key(&Capability::FLAT_UNICODE_BINARY_CODEPOINT) {
        rust.push_str(include_str!("runtime/flat_codepoint.rs"));
        rust.push('\n');
    }
    if nested_graphemes || capabilities.contains_key(&Capability::NESTED_UNICODE_CODEPOINT) {
        rust.push_str(include_str!("runtime/nested_codepoint.rs"));
        rust.push('\n');
    }
    if improper_graphemes || improper_codepoints {
        rust.push_str(include_str!("runtime/improper_codepoint.rs"));
        rust.push('\n');
    }
    if binary_graphemes || charlist_graphemes || nested_graphemes {
        rust.push_str(include_str!("runtime/grapheme_state.rs"));
        rust.push_str(include_str!(concat!(
            env!("EXN_UNICODE_CASE_DATA"),
            "/grapheme_break.rs"
        )));
        rust.push('\n');
    }
    if binary_graphemes {
        rust.push_str(include_str!("runtime/raw_grapheme.rs"));
        rust.push('\n');
    }
    if charlist_graphemes {
        rust.push_str(include_str!("runtime/raw_charlist_grapheme.rs"));
        rust.push('\n');
    }
    if nested_graphemes {
        rust.push_str(include_str!("runtime/nested_grapheme.rs"));
        rust.push('\n');
    }
    if improper_graphemes {
        rust.push_str(include_str!("runtime/improper_grapheme.rs"));
        rust.push('\n');
    }
    if binary_titlecase || list_titlecase {
        rust.push_str(include_str!("runtime/titlecase_mapping.rs"));
        rust.push_str(include_str!(concat!(
            env!("EXN_UNICODE_CASE_DATA"),
            "/titlecase.rs"
        )));
        rust.push('\n');
    }
    if binary_titlecase {
        rust.push_str(include_str!("runtime/binary_titlecase.rs"));
        rust.push('\n');
    }
    if list_titlecase {
        rust.push_str(include_str!("runtime/list_titlecase.rs"));
        rust.push('\n');
    }
    if capabilities.contains_key(&Capability::BINARY_CAPITALIZE) {
        rust.push_str(include_str!("runtime/binary_capitalize.rs"));
        rust.push('\n');
    }
    if capabilities.contains_key(&Capability::ASCII_CAPITALIZE) {
        rust.push_str(include_str!("runtime/ascii_capitalize.rs"));
        rust.push('\n');
    }
    if join {
        rust.push_str(
            r#"fn join_binaries<'a>(mut items: impl Iterator<Item = &'a Binary>, separator: &Binary) -> Binary {
    let mut combined = Vec::new();
    if let Some(first) = items.next() {
        combined.extend_from_slice(first.as_bytes());
        for item in items {
            combined.extend_from_slice(separator.as_bytes());
            combined.extend_from_slice(item.as_bytes());
        }
    }
    Binary::Owned(combined.into())
}

"#,
        );
    }
    if program
        .reachability
        .capabilities
        .contains_key(&Capability::RANGE_CONSTRUCTION)
    {
        rust.push_str(
            r#"fn warn_descending_range() {
    static WARNING: std::sync::Once = std::sync::Once::new();
    WARNING.call_once(|| eprintln!("warning: Range.new/2 and first..last default to a step of -1 when last < first. Use Range.new(first, last, -1) or first..last//-1, or pass 1 if that was your intention"));
}

"#,
        );
    }
    if runtime_errors {
        emit_error_runtime(&mut rust, representation, unicode_atom_inspection);
    }
    let probes = program
        .reachability
        .capabilities
        .contains_key(&Capability::MODULE_AVAILABILITY);
    if runtime_errors || probes {
        let modules: &[String] = if undefined_function || probes {
            &program.available_modules
        } else {
            &[]
        };
        // A static slice of string slices needs a pointer relocation for
        // every module, even on paths that never ask about a module.
        // Use byte ranges into one string so startup cost stays constant.
        let mut names = String::new();
        let mut ranges = Vec::with_capacity(modules.len());
        for name in modules {
            let start = names.len();
            names.push_str(name);
            ranges.push((start, names.len()));
        }
        writeln!(rust, "const MODULE_NAMES: &str = {names:?};").unwrap();
        writeln!(
            rust,
            "const MODULE_RANGES: &[(usize, usize)] = &{ranges:?};"
        )
        .unwrap();
        rust.push_str(
            r#"fn module_available(module: &str) -> bool {
    MODULE_RANGES.binary_search_by(|&(start, end)| MODULE_NAMES[start..end].cmp(module)).is_ok()
}
"#,
        );
    }
    if runtime_errors {
        emit_undefined_function_message(&mut rust, program);
        // A root-only entry retains its error values on the caller thread.
        let send = if actor_context { "+ Send" } else { "" };
        rust.push_str(&include_str!("runtime/exception_report.rs").replace("/*exn:send*/", send));
        if program.uses_key_hints() {
            // The analysis links grapheme segmentation when an atom literal
            // is not ASCII, the only way a program gets such an atom, and a
            // KeyError report can suggest keys.
            let unicode_atoms = if graphemes {
                "return graphemes(bytes).collect();"
            } else {
                r#"unreachable!("KeyError hints compare only ASCII atom names here")"#
            };
            rust.push_str(
                &include_str!("runtime/key_hint.rs")
                    .replace("/*exn:unicode atom graphemes*/", unicode_atoms),
            );
        } else {
            // No KeyError report in this program can suggest keys.
            rust.push_str(
                "impl RuntimeError {\n    fn blame_hint(&self) -> String {\n        String::new()\n    }\n}\n",
            );
        }
        emit_match_exception_terms(&mut rust, representation);
        if program
            .reachability
            .capabilities
            .contains_key(&Capability::GEN_SERVER)
        {
            source_stack::emit_frame_arguments(&mut rust, representation);
            source_stack::emit_frame_labels(&mut rust, program);
            exit_text::emit_server(&mut rust, representation);
        }
        let ty = program.transfer_type;
        let type_text = representation.rust_type(ty);
        let text = case::value_text("&self.0", ty, representation);
        let status = exit_status("&self.0", ty, representation);
        exit_text::emit_transfer(&mut rust, representation);
        writeln!(rust, "\nstruct TransferReason({type_text});\nimpl TransferReason {{\n    fn exit_status(&self) -> Option<Result<u8, String>> {{ {status} }}\n}}\nimpl std::fmt::Debug for TransferReason {{\n    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {{\n        formatter.write_str(&({text}))\n    }}\n}}\n").unwrap();
    }
    if scalar_inspection {
        rust.push_str("\nfn inspect_atom_value(atom: &str) -> Binary {\n    match atom {\n");
        for (atom, printed) in &program.atom_inspections {
            writeln!(
                rust,
                "        {atom:?} => Binary::Literal(&{:?}),",
                printed.as_bytes()
            )
            .unwrap();
        }
        rust.push_str(
            "        _ => Binary::from_buffer(inspect_atom(atom).into_bytes()),\n    }\n}\n",
        );
    }
    if capabilities.contains_key(&Capability::MFA_TEXT) {
        rust.push_str(include_str!("runtime/mfa_text.rs"));
        rust.push('\n');
    }
    if program
        .reachability
        .capabilities
        .contains_key(&Capability::FUNCTION_CLAUSE_MESSAGE)
    {
        emit_function_clause_messages(&mut rust, program);
    }
    if filename_chardata
        || program
            .reachability
            .capabilities
            .contains_key(&Capability::STRUCTURED_INSPECTION)
    {
        inspect::emit(&mut rust, program, indices, &mut mappings, representation);
    }
    if binary_copy {
        rust.push_str(include_str!("runtime/binary_copy.rs"));
        rust.push('\n');
        if bigint {
            rust.push_str(include_str!("runtime/binary_copy_big.rs"));
            rust.push('\n');
        }
    }
    if binary_part {
        rust.push_str(include_str!("runtime/binary_part.rs"));
        if bigint {
            rust.push_str(
                r#"
fn narrow_binary_position(position: &Integer) -> Option<i64> {
    match position {
        Integer::Small(position) => Some(*position),
        Integer::Big(position) if position.as_ref() < &IBig::from(0) => Some(-1),
        Integer::Big(_) => None,
    }
}

fn narrow_binary_length(length: &Integer) -> Option<i64> {
    match length {
        Integer::Small(length) => Some(*length),
        Integer::Big(_) => None,
    }
}
"#,
            );
        }
    }
    if regex {
        rust.push_str("\nmod regex_runtime {\nuse super::RuntimeError;\n");
        rust.push_str(include_str!("runtime/regex.rs"));
        rust.push_str(include_str!(
            "../../exnative-expander/src/regex/matching/pcre.rs"
        ));
        if program.uses_regex_jit() {
            rust.push_str(include_str!("runtime/regex_jit.rs"));
        } else if capabilities.contains_key(&Capability::REGEX_JIT_FALLBACK) {
            rust.push_str(include_str!("runtime/regex_fallback.rs"));
        }
        if regex_replace || regex_split || regex_scan {
            rust.push_str(include_str!("runtime/regex_scan.rs"));
            rust.push_str(include_str!(
                "../../exnative-expander/src/regex/matching/scan.rs"
            ));
        }
        if regex_replace {
            rust.push_str(include_str!("runtime/regex_replace.rs"));
        }
        if regex_split {
            rust.push_str(include_str!("runtime/regex_split.rs"));
        }
        rust.push_str("\n}\nuse regex_runtime::RegexProgram;\n");
    }
    if regex_escape {
        rust.push_str(include_str!("../../exnative-eval/src/regex_escape.rs"));
        rust.push_str(include_str!("runtime/regex_escape.rs"));
    }
    if program.links_float_text() {
        rust.push_str(include_str!("runtime/float_text.rs"));
        rust.push('\n');
    }
    if float_text {
        rust.push_str(include_str!("runtime/float_binary_text.rs"));
    }
    if representation.float_diagnostic_text {
        rust.push_str(include_str!("runtime/float_diagnostic_text.rs"));
    }
    if float_parsing || strict_float_parsing {
        rust.push_str(include_str!("runtime/float_parse.rs"));
    }
    if float_round || (bigint && random_integer) {
        rust.push_str(include_str!("runtime/float_round.rs"));
    }
    if representation.integer_runtime {
        rust.push_str("\nmod int_checked {\n");
        rust.push_str(include_str!("runtime/int_checked.rs"));
        rust.push_str("\n}\nuse int_checked::BinaryOp;\nuse int_checked::CheckedError;\nuse int_checked::Unary;\n");
        emit_integer_runtime(&mut rust, representation);
        if bigint && program.shapes.iter().next().is_some() {
            rust.push_str(include_str!("runtime/integer_key.rs"));
        }
        rust.push('\n');
    }
    if float_runtime {
        rust.push_str(
            r#"
fn checked_float(value: f64) -> Result<f64, RuntimeError> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(RuntimeError::Arithmetic)
    }
}

"#,
        );
        if bigint {
            rust.push_str(include_str!("runtime/float_big.rs"));
        }
    }
    if parsing || formatting {
        emit_radix(&mut rust, representation, parsing, formatting);
    }
    if atom_table {
        emit_atom_table(&mut rust, program);
    }
    if binary_atoms || interned_atom_words {
        rust.push_str(include_str!("runtime/binary_atoms.rs"));
    }
    if interned_atom_words {
        rust.push_str(include_str!("runtime/atom_words.rs"));
    }
    if ets_ordered
        || ets_match_spec
        || equality.mixed_numeric
        || order.mixed_numeric
        || has_mixed_numeric_comparison(program)
    {
        rust.push_str(include_str!("runtime/compare_float.rs"));
        rust.push('\n');
        if bigint {
            rust.push_str(include_str!("runtime/compare_big_float.rs"));
            rust.push('\n');
        }
    }
    if float_parsing
        || (bigint && random_integer)
        || program
            .functions
            .values()
            .any(|function| has_float(&function.body))
    {
        rust.push_str("#[derive(Clone, Copy, PartialEq, Eq, Hash)]\nstruct Float(u64);\n\n");
    }
    if program
        .reachability
        .capabilities
        .contains_key(&Capability::FOR_RANGE)
    {
        rust.push_str(include_str!("runtime/for_range.rs"));
        rust.push('\n');
        if bigint {
            rust.push_str(include_str!("runtime/for_range_big.rs"));
            rust.push('\n');
        }
    }
    let declarations_at = rust.len();
    let declarations_line = rust.lines().count();
    rust.push_str(&equality.source);
    rust.push_str(&order.source);
    if !output_types.is_empty() {
        let result = if runtime_errors {
            "Result<&'static str, RuntimeError>"
        } else {
            "std::io::Result<&'static str>"
        };
        writeln!(rust, "type PutsResult = {result};\n").unwrap();
    }
    for (channel, ty, newline) in output_types {
        emit_puts(&mut rust, channel, ty, newline, representation);
    }
    tail::dispatchers(
        program,
        indices,
        &mut rust,
        &mut mappings,
        representation,
        runtime_errors,
    );
    app_env::cells(
        program,
        indices,
        &mut rust,
        &mut mappings,
        representation,
        runtime_errors,
    );
    for (id, function) in &program.functions {
        if program.message_functions.contains(id) {
            continue;
        }
        let looping = matches!(function.tail, FunctionTail::Loop);
        let traced = representation.tracks_callers(id);
        let plan = cons_loop::plan(id, function, representation);
        let mut outline_raises = false;
        if capabilities.contains_key(&Capability::NON_TAIL_RECURSION)
            && !program.suspending.contains(id)
            && !matches!(function.tail, FunctionTail::Dispatch(_))
        {
            function.body.walk(&mut |expr| {
                outline_raises |= matches!(&expr.kind, ExprKind::Call(target, _) if target == id);
            });
        }
        let representation = Representation {
            outline_raises,
            cons: plan.as_ref(),
            ..representation
        };
        // A dispatcher has the body of its functions, and what moves in them.
        let _moves = (!matches!(function.tail, FunctionTail::Dispatch(_))).then(|| {
            moves::FunctionScope::enter(representation.shapes, &function.body, &function.params)
        });
        let params = function
            .params
            .iter()
            .map(|(version, ty)| {
                let mutable = if plan.is_some() || looping || moves::is_changed(*version) {
                    "mut "
                } else {
                    ""
                };
                let ty = representation.rust_type(*ty);
                // The caller for warnings passes its parameters on by name.
                let named =
                    plan.is_some() || looping || traced || representation.warning_callers.is_some();
                if !named && moves::is_unread_parameter(*version) {
                    return format!("_: {ty}");
                }
                format!("{mutable}v{version}: {ty}")
            })
            .chain(
                representation
                    .actor_context
                    .then_some("_actor: &ActorContext".into()),
            )
            .collect::<Vec<_>>()
            .join(", ");
        let index = indices[id];
        let asynchronous = if program.suspending.contains(id) {
            "async "
        } else {
            ""
        };
        let body_type = representation.rust_type(function.body.ty);
        let result = if runtime_errors {
            format!("Result<{body_type}, RuntimeError>")
        } else {
            format!("std::io::Result<{body_type}>")
        };
        let warnings = representation.warning_callers.is_some();
        let (name, params) = if warnings || traced {
            let fallback = function
                .params
                .iter()
                .map(|(version, _)| format!("v{version}"))
                .chain(representation.actor_context.then_some("_actor".into()))
                .chain(warnings.then_some("\"<runtime>\"".into()))
                .chain(traced.then_some("&CallerPath::ROOT".into()))
                .collect::<Vec<_>>()
                .join(", ");
            let await_result = if asynchronous.is_empty() {
                ""
            } else {
                ".await"
            };
            writeln!(
                rust,
                "{asynchronous}fn exn_{index}({params}) -> {result} {{ exn_with_caller_{index}({fallback}){await_result} }}"
            ).unwrap();
            let params = [
                (!params.is_empty()).then_some(params.as_str()),
                warnings.then_some("_warning_parent: &'static str"),
                traced.then_some("_callers: &CallerPath<'_>"),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(", ");
            (format!("exn_with_caller_{index}"), params)
        } else {
            (format!("exn_{index}"), params)
        };
        let line = rust.lines().count() + 1;
        writeln!(rust, "{asynchronous}fn {name}({params}) -> {result} {{").unwrap();
        match function.tail {
            FunctionTail::Dispatch(dispatch) => {
                let args = function
                    .params
                    .iter()
                    .map(|(version, _)| format!("v{version}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                let await_result = if asynchronous.is_empty() {
                    ""
                } else {
                    ".await"
                };
                let context = if representation.actor_context {
                    ", _actor"
                } else {
                    ""
                };
                let warning = if representation.warning_callers.is_some() {
                    ", _warning_parent"
                } else {
                    ""
                };
                let path = if traced { ", _callers" } else { "" };
                let call = format!(
                    "exn_dispatch_{dispatch}(ExnDispatch{dispatch}::F{index}({args}){context}{warning}{path}){await_result}"
                );
                let result = program.dispatchers[dispatch].result;
                if representation.shapes.same_repr(function.body.ty, result) {
                    writeln!(rust, "    {call}\n}}\n").unwrap();
                } else {
                    let narrowed =
                        tail::narrow_result(result, function.body.ty, representation.shapes);
                    writeln!(rust, "    let _result = {call}?;\n    Ok({narrowed})\n}}\n").unwrap();
                }
            }
            FunctionTail::Ordinary | FunctionTail::Loop => {
                if looping && plan.is_none() {
                    rust.push_str("    'exn_self: loop { ");
                }
                // A self tail call reuses its frame but starts a new source invocation.
                process_info::enter_function(&mut rust, &function.origin, representation);
                if representation.actor_context
                    && capabilities.contains_key(&Capability::GEN_SERVER)
                    && let Some(api) = actor_frames::response_wait(function)
                {
                    write!(rust, "let _client = actor_runtime::gen_server::waiting(_actor, None, actor_runtime::gen_server::CallApi::{api}, false); ").unwrap();
                }
                // A body that always leaves the function has no value.
                let (start, end) = match (looping, function.body.diverges()) {
                    (true, true) => ("", "; }\n}\n\n"),
                    (true, false) => ("return Ok(", "); }\n}\n\n"),
                    (false, true) => ("    ", "\n}\n\n"),
                    (false, false) => ("    Ok(", ")\n}\n\n"),
                };
                if let Some(plan) = &plan {
                    plan.start(&mut rust, &result, representation);
                } else {
                    rust.push_str(start);
                }
                let value = rust.len();
                expression(
                    &function.body,
                    indices,
                    &mut rust,
                    line + 1,
                    &mut mappings,
                    representation,
                );
                case::without_braces(&function.body, &mut rust, value);
                if let Some(plan) = &plan {
                    plan.finish(&mut rust, representation);
                } else {
                    rust.push_str(end);
                }
            }
        }
        mappings.push(Mapping {
            generated_line: line,
            node: &function.body.id,
            source: &function.span,
        });
    }
    if capabilities.contains_key(&Capability::INET_ADDRESS_PARSING) {
        rust.push_str("\nmod inet_parse_runtime {\n");
        rust.push_str(include_str!("runtime/inet_parse.rs"));
        rust.push_str("\n}\n");
    }
    if capabilities.contains_key(&Capability::PACKET_DECODING) || program.uses_network() {
        rust.push_str("\nmod decode_packet_runtime {\n");
        rust.push_str(include_str!("runtime/decode_packet.rs"));
        rust.push_str("\n}\n");
    }
    if capabilities.contains_key(&Capability::HTTP_PACKET_DECODING) {
        rust.push_str("\nmod decode_packet_http_runtime {\n");
        rust.push_str(include_str!("runtime/decode_packet_http.rs"));
        rust.push_str("\n}\n");
    }
    if capabilities.contains_key(&Capability::INET_ADDRESS_FORMATTING) {
        rust.push_str("\nmod inet_format_runtime {\n");
        rust.push_str(include_str!("runtime/inet_format.rs"));
        rust.push_str("\n}\n");
    }
    if capabilities.contains_key(&Capability::HOST_NAME) {
        rust.push_str("\nmod host_name_runtime {\n");
        rust.push_str(include_str!("runtime/host_name.rs"));
        rust.push_str("\n}\n");
    }
    let entry = indices[&program.entry];
    if let Some(failures) = representation.actor_failures {
        if paths.is_some() {
            rust.push_str(include_str!("runtime/live_callers.rs"));
        }
        source_stack::emit(&mut rust, failures, representation);
    }
    let entry_call = if actors {
        if program.uses_network() {
            rust.push_str("\nmod socket_runtime {\n");
            rust.push_str(include_str!("runtime/socket_owner.rs"));
            rust.push_str(include_str!("runtime/socket_options.rs"));
            rust.push_str(include_str!("runtime/socket_traffic.rs"));
            if capabilities.contains_key(&Capability::SOCKET_STATISTICS) {
                rust.push_str(include_str!("runtime/socket_statistics.rs"));
            }
            if representation.active_sockets {
                rust.push_str(include_str!("runtime/socket_active.rs"));
            }
            rust.push_str("\n}\n");
        }
        if program.uses_tcp() {
            rust.push_str("\nmod tcp_runtime {\n");
            rust.push_str(include_str!("runtime/tcp.rs"));
            rust.push_str(include_str!("runtime/tcp_error.rs"));
            rust.push_str(include_str!("runtime/tcp_state.rs"));
            rust.push_str(include_str!("runtime/tcp_read.rs"));
            rust.push_str(include_str!("runtime/tcp_send.rs"));
            rust.push_str(include_str!("runtime/exit_timeout.rs"));
            rust.push_str(include_str!("runtime/tcp_options.rs"));
            if representation.active_sockets {
                rust.push_str(include_str!("runtime/tcp_active.rs"));
            }
            if capabilities.contains_key(&Capability::TCP_HOST_CONNECT) {
                rust.push_str(include_str!("runtime/tcp_host.rs"));
            }
            if capabilities.contains_key(&Capability::SEND_FILE) {
                rust.push_str(include_str!("runtime/tcp_file.rs"));
                rust.push_str(include_str!("runtime/file_part.rs"));
            }
            rust.push_str("\n}\n");
        }
        if program.uses_udp() {
            rust.push_str("\nmod udp_runtime {\n");
            rust.push_str(include_str!("runtime/udp.rs"));
            if representation.active_sockets {
                rust.push_str(include_str!("runtime/udp_active.rs"));
            }
            rust.push_str("\n}\n");
        }
        if capabilities.contains_key(&Capability::HOST_LOOKUP) {
            rust.push_str("\nmod inet_runtime {\n");
            rust.push_str(include_str!("runtime/inet.rs"));
            rust.push_str(include_str!("runtime/inet_name.rs"));
            rust.push_str("\n}\n");
        }
        if capabilities.contains_key(&Capability::ETS) {
            let row = program
                .ets_row
                .map_or_else(|| "()".into(), |ty| representation.rust_type(ty));
            writeln!(rust, "type EtsValue = {row};").unwrap();
        }
        rust.push_str("\nmod actor_runtime {\n");
        rust.push_str(include_str!("runtime/actor.rs"));
        if program.uses_network() {
            rust.push_str(include_str!("runtime/actor_sockets.rs"));
        }
        if representation.active_sockets {
            rust.push_str(include_str!("runtime/actor_active_sockets.rs"));
        }
        if capabilities.contains_key(&Capability::ACTOR_GLOBAL) {
            rust.push_str(include_str!("runtime/global_names.rs"));
        }
        if representation.track_function {
            rust.push_str(include_str!("runtime/actor_location.rs"));
        }
        if capabilities.contains_key(&Capability::ACTOR_STATUS) {
            rust.push_str(include_str!("runtime/actor_status.rs"));
        }
        if capabilities.contains_key(&Capability::ACTOR_SAVED_CALLS) {
            rust.push_str(include_str!("runtime/saved_calls.rs"));
        }
        if representation.hibernation {
            rust.push_str(include_str!("runtime/actor_wake.rs"));
        }
        if capabilities.contains_key(&Capability::ACTOR_PROCESS_INFO) {
            rust.push_str(include_str!("runtime/process_info.rs"));
        }
        if capabilities.contains_key(&Capability::ETS) {
            rust.push_str("\ntype EtsValue = super::EtsValue;\nmod ets {\n");
            rust.push_str(include_str!("runtime/ets.rs"));
            rust.push_str("\n}\n");
            rust.push_str(include_str!("runtime/actor_tables.rs"));
        }
        if capabilities.contains_key(&Capability::PROCESS_ALIASES) {
            rust.push_str(include_str!("runtime/process_alias.rs"));
            rust.push_str(include_str!("runtime/process_monitor.rs"));
        }
        if capabilities.contains_key(&Capability::PROCESS_TIMERS) {
            rust.push_str(include_str!("runtime/process_timer.rs"));
        }
        let application_start = program
            .reachability
            .capabilities
            .contains_key(&Capability::APPLICATION_START);
        if application_start
            || program
                .reachability
                .capabilities
                .contains_key(&Capability::SUPERVISOR)
        {
            rust.push_str("\npub mod supervisor {\n");
            rust.push_str(include_str!("runtime/supervisor.rs"));
            rust.push_str("\n}\n");
        }
        if application_start {
            rust.push_str("\nmod application_group {\n");
            rust.push_str(include_str!("runtime/application_group.rs"));
            rust.push_str("\n}\n");
            rust.push_str("\npub mod application {\n");
            rust.push_str(include_str!("runtime/application.rs"));
            rust.push_str(include_str!("runtime/application_parallel.rs"));
            rust.push_str("\n}\n");
        }
        if representation.environment_controller {
            rust.push_str("\npub mod application_controller {\n");
            rust.push_str(include_str!("runtime/application_controller.rs"));
            rust.push_str("\n}\n");
        }
        if program
            .reachability
            .capabilities
            .contains_key(&Capability::GEN_SERVER)
        {
            rust.push_str("\npub mod gen_server {\n");
            rust.push_str(include_str!("runtime/gen_server.rs"));
            emit_runtime_template(
                &mut rust,
                include_str!("runtime/server_client.rs"),
                &[(
                    "traced server",
                    if representation.traced_atom {
                        traced_atom::SERVER
                    } else {
                        ""
                    },
                )],
            );
            rust.push_str("\n}\n");
        }
        rust.push_str("\n}\n");
        if representation.hibernation {
            rust.push_str("\nmod hibernate {\n");
            rust.push_str(include_str!("runtime/hibernate.rs"));
            rust.push_str("\n}\n");
        }
        if application_start {
            rust.push_str("static NATIVE_APPLICATIONS: actor_runtime::application::Applications<ActorExitReason> = actor_runtime::application::Applications::new();\n");
        }
        if representation.environment_controller {
            rust.push_str("static APPLICATION_ENVIRONMENT_CONTROLLER: actor_runtime::application_controller::Controller = actor_runtime::application_controller::Controller::new();\n");
        }
        let await_result = if program.suspending.contains(&program.entry) {
            ".await"
        } else {
            ""
        };
        let context = if representation.actor_context {
            "&actor"
        } else {
            ""
        };
        let mut body = format!("exn_{entry}({context}){await_result}");
        if let Some(prelude) = &program.prelude {
            let await_prelude = if program.suspending.contains(prelude) {
                ".await"
            } else {
                ""
            };
            let prelude = indices[prelude];
            body = format!("async {{ exn_{prelude}({context}){await_prelude}?; {body} }}.await");
        }
        if !program.on_load.is_empty() {
            let mut boot = String::new();
            for check in &program.on_load {
                let wait = if program.suspending.contains(check) {
                    ".await"
                } else {
                    ""
                };
                let index = indices[check];
                if representation.actor_context {
                    write!(boot, "actor.run_load_hook(|actor| async move {{ exn_{index}(&actor){wait} }}).await??; ").unwrap();
                } else {
                    write!(boot, "exn_{index}(){wait}?; ").unwrap();
                }
            }
            body = format!("async {{ {boot}{body} }}.await");
        }
        if representation.hibernation {
            body = format!("hibernate::run(&actor, async {{ ({body}).map(|_| ()) }}).await");
        }
        let run = if representation.actor_context {
            let layout = representation
                .actor_message
                .map_or(Cow::Borrowed("()"), |ty| representation.rust_type(ty));
            writeln!(rust, "#[derive(Clone)]\nstruct ActorMessage({layout});").unwrap();
            if representation.active_sockets {
                let messages = socket_active::emit(program, &socket_messages, representation);
                rust.push_str(&messages);
            }
            emit_actor_exit_reason(&mut rust, representation);
            let reason = actor_exit_reason("error", representation);
            format!(
                "actor_runtime::run_actor_application(|actor| async move {{ let result = {body}; if let Err(ref error) = result {{ actor.mark_exit({reason}); }} result }}).map(|outcome| match outcome {{ actor_runtime::RootOutcome::Completed(result) => result.map(|_| ()), actor_runtime::RootOutcome::Terminated(reason) if actor_runtime::ExitReason::atom_name(&reason) == Some(\"normal\") => Ok(()), actor_runtime::RootOutcome::Terminated(reason) => Err(RuntimeError::ActorTerminated(reason.inspect())), actor_runtime::RootOutcome::Panicked => Err(RuntimeError::ActorPanicked) }})"
            )
        } else {
            format!("actor_runtime::run_root(async {{ {body} }})")
        };
        if runtime_errors {
            format!("{run}.map_err(RuntimeError::from).and_then(std::convert::identity)")
        } else {
            format!("{run}?")
        }
    } else {
        let mut body = format!("exn_{entry}()");
        for prelude in program.on_load.iter().chain(&program.prelude).rev() {
            let prelude = indices[prelude];
            body = format!("exn_{prelude}().and_then(|_| {body})");
        }
        body
    };
    let mut startup = String::new();
    if capabilities.contains_key(&Capability::TIME) {
        startup.push_str("    let _ = exn_monotonic_origin();\n");
    }
    if capabilities.contains_key(&Capability::HOME_DIRECTORY) {
        startup.push_str("    initialize_home_directory();\n");
    }
    if capabilities.contains_key(&Capability::FILE_INFO) {
        startup.push_str("    #[cfg(windows)]\n    initialize_file_time_zone();\n");
    }
    if runtime_errors {
        writeln!(
            rust,
            "fn main() -> std::process::ExitCode {{\n{startup}    match {entry_call} {{\n        Ok(_) => std::process::ExitCode::SUCCESS,\n        Err(error) => error.report(true, true),\n    }}\n}}",
        ).unwrap();
    } else {
        writeln!(
            rust,
            "fn main() -> std::io::Result<()> {{\n{startup}    let _ = {entry_call}?;\n    Ok(())\n}}"
        )
        .unwrap();
    }
    let inspectors =
        message_inspection::Inspectors::collect(program, indices, representation, runtime_errors);
    let declarations =
        reachable_declarations(&rust, representation, filename_chardata, &inspectors);
    let added_lines = declarations.lines().count();
    rust.insert_str(declarations_at, &declarations);
    for mapping in &mut mappings {
        if mapping.generated_line > declarations_line {
            mapping.generated_line += added_lines;
        }
    }
    // Without such a value, prune.rs leaves out all of the layout.
    if !representation.lays_out_terms.get() && !rust.contains("RuntimeError::Match(") {
        rust = rust.replacen("message_term(term)", "term", 1);
    }
    prune::apply(&mut rust, &mut mappings);

    let mut reachability = Cow::Borrowed(&program.reachability);
    if small_allocator {
        rust.push_str("\n#[global_allocator]\nstatic EXN_ALLOCATOR: dlmalloc::GlobalDlmalloc = dlmalloc::GlobalDlmalloc;\n");
        reachability.to_mut().dependencies.push("dlmalloc".into());
    }
    let source_map = source_map::contents(&mappings, program.frontend_directory.as_deref())?;
    let report = serde_json::to_vec_pretty(&*reachability)?;

    // The libraries' sources are checked before anything is written, so a
    // refusal leaves no partial project.
    let math_libraries: Vec<MathLibrary> = MathLibrary::ALL
        .into_iter()
        .filter(|library| program.uses_math_library(*library))
        .collect();
    for library in &math_libraries {
        math::check_sources(*library, core_math)?;
    }
    fs::create_dir(directory.join("src"))?;
    fs::write(directory.join("src/main.rs"), rust)?;
    let mut runtime_features = crate::runtime_alternatives::enabled_features(preference);
    if program.uses_regex_jit() {
        runtime_features.push("regex-jit");
    }
    if capabilities.contains_key(&Capability::GEN_SERVER) {
        runtime_features.push("actor-client-frames");
    }
    if representation.environment_controller {
        runtime_features.push("application-environment-controller");
    }
    if representation.track_function {
        runtime_features.push("actor-location");
    }
    if program.target == crate::analysis::Target::Actor
        && capabilities.contains_key(&Capability::RANDOM)
    {
        runtime_features.push("actor-random");
    }
    if representation.active_sockets {
        runtime_features.push("active-sockets");
    }
    if capabilities.contains_key(&Capability::ACTOR_STATUS) {
        runtime_features.push("actor-status");
    }
    if capabilities.contains_key(&Capability::ACTOR_SAVED_CALLS) {
        runtime_features.push("actor-saved-calls");
    }
    if capabilities.contains_key(&Capability::PROCESS_ALIASES) {
        runtime_features.push("actor-aliases");
    }
    if capabilities.contains_key(&Capability::ACTOR_GLOBAL) {
        runtime_features.push("actor-global");
    }
    if capabilities.contains_key(&Capability::PROCESS_TIMERS) {
        runtime_features.push("actor-timers");
    }
    if representation.application_start {
        runtime_features.push("actor-application-groups");
    }
    if representation.application_start
        || capabilities.contains_key(&Capability::PROCESS_GROUP_LEADER)
    {
        runtime_features.push("actor-group-leader");
    }
    if capabilities.contains_key(&Capability::KERNEL_GROUP_LEADER) {
        runtime_features.push("actor-kernel-group-leader");
    }
    if capabilities.contains_key(&Capability::ETS) {
        runtime_features.push("actor-ets");
    }
    if capabilities.contains_key(&Capability::SEND_FILE) {
        runtime_features.push("send-file");
    }
    if raw_file && actors {
        runtime_features.push("actor-raw-file");
    }
    let (manifest, lock) = runtime_package(
        &runtime_features,
        bigint,
        graphemes,
        actors,
        small_allocator,
        &math_libraries,
        PlatformDependencies {
            regex,
            tcp: program.uses_tcp(),
            tls: program.uses_tls(),
            udp: program.uses_udp(),
            local_calendar,
        },
    );
    let manifest = if profile == ApplicationProfile::Fast {
        manifest.replace("opt-level = \"s\"", "opt-level = 3")
    } else {
        manifest
    };
    fs::write(directory.join("Cargo.toml"), manifest)?;
    fs::write(directory.join("Cargo.lock"), lock)?;
    if program.uses_tls() {
        tls::write_sources(directory)?;
    }
    for library in &math_libraries {
        math::write_sources(*library, directory, core_math)?;
    }
    fs::write(directory.join("source-map.json"), source_map)?;
    fs::write(directory.join("reachability.json"), &report)?;
    Ok(report)
}

fn arithmetic_operands(representation: Representation<'_>) -> bool {
    representation.native_arithmetic
        || representation
            .actor_failures
            .is_some_and(|failures| failures.arithmetic.is_some())
}

fn may_inspect_unicode_atom(program: &Program) -> bool {
    // Standard output alone can report I/O errors with fixed ASCII reasons.
    // Other effects or non-ASCII names can reach the general formatter.
    program
        .reachability
        .capabilities
        .keys()
        .any(|name| !matches!(*name, Capability::STDOUT | Capability::STDERR))
        || program.functions.iter().any(|(id, function)| {
            if [id, &function.origin]
                .into_iter()
                .any(|id| !id.module.is_ascii() || !id.name.is_ascii())
            {
                return true;
            }
            let mut unicode_atom = false;
            function.body.walk(&mut |expr| {
                unicode_atom |= matches!(&expr.kind, ExprKind::Atom(name) if !name.is_ascii());
            });
            unicode_atom
        })
}

fn emit_error_runtime(rust: &mut String, representation: Representation<'_>, unicode_atoms: bool) {
    let unicode = if unicode_atoms {
        let mut source = String::new();
        emit_runtime_template(
            &mut source,
            include_str!("runtime/atom_inspection_unicode.rs"),
            &[(
                "identifier tables",
                include_str!(concat!(
                    env!("EXN_UNICODE_CASE_DATA"),
                    "/atom_identifiers.rs"
                )),
            )],
        );
        source
    } else {
        r#"
const ALL_SCRIPTS: u128 = u128::MAX;
const LATIN: u128 = 1;
fn valid_unicode_identifier(_: &str, _: u128, _: bool) -> bool { false }
fn unicode_character(_: char) -> Option<(Letter, u128)> { None }
"#
        .into()
    };
    emit_runtime_template(
        rust,
        include_str!("runtime/atom_inspection.rs"),
        &[("unicode support", &unicode)],
    );
    let operands = arithmetic_operands(representation);
    let float_multiply = !representation.native_float_multiply.is_empty();
    let blame = !representation.arithmetic_blame.is_empty();
    if operands {
        let ty = representation.rust_type(Type::Integer);
        writeln!(rust, "struct ArithmeticOperands([{ty}; 2]);").unwrap();
        rust.push_str(include_str!("runtime/int_operands.rs"));
    }
    if blame {
        rust.push_str(arithmetic_blame::PAYLOAD);
    }
    let report = if representation.native_arithmetic {
        r#"if include_source && let Self::ArithmeticCall(name, operands) = self.source_error() {
            let [left, right] = &operands.0;
            eprintln!("** (ArithmeticError) {ARITHMETIC_ERROR_MESSAGE}: {name}({left}, {right})");
            eprintln!("    :erlang.{name}({left}, {right})");
        } else {
            eprintln!("{self}{}", if blame { self.blame_hint() } else { String::new() });
        }"#
    } else {
        r#"eprintln!("{self}{}", if blame { self.blame_hint() } else { String::new() });"#
    };
    let report = if float_multiply {
        let render_operands = if representation.float_diagnostic_text {
            "\n            let [left, right] = (**operands).map(FloatDiagnosticOperand);"
        } else {
            r#"
            let [left, right] = (**operands).map(|bits| inspect_float(f64::from_bits(bits)));
            let left = std::str::from_utf8(left.as_bytes()).expect("float text is ASCII");
            let right = std::str::from_utf8(right.as_bytes()).expect("float text is ASCII");"#
        };
        Cow::Owned(format!(
            r#"if include_source && let Self::FloatMultiply(operands) = self.source_error() {{{render_operands}
            eprintln!("** (ArithmeticError) {{ARITHMETIC_ERROR_MESSAGE}}: {{left}} * {{right}}");
            eprintln!("    :erlang.*({{left}}, {{right}})");
        }} else {{
            {report}
        }}"#
        ))
    } else {
        Cow::Borrowed(report)
    };
    let report = if blame {
        Cow::Owned(arithmetic_blame::report(&report))
    } else {
        report
    };
    let retained = |integer, float, blamed| {
        [
            if operands { integer } else { "" },
            if float_multiply { float } else { "" },
            if blame { blamed } else { "" },
        ]
        .concat()
    };
    let (arguments_report, arguments_call) = clause_report::runtime(representation);
    let traced = |fragment: &'static str| {
        if representation.traced_atom {
            fragment
        } else {
            ""
        }
    };
    emit_runtime_template(
        rust,
        include_str!("runtime/int_error.rs"),
        &[
            ("traced variant", traced(traced_atom::VARIANT)),
            ("traced class", traced(traced_atom::CLASS)),
            ("traced display", traced(traced_atom::DISPLAY)),
            ("traced reason", traced(traced_atom::REASON)),
            (
                "traced helpers",
                &traced_atom::helpers(representation.traced_atom),
            ),
            ("plain atom cases", traced_atom::PLAIN),
            (
                "arithmetic variant",
                &retained(
                    "ArithmeticCall(&'static str, Box<ArithmeticOperands>),",
                    "FloatMultiply(Box<[u64; 2]>),",
                    arithmetic_blame::VARIANT,
                ),
            ),
            (
                "arithmetic frame",
                &retained(
                    " || matches!(failure.cause, Self::ArithmeticCall(..))",
                    " || matches!(failure.cause, Self::FloatMultiply(..))",
                    arithmetic_blame::FRAME,
                ),
            ),
            (
                "arithmetic pattern",
                &retained(
                    " | Self::ArithmeticCall(..)",
                    " | Self::FloatMultiply(..)",
                    arithmetic_blame::PATTERN,
                ),
            ),
            ("arithmetic report", &report),
            ("arguments report", arguments_report),
            ("arguments call", arguments_call),
            (
                "callers alone",
                // The report shows at least the callers of an error without a
                // place. A handler that reads its stack does not get them.
                if representation.reports_places {
                    "if !matches!(self, Self::Source(_)) { return self.placed(frame); }"
                } else {
                    ""
                },
            ),
            (
                "clause thread",
                if representation.actor_context {
                    " + Send + Sync"
                } else {
                    ""
                },
            ),
        ],
    );
    rust.push_str(include_str!("runtime/float_message.rs"));
    rust.push_str(include_str!("inspect_modes.rs"));
    rust.push_str(include_str!("runtime/inspect_layout.rs"));
    // Only a struct's own inspector writes marks into the text of a value.
    let own = !representation.message_inspections.is_empty();
    let library = diagnostic_text::prints_library_struct(representation.shapes);
    emit_runtime_template(
        rust,
        include_str!("runtime/message_layout.rs"),
        &[
            (
                "unmarked",
                if own {
                    "&& !text.contains('\\u{1}')"
                } else {
                    ""
                },
            ),
            (
                "own text",
                if own {
                    "b'\\x01' => self.own(rest),"
                } else {
                    ""
                },
            ),
            (
                "library text",
                if library {
                    "b'~' | b'(' | b'#' if self.library(rest) => {}"
                } else {
                    ""
                },
            ),
            (
                "library item",
                if library {
                    "b'~' if rest.get(index + 1).is_some_and(u8::is_ascii_alphabetic) => return false,"
                } else {
                    ""
                },
            ),
        ],
    );
    rust.push_str(if own {
        include_str!("runtime/own_text.rs")
    } else {
        "fn plain_text(text: &str) -> &str {\n    text\n}\n"
    });
    if library {
        rust.push_str(include_str!("runtime/library_layout.rs"));
    }
}

fn emit_integer_runtime(rust: &mut String, representation: Representation<'_>) {
    let native = representation.native_arithmetic;
    if native {
        let inline = if representation.bigint {
            "#[inline(always)]"
        } else {
            ""
        };
        emit_runtime_template(
            rust,
            include_str!("runtime/int_blame.rs"),
            &[("integer wrapper inline", inline)],
        );
    }
    let source = if representation.bigint {
        include_str!("runtime/int_big.rs")
    } else {
        include_str!("runtime/int_small.rs")
    };
    let source = if native {
        let signature = if representation.bigint {
            "fn integer_binary_at("
        } else {
            "#[inline(always)]\nfn integer_binary_at("
        };
        Cow::Owned(source.replacen("fn integer_binary(", signature, 1))
    } else {
        Cow::Borrowed(source)
    };
    let site = |fragment: &'static str| if native { fragment } else { "" };
    let zero = if native {
        "integer_zero_divisor(site, left, right)"
    } else {
        "RuntimeError::Arithmetic"
    };
    emit_runtime_template(
        rust,
        &source,
        &[
            (
                "integer site",
                site("site: Option<&'static ArithmeticSite>,"),
            ),
            ("integer forward", site(", site")),
            ("integer zero", zero),
        ],
    );
}

fn emit_runtime_template(rust: &mut String, source: &str, fragments: &[(&str, &str)]) {
    // Expand only explicit slots before the generated Rust reaches Cargo.
    let mut parts = source.split("/*exn:");
    rust.push_str(parts.next().expect("runtime template source"));
    for part in parts {
        let (key, remainder) = part.split_once("*/").expect("closed runtime template slot");
        let (_, fragment) = fragments
            .iter()
            .find(|(name, _)| *name == key)
            .expect("known runtime template slot");
        rust.push_str(fragment);
        rust.push_str(remainder);
    }
}

/// Host services reached by the program.
#[derive(Clone, Copy)]
struct PlatformDependencies {
    regex: bool,
    tcp: bool,
    tls: bool,
    udp: bool,
    local_calendar: bool,
}

fn runtime_package(
    runtime_features: &[&str],
    bigint: bool,
    graphemes: bool,
    actors: bool,
    small_allocator: bool,
    math_libraries: &[MathLibrary],
    PlatformDependencies {
        regex,
        tcp,
        tls,
        udp,
        local_calendar,
    }: PlatformDependencies,
) -> (String, String) {
    const NETWORK_LOCK: &str = include_str!("runtime/Cargo.net.lock");
    let network = tcp || udp;
    let dependencies = [
        small_allocator.then_some((
            "dlmalloc",
            DLMALLOC_DEPENDENCY,
            include_str!("runtime/Cargo.dlmalloc.lock"),
        )),
        bigint.then_some((
            "ibig",
            BIGINT_DEPENDENCY,
            include_str!("runtime/Cargo.bigint.lock"),
        )),
        (actors && !network && !tls).then_some((
            "tokio",
            TOKIO_DEPENDENCY,
            include_str!("runtime/Cargo.actors.lock"),
        )),
        // The TLS lock includes the complete network runtime, with both
        // versions of windows-sys fully qualified.
        (network || tls).then_some((
            "tokio",
            TOKIO_NET_DEPENDENCY,
            if tls { tls::LOCK } else { NETWORK_LOCK },
        )),
        network.then_some((
            "socket2",
            SOCKET2_DEPENDENCY,
            if tls { tls::LOCK } else { NETWORK_LOCK },
        )),
        tls.then_some(("exnative-tls", tls::DEPENDENCY, tls::LOCK)),
        (udp || local_calendar).then_some((
            "libc",
            LIBC_DEPENDENCY,
            include_str!("runtime/Cargo.libc.lock"),
        )),
        graphemes.then_some((
            "unicode-segmentation",
            GRAPHEME_DEPENDENCY,
            include_str!("runtime/Cargo.graphemes.lock"),
        )),
    ]
    .into_iter()
    .flatten()
    .chain(
        math_libraries
            .iter()
            .map(|library| math::dependency(*library)),
    )
    .collect::<Vec<_>>();
    let mut manifest = [MANIFEST, WORKSPACE].concat();
    if actors {
        manifest = manifest.replace("panic = \"abort\"", "panic = \"unwind\"");
    }
    manifest.push_str("\n[features]\n");
    if regex {
        for feature in REGEX_FEATURES {
            writeln!(manifest, "{feature} = []").unwrap();
        }
    }
    for feature in crate::runtime_alternatives::all_features() {
        writeln!(manifest, "{feature} = []").unwrap();
    }
    if actors {
        for feature in ACTOR_CAPABILITY_FEATURES {
            writeln!(manifest, "{feature} = []").unwrap();
        }
    }
    let mut defaults: Vec<&str> = runtime_features.to_vec();
    if actors && network {
        defaults.extend(
            [tcp.then_some("tcp"), udp.then_some("udp")]
                .into_iter()
                .flatten(),
        );
    }
    // A `default` key, even an empty one, makes Cargo report a `default`
    // feature, so it is written only when something is enabled.
    if !defaults.is_empty() {
        writeln!(manifest, "default = {defaults:?}").unwrap();
    }
    if dependencies.is_empty() {
        return (manifest, LOCK.into());
    }

    const PACKAGE: &str = "\n[[package]]\n";
    let (header, root) = LOCK.split_once(PACKAGE).expect("root package lock");
    let mut root = format!("{root}dependencies = [\n");
    manifest.push_str("\n[dependencies]\n");
    let mut packages = Vec::new();
    for (name, dependency, lock) in dependencies {
        writeln!(manifest, "{dependency}").unwrap();
        writeln!(root, " {name:?},").unwrap();
        packages.extend(
            lock.split(PACKAGE)
                .skip(1)
                .filter(|entry| !entry.starts_with("name = \"exnative-application\"\n"))
                .map(|entry| entry.trim_end().to_owned()),
        );
    }
    for library in math_libraries {
        manifest.push_str(math::profile(*library));
    }
    root.push(']');
    packages.push(root);
    packages.sort_unstable();
    packages.dedup();
    let lock = format!(
        "{header}{PACKAGE}{}\n",
        packages.join(&format!("\n{PACKAGE}"))
    );
    (manifest, lock)
}

fn has_float(expr: &TypedExpr) -> bool {
    expr.ty.is_float() || expr.children().any(has_float)
}

fn rust_identifiers(source: &str) -> impl Iterator<Item = &str> {
    source.split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'))
}

fn shape_references(source: &str) -> impl Iterator<Item = usize> {
    // Generated layout names are ASCII identifiers. A spelling in a literal
    // or comment can retain a declaration conservatively.
    rust_identifiers(source).filter_map(|word| {
        word.strip_prefix("Shape")
            .and_then(|id| id.parse().ok())
            .or_else(|| map_keys::encoder_id(word))
    })
}

fn reachable_declarations(
    source: &str,
    representation: Representation<'_>,
    filename_chardata: bool,
    inspectors: &message_inspection::Inspectors,
) -> String {
    let shapes: Vec<_> = representation
        .shapes
        .iter()
        .map(|(_, shape)| shape)
        .collect();
    let path_declarations = if filename_chardata {
        path_chardata::declarations(source, representation)
    } else {
        String::new()
    };
    let mut pending: Vec<_> = shape_references(source)
        .chain(shape_references(&path_declarations))
        .collect();
    let mut emitted = BTreeMap::<usize, String>::new();
    let mut diagnostics = BTreeMap::new();
    let mut message_functions = BTreeSet::new();
    loop {
        // Shape declarations can request inspection of recursive stacks,
        // and a diagnostic can itself refer to more layouts.
        let Some(id) = pending.pop() else {
            let next = representation.diagnostic_shapes.borrow_mut().pop_first();
            let Some(id) = next else { break };
            diagnostics.entry(id).or_insert_with(|| {
                let mut text = diagnostic_text::declaration(id, representation);
                text.push_str(&inspectors.declaration(id, &mut message_functions));
                pending.extend(shape_references(&text));
                text
            });
            continue;
        };
        let Some(&shape) = shapes.get(id) else {
            continue;
        };
        if emitted.contains_key(&id) {
            continue;
        }

        let mut declaration = String::new();
        emit_shape(&mut declaration, id, shape, representation);
        pending.extend(shape_references(&declaration));
        emitted.insert(id, declaration);
    }
    let key_orders = map_keys::orders(
        |name| match name.strip_prefix("Shape").and_then(|id| id.parse().ok()) {
            Some(id) => emitted.contains_key::<usize>(&id),
            None => ["struct {name}(", "enum {name} {"]
                .iter()
                .any(|start| source.contains(&start.replace("{name}", name))),
        },
        representation,
    );
    let declarations = emitted
        .into_values()
        .chain(diagnostics.into_values())
        .collect::<String>();
    let identifiers = || rust_identifiers(source).chain(rust_identifiers(&declarations));
    let mut result = String::new();
    if identifiers().any(|name| name == "List") {
        // Cells are counted atomically exactly when shared values may
        // cross threads.
        result.push_str(if representation.actor_context {
            "#[allow(dead_code)]\ntype ExnListCount = ListAtomicCount;\n"
        } else {
            "#[allow(dead_code)]\ntype ExnListCount = ListLocalCount;\n"
        });
        result.push_str(include_str!("runtime/list_cell.rs"));
        result.push('\n');
        result.push_str(include_str!("runtime/list.rs"));
        result.push('\n');
    }
    if identifiers().any(|name| name == "RecursiveItem") {
        result.push_str(include_str!("runtime/recursive_list.rs"));
        result.push('\n');
    }
    for (names, runtime) in [
        (
            ["iso_date", "iso_time", "iso_naive_datetime", "iso_datetime"].as_slice(),
            include_str!("runtime/inspect_iso.rs"),
        ),
        (
            &["regex_modifiers"],
            include_str!("runtime/inspect_regex.rs"),
        ),
    ] {
        if identifiers().any(|name| names.contains(&name)) {
            result.push_str(runtime);
        }
    }
    let encoded_keys =
        identifiers().any(|name| matches!(name, "EncodedKeyMap" | "KeyEncoding" | "ets_term_cmp"));
    if encoded_keys || identifiers().any(|name| name == "NativeMap") {
        // Every map uses the typed map, which map_order.rs selects.
        result.push_str("mod typed_map {\n");
        result.push_str(representation.map_order.template());
        result.push_str("}\nuse typed_map::Map as NativeMap;\n");
        result.push_str(&key_orders);
    }
    result.push_str(&declarations);
    result.push_str(&path_declarations);
    if encoded_keys {
        result.push_str(include_str!("runtime/map_key.rs"));
        result.push('\n');
        if representation.map_order == MapOrder::Canonical {
            result.push_str("impl typed_map::TermOrder for EncodedKey { fn term_cmp(&self, other: &Self) -> std::cmp::Ordering { self.term_cmp(other) } }\n");
        }
        let encoders = identifiers().filter_map(map_keys::encoder_id).collect();
        map_keys::emit_encoders(&mut result, encoders, representation);
    }
    result
}

fn emit_shape(rust: &mut String, id: usize, shape: &Shape, representation: Representation<'_>) {
    let ty = representation.shapes.witness(id);

    if let Some(body) = representation.shapes.recursive_source_stack_body(ty) {
        let text = case::value_text("value", body, representation);
        writeln!(rust, "type Shape{id} = {};\nfn inspect_recursive_source_stack(value: &Shape{id}) -> String {{ {text} }}\n", representation.rust_type(body)).unwrap();
        return;
    }
    if let Some(body) = representation.shapes.recursive_actor_exit_body(ty) {
        let text = case::value_text("value", body, representation);
        writeln!(
            rust,
            "type Shape{id} = {};\nfn inspect_recursive_exit(value: &Shape{id}) -> String {{ {text} }}\n",
            representation.rust_type(body)
        )
        .unwrap();
        return;
    }
    if let Some(map) = representation.shapes.recursive_map_body(ty) {
        let map = representation.rust_type(map);
        writeln!(
            rust,
            r#"#[derive(Clone)]
struct Shape{id}({map});

impl std::ops::Deref for Shape{id} {{
    type Target = {map};
    fn deref(&self) -> &Self::Target {{ &self.0 }}
}}
"#
        )
        .unwrap();
        return;
    }
    match shape {
        Shape::Map(fields, _) => {
            let storage = fields
                .map(|(key, _)| map_keys::storage_type(key, representation))
                .unwrap_or("NativeMap");
            let (key, value) = fields.map_or(
                (Cow::Borrowed("()"), Cow::Borrowed("()")),
                |(key, value)| {
                    (
                        representation.rust_type(key),
                        representation.rust_type(value),
                    )
                },
            );
            writeln!(
                rust,
                "type Shape{id} = crate::ExnShared<{storage}<{key}, {value}>>;\n"
            )
            .unwrap();
        }
        Shape::Union(types) => {
            let traits = if representation.shapes.has_exact_hash(ty) {
                "Clone, PartialEq, Eq, Hash"
            } else {
                "Clone"
            };
            writeln!(rust, "#[derive({traits})]\nenum Shape{id} {{").unwrap();
            for (index, ty) in types.iter().enumerate() {
                writeln!(rust, "    V{index}({}),", representation.rust_type(*ty)).unwrap();
            }
            rust.push_str("}\n\n");
            if types.iter().all(|ty| ty.is_bit_sequence()) {
                writeln!(
                    rust,
                    "impl Shape{id} {{ fn bit_view(&self) -> BitView<'_> {{ match self {{"
                )
                .unwrap();
                for index in 0..types.len() {
                    writeln!(rust, "    Self::V{index}(value) => value.bit_view(),").unwrap();
                }
                rust.push_str("} } fn bit_length(&self) -> usize { match self {\n");
                for index in 0..types.len() {
                    writeln!(rust, "    Self::V{index}(value) => value.bit_length(),").unwrap();
                }
                rust.push_str("} } }\n\n");
            }
            if representation.shapes.is_flattenable_list(ty) {
                let method = length_method(ty, representation.shapes);
                writeln!(
                    rust,
                    "impl Shape{id} {{ fn {method}(&self) -> usize {{ match self {{"
                )
                .unwrap();
                for index in 0..types.len() {
                    writeln!(rust, "    Self::V{index}(value) => value.len(),").unwrap();
                }
                rust.push_str("} } }\n\n");
            }
            if representation.chardata && representation.shapes.is_chardata(ty) {
                writeln!(rust, "impl AppendUtf8 for Shape{id} {{ fn append_utf8(&self, bytes: &mut ChardataBytes) -> Result<(), String> {{ match self {{").unwrap();
                for index in 0..types.len() {
                    writeln!(
                        rust,
                        "    Self::V{index}(value) => value.append_utf8(bytes),"
                    )
                    .unwrap();
                }
                rust.push_str("} } }\n\n");
            }
        }
        Shape::Tuple(fields) => {
            emit_product(rust, representation, id, fields.iter().copied());
        }
        Shape::ImproperCons { head, tail } => {
            emit_product(rust, representation, id, [*head, *tail].into_iter());
        }
        Shape::ImproperList { item, terminal } => {
            let item = representation.rust_type(*item);
            let terminal = representation.rust_type(*terminal);
            writeln!(
                rust,
                "type Shape{id} = crate::ExnShared<(List<{item}>, {terminal})>;\n"
            )
            .unwrap();
        }
        Shape::Struct { fields, .. } => {
            emit_product(rust, representation, id, fields.iter().map(|(_, ty)| *ty));
        }
        Shape::Function { .. } => writeln!(rust, "type Shape{id} = ();\n").unwrap(),
        Shape::Closure { captures, .. } => match captures.as_slice() {
            [] => writeln!(rust, "type Shape{id} = ();\n").unwrap(),
            [capture] if inline_closure(captures, representation.shapes) => {
                let capture = representation.rust_type(*capture);
                writeln!(rust, "type Shape{id} = ({capture},);\n").unwrap();
            }
            _ => emit_product(rust, representation, id, captures.iter().copied()),
        },
        Shape::RegexProgram => writeln!(rust, "type Shape{id} = RegexProgram;\n").unwrap(),
        Shape::BinaryPatternReference => {
            writeln!(rust, "type Shape{id} = BinaryPatternReference;\n").unwrap()
        }
        Shape::ForeignHandle(_) => writeln!(rust, "type Shape{id} = ForeignHandle;\n").unwrap(),
        Shape::ActorPid => writeln!(rust, "type Shape{id} = actor_runtime::ActorId;\n").unwrap(),
        Shape::TcpSocket => writeln!(rust, "type Shape{id} = tcp_runtime::TcpSocket;\n").unwrap(),
        Shape::RawFile { .. } => {
            let owner = if representation.actor_context {
                "actor_runtime::ActorId"
            } else {
                "()"
            };
            writeln!(rust, "type Shape{id} = file_handle::RawFile<{owner}>;\n").unwrap();
        }
        Shape::UdpSocket => writeln!(rust, "type Shape{id} = udp_runtime::UdpSocket;\n").unwrap(),
        Shape::ActorReference => {
            writeln!(rust, "type Shape{id} = actor_runtime::ActorReference;\n").unwrap()
        }
        Shape::StreamIterate { initial, next } | Shape::StreamUnfold { initial, next } => {
            writeln!(
                rust,
                "type Shape{id} = crate::ExnShared<({}, {})>;\n",
                representation.rust_type(*initial),
                representation.rust_type(*next)
            )
            .unwrap();
        }
        Shape::StreamResource { start, next, after } => {
            writeln!(
                rust,
                "type Shape{id} = crate::ExnShared<({}, {}, {})>;\n",
                representation.rust_type(*start),
                representation.rust_type(*next),
                representation.rust_type(*after)
            )
            .unwrap();
        }
        Shape::List(element) => {
            let element = element.map_or(Cow::Borrowed("()"), |ty| representation.rust_type(ty));
            writeln!(rust, "type Shape{id} = List<{element}>;\n").unwrap();
        }
        Shape::RecursiveList(leaf) => {
            let leaf = representation.rust_type(*leaf);
            writeln!(rust, "type Shape{id} = List<RecursiveItem<{leaf}>>;\n").unwrap();
        }
        Shape::ListPrefix { element, .. } => {
            let element = representation.rust_type(*element);
            writeln!(rust, "type Shape{id} = List<{element}>;\n").unwrap();
        }
    }
}

// The shape already identifies the callback. Empty environments and a
// single scalar or shared map fit inline without a separate heap allocation.
fn inline_closure(captures: &[Type], shapes: &Shapes) -> bool {
    match captures {
        [] | [Type::Atom(_) | Type::Float | Type::Integer] => true,
        [capture] => matches!(shapes.get(*capture), Some(Shape::Map(..))),
        _ => false,
    }
}

fn emit_product(
    rust: &mut String,
    representation: Representation<'_>,
    id: usize,
    fields: impl Iterator<Item = Type>,
) {
    write!(rust, "type Shape{id} = crate::ExnShared<(").unwrap();
    for ty in fields {
        write!(rust, "{}, ", representation.rust_type(ty)).unwrap();
    }
    rust.push_str(")>;\n\n");
}

/// Emits a call argument in its callee's parameter layout. A recursive call
/// that extends an improper list passes an improper cons chain to a parameter
/// widened to the improper list of its items.
#[allow(clippy::too_many_arguments)]
fn call_argument<'a>(
    arg: &'a TypedExpr,
    callee: &FunctionId,
    position: usize,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let parameter = representation
        .parameters
        .get(callee)
        .and_then(|parameters| parameters.get(position))
        .copied();
    match parameter {
        Some(parameter) if !representation.shapes.same_repr(parameter, arg.ty) => {
            let mut value = String::new();
            expression(arg, indices, &mut value, line, mappings, representation);
            rust.push_str(
                &representation
                    .shapes
                    .widen_argument(&value, arg.ty, parameter),
            );
        }
        _ => expression(arg, indices, rust, line, mappings, representation),
    }
}

fn map_has_key(
    map: &str,
    ty: Type,
    key: Type,
    raise: &impl Fn(&str, Type) -> String,
    representation: Representation<'_>,
) -> String {
    let shapes = representation.shapes;
    match shapes.get(ty) {
        Some(Shape::Union(members)) => {
            let Repr::Shape(id) = shapes.repr(ty) else {
                unreachable!()
            };
            let mut search = format!("match {map} {{ ");
            for (index, &member) in members.iter().enumerate() {
                let present = map_has_key("_member", member, key, raise, representation);
                write!(search, "Shape{id}::V{index}(_member) => {present}, ").unwrap();
            }
            search.push('}');
            search
        }
        Some(Shape::Map(fields, _)) => {
            if let Some((domain, _)) = fields
                && shapes.map_key_layouts_overlap(*domain, key)
            {
                let found = map_lookup(&format!("({map})"), "&_key", key, *domain, representation);
                format!("if ({found}).is_some() {{ \"true\" }} else {{ \"false\" }}")
            } else {
                "\"false\"".into()
            }
        }
        Some(Shape::Struct { fields, .. }) => {
            if !shapes
                .alternatives(&key)
                .iter()
                .any(|member| member.is_atom())
            {
                return "\"false\"".into();
            }
            let names = std::iter::once("__struct__")
                .chain(fields.iter().map(|(name, _)| name.as_str()))
                .map(|name| format!("{name:?}"))
                .collect::<Vec<_>>()
                .join(" | ");
            let atom = representation.project_operand("&_key", key, Type::ATOM);
            format!(r#"if matches!({atom}, Some(&({names}))) {{ "true" }} else {{ "false" }}"#)
        }
        _ => format!("return Err({})", raise(map, ty)),
    }
}

fn map_size(
    value: &str,
    ty: Type,
    raise: &impl Fn(&str, Type) -> String,
    representation: Representation<'_>,
) -> String {
    match representation.shapes.get(ty) {
        Some(Shape::Union(members)) => {
            let Repr::Shape(id) = representation.shapes.repr(ty) else {
                unreachable!()
            };
            let mut size = format!("match {value} {{ ");
            for (index, &member) in members.iter().enumerate() {
                let size_expression = map_size("_member", member, raise, representation);
                write!(size, "Shape{id}::V{index}(_member) => {size_expression}, ").unwrap();
            }
            size.push('}');
            size
        }
        Some(Shape::Map(..)) => format!("({value}).len() as i64"),
        Some(Shape::Struct { fields, .. }) => format!("{}i64", fields.len() + 1),
        _ => format!("return Err({})", raise(value, ty)),
    }
}

fn match_term_error(
    exception: MatchException,
    value: &str,
    ty: Type,
    term: Type,
    representation: Representation<'_>,
) -> String {
    if let Ok(member) = representation.exception_member(&term) {
        let value = owned(&format!("*({value})"), ty, representation);
        let value = representation.shapes.convert(&value, ty, term);
        let class = exception.class();
        let description = exception.description();
        format!(
            "RuntimeError::TypedMatchException {{ class: {class:?}, description: {description:?}, term: Box::new(MatchExceptionTerm::V{member}({value})) }}"
        )
    } else {
        let term = case::term_text(value, ty, representation);
        let variant = match exception {
            MatchException::BadMap => "BadMap",
            MatchException::BadFunction => "BadFunction",
            MatchException::Assignment => "Match",
            MatchException::Case => "CaseClause",
            MatchException::Try => "TryClause",
            MatchException::With => "WithClause",
            MatchException::Key => "Key",
            _ => unreachable!("term error uses a supported late check"),
        };
        format!("RuntimeError::{variant}({term})")
    }
}

/// What every member's read of one `map.field` expression shares.
#[derive(Clone, Copy)]
struct FieldSite<'a> {
    result: Type,
    name: &'a str,
    missing: Option<&'a DotFieldFailure>,
    bad_map: Option<Type>,
    origin: Option<&'a FunctionId>,
    span: &'a Span,
}

fn dot_field_read(
    member: Type,
    access: &DotFieldAccess,
    site: FieldSite<'_>,
    representation: Representation<'_>,
) -> String {
    let FieldSite {
        result,
        name,
        missing,
        bad_map,
        origin,
        span,
    } = site;
    let missing_key = || {
        let failure = missing.expect("optional fields retain their map");
        let map = case::term_text("&_product", member, representation);
        let payload = representation.exception_member(&failure.pair)
            .map_or_else(
                |_| "None".to_owned(),
                |index| {
                    let value = representation.shapes.convert("_product", member, failure.map);
                    format!("Some(Box::new(MatchExceptionTerm::V{index}(crate::ExnShared::new((_key, {value})))))")
                },
            );
        let keys = exception::atom_keys("&_product", member, representation);
        // The payload may take the map, so the keys are read first.
        let error = format!(
            "{{ let _keys = {keys}; RuntimeError::MapKey {{ key: _key, map: {map}, payload: {payload}, keys: _keys }} }}"
        );
        format!(
            "return Err({})",
            reported_error(error, origin, span, representation)
        )
    };
    match access {
        DotFieldAccess::Struct => project(
            member,
            &Projection::StructField(name.into()),
            result,
            representation,
        ),
        DotFieldAccess::Map { field, present } => {
            let read = case::field_lookup(field, "_product", Type::ATOM, result, representation);
            if *present {
                format!("({read}).expect(\"proven map field is present\")")
            } else {
                format!(
                    "match {read} {{ Some(value) => value, None => {} }}",
                    missing_key()
                )
            }
        }
        DotFieldAccess::Missing => missing_key(),
        DotFieldAccess::BadMap => {
            let error = match_term_error(
                MatchException::BadMap,
                "&_product",
                member,
                bad_map.expect("nonmap receiver has a retained layout"),
                representation,
            );
            format!(
                "return Err({})",
                reported_error(error, origin, span, representation)
            )
        }
    }
}

fn map_fields(ty: Type, shapes: &Shapes) -> Option<(Type, Type)> {
    match shapes.get(ty) {
        Some(Shape::Map(fields, _)) => *fields,
        _ => unreachable!("analysis requires a map"),
    }
}

fn list_element(ty: Type, shapes: &Shapes) -> Option<Type> {
    shapes.list_element(ty).expect("analysis requires a list")
}

fn list_member(value: &str, source: Type, needle: Type, shapes: &Shapes) -> String {
    if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(source) {
        let mut search = format!("match {value} {{ ");
        for (index, &member) in members.iter().enumerate() {
            let found = list_member("_member", member, needle, shapes);
            write!(search, "Shape{id}::V{index}(_member) => {found}, ").unwrap();
        }
        search.push('}');
        return search;
    }
    let Some(element) = list_element(source, shapes) else {
        return "false".into();
    };
    let compare = equality::function_name(true, shapes.repr(needle), shapes.repr(element));
    format!("({value}).iter().any(|_item| {compare}(&_needle, _item))")
}

mod iteration;
use iteration::{list_iteration, mixed_iteration, range_iteration};

fn collect_list_items(
    rust: &mut String,
    value: &str,
    source: Type,
    element: Type,
    flatten: bool,
    representation: Representation<'_>,
) {
    let shapes = representation.shapes;
    if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(source) {
        write!(rust, "match {value} {{ ").unwrap();
        for (index, &member) in members.iter().enumerate() {
            write!(rust, "Shape{id}::V{index}(_member) => {{ ").unwrap();
            collect_list_items(rust, "_member", member, element, flatten, representation);
            rust.push_str("}, ");
        }
        rust.push_str("}; ");
        return;
    }
    if flatten && let Some(Shape::RecursiveList(leaf)) = shapes.get(source) {
        let item = shapes.convert("_leaf.clone()", *leaf, element);
        write!(
            rust,
            "flatten_recursive_list({value}, |_leaf| _items.push({item})); "
        )
        .unwrap();
        return;
    }
    match shapes.list_element(source) {
        Some(Some(item)) => {
            write!(rust, "for _item in ({value}).iter() {{ ").unwrap();
            if flatten {
                collect_list_items(rust, "_item", item, element, true, representation);
            } else {
                let item = shapes.convert(&owned("*_item", item, representation), item, element);
                write!(rust, "_items.push({item}); ").unwrap();
            }
            rust.push_str("} ");
        }
        Some(None) => {}
        None => {
            let item = owned(&format!("*({value})"), source, representation);
            let item = shapes.convert(&item, source, element);
            write!(rust, "_items.push({item}); ").unwrap();
        }
    }
}

fn recursive_list(value: &str, source: Type, leaf: Type, item: bool, shapes: &Shapes) -> String {
    if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(source) {
        let mut result = format!("match {value} {{ ");
        for (index, &member) in members.iter().enumerate() {
            let converted = recursive_list("_member", member, leaf, item, shapes);
            write!(result, "Shape{id}::V{index}(_member) => {converted}, ").unwrap();
        }
        result.push('}');
        return result;
    }
    let list = if let Some(Shape::RecursiveList(existing)) = shapes.get(source) {
        if shapes.same_repr(*existing, leaf) {
            format!("({value}).clone()")
        } else {
            let convert = shapes.convert("_leaf.clone()", *existing, leaf);
            format!("map_recursive_list({value}, &|_leaf| {convert})")
        }
    } else {
        match shapes.list_element(source) {
            Some(Some(element)) => {
                let converted = recursive_list("_element", element, leaf, true, shapes);
                format!(
                    "List::from_values(({value}).iter().map(|_element| {converted}).collect::<Vec<_>>().into_iter())"
                )
            }
            Some(None) => "List::from_array([])".into(),
            None => {
                assert!(item, "analysis requires a list at the root");
                let converted = shapes.convert(&format!("({value}).clone()"), source, leaf);
                return format!("RecursiveItem::Leaf({converted})");
            }
        }
    };
    if item {
        format!("RecursiveItem::Branch({list})")
    } else {
        list
    }
}

fn list_prepend(value: &str, source: Type, target: Type, shapes: &Shapes) -> String {
    if shapes.same_repr(source, target) {
        return format!("{value}.prepend(items.into_iter())");
    }
    if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(source) {
        let mut prepend = format!("match {value} {{ ");
        for (index, member) in members.iter().enumerate() {
            let branch = list_prepend("_member", *member, target, shapes);
            write!(prepend, "Shape{id}::V{index}(_member) => {branch}, ").unwrap();
        }
        prepend.push('}');
        return prepend;
    }
    let Some(element) = list_element(source, shapes) else {
        return "List::from_values(items.into_iter())".into();
    };
    let layout = list_element(target, shapes).expect("result includes the tail's element types");
    if shapes.same_repr(element, layout) && !source.is_binary_list() && !target.is_binary_list() {
        return format!("{value}.prepend(items.into_iter())");
    }
    let item = shapes.convert("item", element, layout);
    format!(
        "{{ let _values = items.into_iter().chain({value}.iter().cloned().map(|item| {item})).collect::<Vec<_>>(); List::from_values(_values.into_iter()) }}"
    )
}

fn list_access(
    value: &str,
    source: Type,
    result: Type,
    operation: ListAccess,
    empty: &str,
    representation: Representation<'_>,
) -> String {
    let shapes = representation.shapes;
    let nonempty = if empty == "RuntimeError::NonemptyList" {
        format!("ok_or({empty})?")
    } else {
        format!("ok_or_else(|| {empty})?")
    };
    if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(source) {
        // A match needs no parentheses around a borrowed list.
        let subject = value
            .strip_prefix('(')
            .and_then(|rest| rest.strip_suffix(')'));
        let mut access = format!("match {} {{ ", subject.unwrap_or(value));
        for (index, member) in members.iter().enumerate() {
            let read = list_access("_member", *member, result, operation, empty, representation);
            write!(access, "Shape{id}::V{index}(_member) => {read}, ").unwrap();
        }
        access.push('}');
        return access;
    }
    if let Some(Shape::ImproperCons { head, tail }) = shapes.get(source) {
        let (index, ty) = match operation {
            ListAccess::Head => (0, *head),
            ListAccess::Tail => (1, *tail),
        };
        return shapes.convert(
            &owned(&format!("{value}.{index}"), ty, representation),
            ty,
            result,
        );
    }
    if let Some(Shape::ImproperList { item, terminal }) = shapes.get(source) {
        return match operation {
            ListAccess::Head => shapes.convert(
                &format!("{value}.0.iter().next().expect(\"nonempty improper list\").clone()"),
                *item,
                result,
            ),
            ListAccess::Tail => {
                let tail = improper_remainder(value, "_rest", source, *terminal, result, shapes);
                format!(
                    "{{ let (_, _rest) = {value}.0.match_prefix::<1>(false).expect(\"nonempty improper list\"); {tail} }}"
                )
            }
        };
    }
    if let Some(Shape::RecursiveList(leaf)) = shapes.get(source) {
        return match operation {
            ListAccess::Head => {
                let first_leaf = shapes.convert("_leaf.clone()", *leaf, result);
                let first_branch = shapes.convert("_branch.clone()", source, result);
                format!(
                    "match {value}.iter().next().{nonempty} {{
                        RecursiveItem::Leaf(_leaf) => {first_leaf},
                        RecursiveItem::Branch(_branch) => {first_branch},
                    }}"
                )
            }
            ListAccess::Tail => shapes.convert(
                &format!("{value}.match_prefix::<1>(false).{nonempty}.1"),
                source,
                result,
            ),
        };
    }
    let Some(element) = shapes.list_element(source).flatten() else {
        return format!("return Err({empty})");
    };
    let (read, ty) = match operation {
        ListAccess::Head => (
            format!("{value}.iter().next().cloned().{nonempty}"),
            element,
        ),
        ListAccess::Tail => (
            format!("{value}.match_prefix::<1>(false).{nonempty}.1"),
            source,
        ),
    };
    shapes.convert(&read, ty, result)
}

fn improper_remainder(
    value: &str,
    rest: &str,
    source: Type,
    terminal: Type,
    result: Type,
    shapes: &Shapes,
) -> String {
    let empty = shapes.convert(&format!("{value}.1.clone()"), terminal, result);
    let nonempty = shapes.convert(
        &format!("crate::ExnShared::new(({rest}, {value}.1.clone()))"),
        source,
        result,
    );
    format!("if {rest}.len() == 0 {{ {empty} }} else {{ {nonempty} }}")
}

fn list_endpoint(
    value: &str,
    source: Type,
    result: Type,
    end: ListEnd,
    empty: ListFallback,
    fallback: &str,
    shapes: &Shapes,
) -> String {
    if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(source) {
        let mut dispatch = format!("match {value} {{ ");
        for (index, &member) in members.iter().enumerate() {
            let read = list_endpoint("_member", member, result, end, empty, fallback, shapes);
            write!(dispatch, "Shape{id}::V{index}(_member) => {read}, ").unwrap();
        }
        dispatch.push('}');
        return dispatch;
    }
    if let Some(Shape::ImproperCons { head, .. } | Shape::ImproperList { item: head, .. }) =
        shapes.get(source)
    {
        if end == ListEnd::First {
            let head_value = if matches!(shapes.get(source), Some(Shape::ImproperList { .. })) {
                format!("{value}.0.iter().next().expect(\"nonempty improper list\").clone()")
            } else {
                format!("{value}.0.clone()")
            };
            return shapes.convert(&head_value, *head, result);
        }
        let function = if empty == ListFallback::Raise {
            "List.last!/1"
        } else {
            "List.last/2"
        };
        return format!("return Err({})", builtin_function_clause(function));
    }
    match shapes.list_element(source) {
        None => {
            let function = match (end, empty) {
                (ListEnd::First, ListFallback::Raise) => "List.first!/1",
                (ListEnd::Last, ListFallback::Raise) => "List.last!/1",
                (ListEnd::First, _) => "List.first/2",
                (ListEnd::Last, _) => "List.\"-inlined-last/2-\"/2",
            };
            format!("return Err({})", builtin_function_clause(function))
        }
        Some(None) => fallback.into(),
        Some(Some(element)) => {
            let read = match end {
                ListEnd::First => "iter().next()",
                ListEnd::Last => "iter().last()",
            };
            let item = shapes.convert("(*item).clone()", element, result);
            format!("match {value}.{read} {{ Some(item) => {item}, None => {fallback} }}")
        }
    }
}

fn project(
    value: Type,
    projection: &Projection,
    result: Type,
    representation: Representation<'_>,
) -> String {
    project_with_tuple_error(
        value,
        projection,
        result,
        "RuntimeError::TupleElementType",
        representation,
    )
}

fn project_with_tuple_error(
    value: Type,
    projection: &Projection,
    result: Type,
    tuple_error: &str,
    representation: Representation<'_>,
) -> String {
    let shapes = representation.shapes;
    match (shapes.get(value), projection) {
        (Some(Shape::Tuple(fields)), Projection::TupleElement(index)) => shapes.convert(
            &owned(&format!("_product.{index}"), fields[*index], representation),
            fields[*index],
            result,
        ),
        (Some(Shape::Struct { module, .. }), Projection::StructField(field))
            if field == "__struct__" =>
        {
            shapes.convert(&format!("{module:?}"), Type::ATOM, result)
        }
        (Some(Shape::Struct { fields, .. }), Projection::StructField(name)) => {
            let index = fields
                .binary_search_by(|(field, _)| field.cmp(name))
                .expect("field resolved by analysis");
            shapes.convert(
                &owned(
                    &format!("_product.{index}"),
                    fields[index].1,
                    representation,
                ),
                fields[index].1,
                result,
            )
        }
        (Some(Shape::Union(types)), _) => {
            let Repr::Shape(id) = shapes.repr(value) else {
                unreachable!()
            };
            let mut read = String::from("match _product { ");
            for (member, ty) in types.iter().enumerate() {
                let field =
                    project_with_tuple_error(*ty, projection, result, tuple_error, representation);
                write!(read, "Shape{id}::V{member}(_product) => {field}, ").unwrap();
            }
            read.push('}');
            read
        }
        (_, Projection::TupleElement(_)) => format!("return Err({tuple_error})"),
        _ => unreachable!("invalid field projection"),
    }
}

fn tuple_element_at(
    value: &str,
    ty: Type,
    result: Type,
    error: &impl Fn(&str) -> String,
    representation: Representation<'_>,
) -> String {
    let shapes = representation.shapes;
    match shapes.get(ty) {
        Some(Shape::Tuple(fields)) => {
            let mut read = String::from("match _position { ");
            for (index, &field) in fields.iter().enumerate() {
                let field = shapes.convert(
                    &owned(&format!("({value}).{index}"), field, representation),
                    field,
                    result,
                );
                write!(read, "Some({index}) => {field}, ").unwrap();
            }
            write!(
                read,
                "_ => return Err({}), }}",
                error("TupleElementIndex(false)")
            )
            .unwrap();
            read
        }
        Some(Shape::Union(members)) => {
            let Repr::Shape(id) = shapes.repr(ty) else {
                unreachable!()
            };
            let mut read = format!("match {value} {{ ");
            for (index, &member) in members.iter().enumerate() {
                let field = tuple_element_at("_member", member, result, error, representation);
                write!(read, "Shape{id}::V{index}(_member) => {field}, ").unwrap();
            }
            read.push('}');
            read
        }
        _ => {
            let negative = if representation.bigint {
                "match &_index { Integer::Small(value) => *value < 0, Integer::Big(value) => value.as_ref() < &IBig::from(0) }"
            } else {
                "_index < 0"
            };
            let both = error("TupleElementIndex(true)");
            let non_tuple = error("TupleElementType");
            format!("return Err(if {negative} {{ {both} }} else {{ {non_tuple} }})")
        }
    }
}

fn puts_function(channel: OutputChannel, ty: Repr, newline: bool) -> String {
    let prefix = match (channel, newline) {
        (OutputChannel::Stdout, true) => "puts",
        (OutputChannel::Stderr, true) => "puts_stderr",
        (OutputChannel::Stdout, false) => "write",
        (OutputChannel::Stderr, false) => "write_stderr",
    };
    let name = match ty {
        Repr::Binary => "binary",
        Repr::Atom => "atom",
        Repr::Integer => "integer",
        Repr::Float => "float",
        _ => unreachable!("unsupported output type rejected during analysis"),
    };
    format!("{prefix}_{name}")
}

fn emit_puts(
    rust: &mut String,
    channel: OutputChannel,
    ty: Repr,
    newline: bool,
    representation: Representation<'_>,
) {
    let name = puts_function(channel, ty, newline);
    let stream = channel.name();
    let value_type = match ty {
        Repr::Binary => "&[u8]",
        Repr::Atom => "&str",
        Repr::Integer if representation.bigint => "Integer",
        Repr::Integer => "i64",
        Repr::Float => "Float",
        _ => unreachable!("unsupported output type rejected during analysis"),
    };
    writeln!(rust, "fn {name}(value: {value_type}) -> PutsResult {{").unwrap();
    let finish = if newline {
        r#"output.write_all(b"\n")?;"#
    } else {
        "output.flush()?;"
    };
    match ty {
        Repr::Binary => writeln!(
            rust,
            r#"    use std::io::Write;
    if std::str::from_utf8(value).is_err() {{
        return Err(RuntimeError::InvalidChardata);
    }}
    let mut output = std::io::{stream}().lock();
    output.write_all(value)?;
    {finish}
    Ok("ok")"#
        )
        .unwrap(),
        Repr::Atom if newline => writeln!(
            rust,
            r#"    use std::io::Write;
    let text = if value == "nil" {{ "" }} else {{ value }};
    writeln!(std::io::{stream}().lock(), "{{text}}")?;
    Ok("ok")"#
        )
        .unwrap(),
        Repr::Integer if newline => writeln!(
            rust,
            r#"    use std::io::Write;
    writeln!(std::io::{stream}().lock(), "{{value}}")?;
    Ok("ok")"#
        )
        .unwrap(),
        Repr::Atom | Repr::Integer => {
            let text = if matches!(ty, Repr::Atom) {
                r#"if value == "nil" { "" } else { value }"#
            } else {
                "value"
            };
            writeln!(
                rust,
                r#"    use std::io::Write;
    let mut output = std::io::{stream}().lock();
    write!(output, "{{}}", {text})?;
    output.flush()?;
    Ok("ok")"#
            )
            .unwrap();
        }
        Repr::Float => {
            let binary = puts_function(channel, Repr::Binary, newline);
            writeln!(
                rust,
                "    with_float_text(f64::from_bits(value.0), {binary})"
            )
            .unwrap();
        }
        _ => unreachable!("unsupported output type rejected during analysis"),
    }
    rust.push_str("}\n\n");
}

fn type_test(predicate: TypePredicate, ty: Type, shapes: &Shapes) -> String {
    if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(ty) {
        let mut test = String::from("match _type_value { ");
        for (index, ty) in members.iter().enumerate() {
            let arm = type_test(predicate, *ty, shapes);
            write!(test, "Shape{id}::V{index}(_type_value) => {arm}, ").unwrap();
        }
        test.push('}');
        return test;
    }
    predicate.result_for(ty, shapes).map_or_else(
        || "matches!(_type_value, \"true\" | \"false\")".into(),
        |result| result.to_string(),
    )
}

fn truth_test(ty: Type, shapes: &Shapes) -> String {
    match shapes.layout(ty) {
        (Repr::Atom, _) => "!matches!(_condition, \"false\" | \"nil\")".into(),
        (Repr::Shape(id), Some(Shape::Union(members))) => {
            let mut test = String::from("match _condition { ");
            for (index, ty) in members.iter().enumerate() {
                let arm = truth_test(*ty, shapes);
                write!(test, "Shape{id}::V{index}(_condition) => {arm}, ").unwrap();
            }
            test.push('}');
            test
        }
        _ => "true".into(),
    }
}

fn has_mixed_numeric_comparison(program: &Program) -> bool {
    let mut found = false;
    for function in program.functions.values() {
        function.body.walk(&mut |expr| {
            let (left, right) = match &expr.kind {
                ExprKind::Compare(operation, left, right) if !operation.exact() => {
                    (left.ty, right.ty)
                }
                ExprKind::Extremum(_, left, right) => (left.ty, right.ty),
                ExprKind::ListSequence {
                    operation: ListOperation::Min | ListOperation::Max,
                    element: Some(ty),
                    ..
                } => (*ty, *ty),
                _ => return,
            };
            let left = program.shapes.alternatives(&left);
            let right = program.shapes.alternatives(&right);
            found |= (left.iter().any(|ty| ty.is_integer())
                && right.iter().any(|ty| ty.is_float()))
                || (left.iter().any(|ty| ty.is_float()) && right.iter().any(|ty| ty.is_integer()));
        });
    }
    found
}

fn scalar_test(
    operation: Comparison,
    left: Type,
    right: Type,
    representation: Representation<'_>,
) -> String {
    let shapes = representation.shapes;
    if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(left) {
        let mut result = String::from("match _left { ");
        for (index, ty) in members.iter().enumerate() {
            let test = scalar_test(operation, *ty, right, representation);
            write!(result, "Shape{id}::V{index}(_left) => {test}, ").unwrap();
        }
        result.push('}');
        return result;
    }
    if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(right) {
        let mut result = String::from("match _right { ");
        for (index, ty) in members.iter().enumerate() {
            let test = scalar_test(operation, left, *ty, representation);
            write!(result, "Shape{id}::V{index}(_right) => {test}, ").unwrap();
        }
        result.push('}');
        return result;
    }
    if operation.equality()
        && matches!(
            (left, right),
            (Type::Atom(_), Type::Atom(_)) | (Type::Bitstring, Type::Bitstring)
        )
    {
        let operator = if operation.negated() { "!=" } else { "==" };
        return format!("_left {operator} _right");
    }
    let ordering = scalar_order(operation, left, right, representation);
    format!("({ordering}).{}()", operation.ordering_test())
}

fn comparison_expression<'a>(
    expr: &'a TypedExpr,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
    atom_result: bool,
) {
    let ExprKind::Compare(operation, left, right) = &expr.kind else {
        unreachable!("a comparison result requires a comparison expression")
    };
    write!(
        rust,
        "{{ let _left: &{} = ",
        representation.rust_type(left.ty)
    )
    .unwrap();
    borrow_expression(left, indices, rust, line, mappings, representation);
    write!(
        rust,
        "; let _right: &{} = ",
        representation.rust_type(right.ty)
    )
    .unwrap();
    borrow_expression(right, indices, rust, line, mappings, representation);
    let test = if needs_structural(left.ty, right.ty, representation) && !operation.equality() {
        let order = order::function_name(
            representation.shapes.repr(left.ty),
            representation.shapes.repr(right.ty),
        );
        format!("{order}(_left, _right).{}()", operation.ordering_test())
    } else if needs_structural(left.ty, right.ty, representation) {
        let compare = equality::function_name(
            operation.exact(),
            representation.shapes.repr(left.ty),
            representation.shapes.repr(right.ty),
        );
        let prefix = if operation.negated() { "!" } else { "" };
        format!("{prefix}{compare}(_left, _right)")
    } else {
        scalar_test(*operation, left.ty, right.ty, representation)
    };
    if atom_result {
        write!(rust, "; if {test} {{ \"true\" }} else {{ \"false\" }} }}").unwrap();
    } else {
        write!(rust, "; {test} }}").unwrap();
    }
}

fn scalar_order(
    operation: Comparison,
    left: Type,
    right: Type,
    representation: Representation<'_>,
) -> &'static str {
    use Type::{Atom, Binary, BinaryList, Bitstring, Float, Integer, Shape};

    // Both operands have already been evaluated in source order.
    if operation.exact() && std::mem::discriminant(&left) != std::mem::discriminant(&right) {
        return "std::cmp::Ordering::Less";
    }
    match (left, right) {
        (Float, Float) if operation.exact() => "_left.0.cmp(&_right.0)",
        (Float, Float) => {
            "f64::from_bits(_left.0).partial_cmp(&f64::from_bits(_right.0)).expect(\"finite floats\")"
        }
        (Integer, Integer) if representation.bigint => {
            "match (_left, _right) { (Integer::Small(left), Integer::Small(right)) => left.cmp(right), _ => _left.as_big().cmp(&_right.as_big()) }"
        }
        (Atom(_), Atom(_)) | (Integer, Integer) => "_left.cmp(_right)",
        (Binary, Binary) if representation.owned_binary => {
            "_left.as_bytes().cmp(_right.as_bytes())"
        }
        (Binary, Binary) => "_left.cmp(_right)",
        (Binary | Bitstring, Binary | Bitstring) => "_left.bit_view().compare(_right.bit_view())",
        (Integer, Float) if representation.bigint => {
            "compare_big_float(_left, f64::from_bits(_right.0))"
        }
        (Integer, Float) => "compare_small_float(*_left, f64::from_bits(_right.0))",
        (Float, Integer) if representation.bigint => {
            "compare_big_float(_right, f64::from_bits(_left.0)).reverse()"
        }
        (Float, Integer) => "compare_small_float(*_right, f64::from_bits(_left.0)).reverse()",
        (BinaryList | Shape(_), _) | (_, BinaryList | Shape(_)) => {
            unreachable!("nonscalar comparison rejected during analysis")
        }
        _ if left.comparison_rank() < right.comparison_rank() => "std::cmp::Ordering::Less",
        _ => "std::cmp::Ordering::Greater",
    }
}

fn integer_operand(name: &str, ty: Type, shapes: &Shapes) -> Option<String> {
    if ty.is_integer() {
        return Some(name.into());
    }
    let pattern = integer_pattern("value", ty, shapes)?;
    Some(format!(
        "match {name} {{ {pattern} => value, _ => return Err(RuntimeError::Arithmetic) }}"
    ))
}

fn integer_pattern(name: &str, ty: Type, shapes: &Shapes) -> Option<String> {
    shapes.pattern_for(name, ty, Type::Integer)
}

fn optional_integer(name: &str, ty: Type, shapes: &Shapes) -> String {
    if ty.is_integer() {
        return format!("Some({name})");
    }
    match integer_pattern("number", ty, shapes) {
        Some(pattern) => format!("match {name} {{ {pattern} => Some(number), _ => None }}"),
        None => "None".into(),
    }
}

fn emit_atom_table(rust: &mut String, program: &Program) {
    let mut atoms: BTreeSet<String> = ["", "Elixir", "EXIT", "true", "false", "nil"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    atoms.extend(program.static_atoms.iter().cloned());
    for function in program.functions.values() {
        function.body.walk(&mut |expr| {
            if let ExprKind::Atom(atom) = &expr.kind {
                atoms.insert(atom.clone());
            }
        });
    }
    writeln!(
        rust,
        "const STATIC_NATIVE_ATOMS: &[&str] = &{:?};",
        atoms.into_iter().collect::<Vec<_>>()
    )
    .unwrap();
    rust.push_str(include_str!("runtime/atom_table.rs"));
}

fn charlist_values(
    name: &str,
    ty: Type,
    unicode: bool,
    representation: Representation<'_>,
) -> String {
    if let (Repr::Shape(id), Some(Shape::Union(members))) = representation.shapes.layout(ty) {
        let mut expression = format!("match &{name} {{ ");
        for (variant, member) in members.iter().enumerate() {
            let body = charlist_values("items", *member, unicode, representation);
            write!(expression, "Shape{id}::V{variant}(items) => {body}, ").unwrap();
        }
        expression.push('}');
        return expression;
    }
    let recursive = match representation.shapes.get(ty) {
        Some(Shape::RecursiveList(element)) => Some(*element),
        _ => None,
    };
    let element = recursive.or_else(|| representation.shapes.list_element(ty).flatten());
    let Some(element) = element.filter(|ty| {
        representation
            .shapes
            .alternatives(ty)
            .iter()
            .any(|ty| ty.is_integer())
    }) else {
        return if ty.is_binary_list() {
            format!("({name}).as_slice().is_empty().then(Vec::new)")
        } else {
            format!("(({name}).len() == 0).then(Vec::new)")
        };
    };
    let optional = optional_integer("item", element, representation.shapes);
    let convert = |number: &str| {
        if unicode {
            format!("u32::try_from(*{number}).ok().and_then(char::from_u32)")
        } else {
            format!("u8::try_from(*{number}).ok()")
        }
    };
    let element = if representation.bigint {
        format!(
            "match number {{ Integer::Small(value) => {}, Integer::Big(_) => None }}",
            convert("value")
        )
    } else {
        convert("number")
    };
    let convert = format!("({optional}).and_then(|number| {element})");
    if recursive.is_some() {
        format!(
            "({name}).iter().map(|item| match item {{ RecursiveItem::Leaf(item) => {convert}, RecursiveItem::Branch(_) => None }}).collect()"
        )
    } else {
        format!("({name}).iter().map(|item| {convert}).collect()")
    }
}

fn float_operand(variable: &str, ty: Type, bigint: bool) -> String {
    match ty {
        Type::Float => format!("f64::from_bits({variable}.0)"),
        Type::Integer if bigint => format!("integer_float(&{variable})?"),
        Type::Integer => format!("{variable} as f64"),
        _ => unreachable!("float arithmetic requires numeric operands"),
    }
}

fn math_argument(
    name: &str,
    ty: Type,
    representation: Representation<'_>,
) -> (Option<String>, String) {
    if matches!(ty, Type::Integer | Type::Float) {
        return (None, float_operand(name, ty, representation.bigint));
    }
    let invalid = "return Err(RuntimeError::MathArgument(_bad_arguments))";
    let Some(Shape::Union(members)) = representation.shapes.get(ty) else {
        return (Some("true".to_owned()), invalid.to_owned());
    };
    let Repr::Shape(id) = representation.shapes.repr(ty) else {
        unreachable!("only an interned layout can be a union");
    };
    let mut numeric = Vec::new();
    let mut arms = String::new();
    for (index, &member) in members.iter().enumerate() {
        if matches!(member, Type::Integer | Type::Float) {
            numeric.push(format!("Shape{id}::V{index}(_)"));
            let float = float_operand("_number", member, representation.bigint);
            write!(arms, "Shape{id}::V{index}(_number) => {float}, ").unwrap();
        }
    }
    match numeric.len() {
        0 => (Some("true".to_owned()), invalid.to_owned()),
        count if count == members.len() => (None, format!("match {name} {{ {arms} }}")),
        _ => (
            Some(format!("!matches!(&{name}, {})", numeric.join(" | "))),
            format!("match {name} {{ {arms} _ => {invalid}, }}"),
        ),
    }
}

fn emit_radix(rust: &mut String, representation: Representation<'_>, parse: bool, format: bool) {
    let integer = representation.rust_type(Type::Integer);
    let unpack_radix = if representation.bigint {
        "match value { Integer::Small(value) => Some(value), Integer::Big(_) => None }"
    } else {
        "Some(value)"
    };
    rust.push_str("\nmod int_digits {\n");
    rust.push_str(include_str!("runtime/int_digits.rs"));
    write!(
        rust,
        r#"
}}
fn required_radix(value: {integer}) -> Result<u32, RuntimeError> {{
    let small = {unpack_radix};
    small.and_then(int_digits::integer_radix).ok_or(RuntimeError::InvalidRadix)
}}

"#
    )
    .unwrap();
    if parse {
        let (small, overflow) = if representation.bigint {
            (
                "Integer::Small(value)",
                r#"{
            let text = std::str::from_utf8(text).expect("validated integer text");
            IBig::from_str_radix(text.strip_prefix('+').unwrap_or(text), radix)
                .map(Integer::normalize)
                .map_err(|_| RuntimeError::IntegerInvariant)
        }"#,
            )
        } else {
            ("value", "Err(RuntimeError::IntegerInvariant)")
        };
        write!(
            rust,
            r#"
fn parse_integer(text: &[u8], base: {integer}) -> Result<{integer}, RuntimeError> {{
    parse_integer_digits(text, required_radix(base)?)
}}

fn parse_integer_optional_binary(text: Option<&[u8]>, base: {integer}) -> Result<{integer}, RuntimeError> {{
    match (text, required_radix(base)) {{
        (Some(text), Ok(radix)) => parse_integer_digits(text, radix),
        (Some(_), Err(error)) => Err(error),
        (None, Ok(_)) => Err(RuntimeError::NonbinaryArgument),
        (None, Err(_)) => Err(RuntimeError::ComputedBifArgument(b"  * 1st argument: not a binary\n  * 2nd argument: not an integer in the range 2 through 36\n".to_vec())),
    }}
}}

fn parse_integer_digits(text: &[u8], radix: u32) -> Result<{integer}, RuntimeError> {{
    match int_digits::parse_small(text, radix) {{
        Ok(value) => Ok({small}),
        Err(int_digits::ParseSmallError::InvalidText) => Err(RuntimeError::InvalidIntegerText),
        Err(int_digits::ParseSmallError::Overflow) => {overflow},
    }}
}}

"#
        )
        .unwrap();
    }
    if format {
        rust.push_str(include_str!("runtime/int_format.rs"));
        let render = if representation.bigint {
            r#"match value {
        Integer::Small(value) => format_small_integer(value, radix),
        Integer::Big(value) => {
            let mut text = value.in_radix(radix).to_string();
            text.make_ascii_uppercase();
            Binary::Owned(text.into_bytes().into())
        }
    }"#
        } else {
            "format_small_integer(value, radix)"
        };
        write!(
            rust,
            r#"
fn format_integer(value: {integer}, base: {integer}) -> Result<Binary, RuntimeError> {{
    format_integer_arguments(Some(value), Some(base))
}}

fn format_integer_arguments(value: Option<{integer}>, base: Option<{integer}>) -> Result<Binary, RuntimeError> {{
    let radix = base.and_then(|base| required_radix(base).ok());
    let (value, radix) = match (value, radix) {{
        (Some(value), Some(radix)) => (value, radix),
        (value, radix) => {{
            let mut message = String::new();
            if value.is_none() {{
                message.push_str("  * 1st argument: not an integer\n");
            }}
            if radix.is_none() {{
                message.push_str("  * 2nd argument: not an integer in the range 2 through 36\n");
            }}
            return Err(RuntimeError::ComputedBifArgument(message.into_bytes()));
        }}
    }};
    Ok({render})
}}

"#
        )
        .unwrap();
    }
}

fn tuple_values<'a>(
    items: &'a [TypedExpr],
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    rust.push('(');
    for item in items {
        expression(item, indices, rust, line, mappings, representation);
        rust.push_str(", ");
    }
    rust.push(')');
}

fn list_values<'a>(
    items: &'a [TypedExpr],
    target: Type,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    rust.push('[');
    if let Some(element) = list_element(target, representation.shapes) {
        for item in items {
            write!(
                rust,
                "{{ let item: {} = ",
                representation.rust_type(item.ty)
            )
            .unwrap();
            expression(item, indices, rust, line, mappings, representation);
            let value = representation.shapes.convert("item", item.ty, element);
            write!(rust, "; {value} }}, ").unwrap();
        }
    }
    rust.push(']');
}

fn block_prefix<'a>(
    prefix: &'a [TypedExpr],
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    for item in prefix {
        if matches!(item.kind, ExprKind::Atom(_)) {
            continue;
        }
        let statement = rust.len();
        rust.push_str("let _ = ");
        let start = rust.len();
        expression(item, indices, rust, line, mappings, representation);
        if case::ungroup(rust, start) {
            // Reading a place has no effect.
            rust.truncate(statement);
        } else {
            rust.push_str("; ");
        }
    }
}

fn expression<'a>(
    expr: &'a TypedExpr,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    mappings.push(Mapping {
        generated_line: line,
        node: &expr.id,
        source: &expr.span,
    });
    // Plain assignments bypass the full case emitter. Transfer where
    // the bound body is emitted so both paths retain the same bindings.
    if let Some(plan) = representation.cons
        && let Some(site) = plan.site(expr)
    {
        plan.transfer((site, expr), indices, rust, line, mappings, representation);
        return;
    }
    if let Some(vacated) = moves::take_vacated(expr) {
        rust.push_str("{ let _taken = ");
        expression(expr, indices, rust, line, mappings, representation);
        rust.push_str("; ");
        rust.push_str(&vacate::field(&vacated, representation));
        rust.push_str("_taken }");
        return;
    }
    match &expr.kind {
        ExprKind::ForeignCall {
            prototype,
            library,
            arguments,
            callback,
        } => {
            rust.push_str("{ ");
            if let Some(library) = library {
                rust.push_str("let _ffi_library = ");
                expression(library, indices, rust, line, mappings, representation);
                rust.push_str("; ");
            }
            for (index, argument) in arguments.iter().enumerate() {
                write!(rust, "let _arg{index} = ").unwrap();
                expression(argument, indices, rust, line, mappings, representation);
                rust.push_str("; ");
            }
            if let Some(callback) = callback {
                let Parameter::Callback(signature) = &prototype.parameters[callback.index] else {
                    unreachable!("foreign invocation corresponds to the callback parameter");
                };
                rust.push_str("let mut _ffi_scope = ScopedCallback::new(|");
                for (index, scalar) in signature.args.iter().enumerate() {
                    write!(rust, "_encoded{index}: {}, ", scalar.rust()).unwrap();
                }
                write!(
                    rust,
                    "| -> Result<{}, RuntimeError> {{ let _ffi_callback = _arg{}.clone(); ",
                    signature.result.rust(),
                    callback.index
                )
                .unwrap();
                for (index, &scalar) in signature.args.iter().enumerate() {
                    let value = scalar_from_c(&format!("_encoded{index}"), scalar, representation);
                    write!(rust, "let _callback_arg{index} = {value}; ").unwrap();
                }
                rust.push_str("let _callback_result = ");
                expression(
                    &callback.body,
                    indices,
                    rust,
                    line,
                    mappings,
                    representation,
                );
                let result = if signature.result == Scalar::Void {
                    "()".into()
                } else {
                    let name = signature.result.name();
                    let error = format!("RuntimeError::ForeignCallbackResult({name:?})");
                    checked_scalar_to_c(
                        "_callback_result",
                        signature.result,
                        &error,
                        representation,
                    )
                };
                write!(rust, "; Ok({result}) }}); let (_ffi_trampoline, _ffi_context) = {}(&mut _ffi_scope); ", signature.bridge()).unwrap();
            }
            emit_foreign_call(rust, prototype, library.is_some(), representation);
        }
        ExprKind::ForeignScope {
            acquire,
            release,
            arguments,
            callback,
            body,
        } => {
            rust.push_str("{ ");
            for (index, argument) in arguments.iter().enumerate() {
                write!(rust, "let _arg{index} = ").unwrap();
                expression(argument, indices, rust, line, mappings, representation);
                rust.push_str("; ");
            }
            rust.push_str("let _ffi_callback = ");
            expression(callback, indices, rust, line, mappings, representation);
            rust.push_str("; let _acquired = { ");
            emit_foreign_call(rust, acquire, false, representation);
            let error = format!("C acquisition function {} returned null", acquire.symbol);
            write!(rust, "; let _pointer = std::ptr::NonNull::new(_acquired.0).ok_or_else(|| RuntimeError::Raised({error:?}.as_bytes().to_vec()))?; let _guard = ForeignHandleGuard {{ pointer: _pointer, release: exn_c_{} }}; let _ffi_resource = _guard.borrow_handle(); ", release.symbol).unwrap();
            expression(body, indices, rust, line, mappings, representation);
            rust.push_str(" }");
        }
        ExprKind::ForeignCallback => {
            rust.push_str("_ffi_callback");
            if needs_clone(expr.ty, representation) {
                rust.push_str(".clone()");
            }
        }
        ExprKind::ForeignCallbackArg(index) => {
            write!(rust, "_callback_arg{index}.clone()").unwrap()
        }
        ExprKind::ForeignResource => rust.push_str("_ffi_resource"),
        ExprKind::EtfInput(payload) => rust.push_str(match payload {
            EtfPayload::Binary => "Binary::from_buffer(_etf_input)",
            EtfPayload::Int64 if representation.bigint => "Integer::Small(_etf_input)",
            EtfPayload::Int64 | EtfPayload::Integer | EtfPayload::Atom | EtfPayload::Term => {
                "_etf_input"
            }
        }),
        ExprKind::EtfCallback => {
            rust.push_str("_etf_callback");
            if needs_clone(expr.ty, representation) {
                rust.push_str(".clone()");
            }
        }
        ExprKind::EtfServe {
            callback,
            body,
            payload,
            atoms,
            schema,
        } => {
            rust.push_str("{ let _etf_callback = ");
            expression(callback, indices, rust, line, mappings, representation);
            if let Some(schema) = schema {
                let request = etf::decode(schema, representation);
                let result = representation.rust_type(body.ty);
                write!(rust, "; etf_runtime::serve(std::io::stdin().lock(), std::io::BufWriter::new(std::io::stdout().lock()), \"term\", |_wire| Ok({request}), |_etf_input, _etf_reply| -> Result<(), RuntimeError> {{ let _etf_output: {result} = ").unwrap();
                expression(body, indices, rust, line, mappings, representation);
                rust.push_str("; ");
                if !body.diverges() {
                    etf::encode(rust, "&_etf_output", body.ty, representation);
                }
                rust.push_str("Ok(()) })?; \"ok\" }");
                return;
            }
            let result =
                representation.rust_type(payload.scalar_type().expect("scalar worker output type"));
            let (serve, handler) = match payload {
                EtfPayload::Int64 => ("serve_int64", "|_etf_input| -> Result<i64, RuntimeError>"),
                EtfPayload::Integer => (
                    "serve_integer",
                    "|value| match value { etf_runtime::IntegerPayload::Small(value) => Integer::Small(value), etf_runtime::IntegerPayload::Big { digits, negative } => { let value = IBig::from(ibig::UBig::from_le_bytes(digits)); Integer::normalize(if negative { -value } else { value }) } }, |_etf_input, _etf_reply| -> Result<(), RuntimeError>",
                ),
                EtfPayload::Binary => (
                    "serve_binary",
                    "|_etf_input, _etf_reply| -> Result<(), RuntimeError>",
                ),
                EtfPayload::Atom => (
                    "serve_atom",
                    "|_etf_input| -> Result<&'static str, RuntimeError>",
                ),
                EtfPayload::Term => unreachable!("term worker has a schema"),
            };
            write!(rust, "; etf_runtime::{serve}(std::io::stdin().lock(), std::io::BufWriter::new(std::io::stdout().lock()), ").unwrap();
            if *payload == EtfPayload::Atom {
                write!(rust, "&{atoms:?}, ").unwrap();
            }
            write!(rust, "{handler} {{ let _etf_output: {result} = ").unwrap();
            expression(body, indices, rust, line, mappings, representation);
            match payload {
                EtfPayload::Int64 if representation.bigint => {
                    rust.push_str("; match _etf_output { Integer::Small(value) => Ok(value), Integer::Big(value) => i64::try_from(value.as_ref()).map_err(|_| std::io::Error::other(\"ETF: result outside i64\").into()), } ");
                }
                EtfPayload::Int64 | EtfPayload::Atom => rust.push_str("; Ok(_etf_output) "),
                EtfPayload::Integer => rust.push_str("; match _etf_output { Integer::Small(value) => etf_runtime::append_integer(_etf_reply, value), Integer::Big(value) => { let negative = value.as_ref() < &IBig::from(0); etf_runtime::append_big_integer(_etf_reply, &integer_magnitude(value.as_ref()).to_le_bytes(), negative)?; } } Ok(()) "),
                EtfPayload::Binary => rust.push_str(
                    "; etf_runtime::append_binary(_etf_reply, _etf_output.as_bytes())?; Ok(()) ",
                ),
                EtfPayload::Term => unreachable!("term worker has a schema"),
            }
            rust.push_str("})?; \"ok\" }");
        }
        ExprKind::ActorSelf => rust.push_str("_actor.pid()"),
        ExprKind::ActorYield => rust.push_str(r#"{ tokio::task::yield_now().await; "true" }"#),
        ExprKind::TlsProviderReady => {
            rust.push_str(r#"if exnative_tls::provider_ready() { "true" } else { "false" }"#)
        }
        ExprKind::ActorGroupLeader { kernel: false } => rust.push_str("_actor.group_leader()"),
        ExprKind::ActorGroupLeader { kernel: true } => {
            rust.push_str("_actor.kernel_group_leader()")
        }
        ExprKind::ActorIoInputDevice { value, pid } => {
            rust.push_str("{ let _device = ");
            expression(value, indices, rust, line, mappings, representation);
            let shapes = representation.shapes;
            let standard_io = shapes.convert(r#""standard_io""#, Type::ATOM, expr.ty);
            let standard_error = shapes.convert(r#""standard_error""#, Type::ATOM, expr.ty);
            let missing = shapes.convert(r#""undefined""#, Type::ATOM, expr.ty);
            let endpoint = shapes.convert("_endpoint", *pid, expr.ty);
            let group = if representation.application_start {
                "let _endpoint = _actor.route_application_io(_endpoint); "
            } else {
                ""
            };
            let by_pid = format!(
                "{group}if _actor.is_standard_io(_endpoint) {{ {standard_io} }} else {{ {endpoint} }}"
            );
            let named = if representation.application_start {
                format!("{{ {by_pid} }}")
            } else {
                endpoint
            };
            let resolved =
                references::variants("&_device", value.ty, "_candidate", shapes, |device, ty| {
                    if ty.is_atom() {
                        format!(
                            r#"match *({device}) {{
                            "standard_io" => {{ let _endpoint = _actor.group_leader(); {by_pid} }},
                            "standard_error" => {standard_error},
                            name => match _actor.whereis(name) {{
                                Some(_endpoint) => {named},
                                None => {missing},
                            }},
                        }}"#
                        )
                    } else if shapes.same_repr(ty, *pid) {
                        format!("{{ let _endpoint = *({device}); {by_pid} }}")
                    } else {
                        missing.clone()
                    }
                });
            write!(rust, "; {resolved} }}").unwrap();
        }
        ExprKind::ActorSetGroupLeader {
            first,
            second,
            elixir,
            pid,
        } => {
            rust.push_str("{ let _first = ");
            expression(first, indices, rust, line, mappings, representation);
            rust.push_str("; let _second = ");
            expression(second, indices, rust, line, mappings, representation);
            let first = representation.project_operand("_first", first.ty, *pid);
            let second = representation.project_operand("_second", second.ty, *pid);
            let (target, leader) = if *elixir {
                ("first", "second")
            } else {
                ("second", "first")
            };
            write!(
                rust,
                r#"; match ({first}, {second}) {{
                    (Some(first), Some(second)) if _actor.set_group_leader({target}, {leader}) => "true",
                    _ => return Err(RuntimeError::BifArgument("")),
                }} }}"#
            ).unwrap();
        }
        ExprKind::Udp(call) => {
            udp::emit(expr.ty, call, indices, rust, line, mappings, representation)
        }
        ExprKind::Inet(call) => {
            inet::emit(expr.ty, call, indices, rust, line, mappings, representation)
        }
        ExprKind::InetText(call) => {
            inet_text::emit(expr.ty, call, indices, rust, line, mappings, representation)
        }
        ExprKind::HostName => host_name::emit(rust, representation),
        ExprKind::SendFile(call) => {
            send_file::emit(expr.ty, call, indices, rust, line, mappings, representation)
        }
        ExprKind::DecodePacket(call) => {
            decode_packet::emit(expr, call, indices, rust, line, mappings, representation)
        }
        ExprKind::SocketOptions(call) => {
            socket_options::emit(expr.ty, call, indices, rust, line, mappings, representation)
        }
        ExprKind::Tcp(call) => {
            tcp::emit(expr.ty, call, indices, rust, line, mappings, representation)
        }
        ExprKind::FileHandle(call) => {
            file_handle::emit(expr.ty, call, indices, rust, line, mappings, representation);
        }
        ExprKind::SupervisorArgument(index) => {
            write!(rust, "_start_arg{index}").unwrap();
            if needs_clone(expr.ty, representation) {
                rust.push_str(".clone()");
            }
        }
        ExprKind::ApplicationStart(plan) => {
            application::start(plan, expr.ty, indices, rust, line, mappings, representation)
        }
        ExprKind::ApplicationStop { app, not_started } => {
            application::stop(app, *not_started, expr.ty, rust, representation)
        }
        ExprKind::ApplicationProcessOwner { value, found } => {
            application::process_owner(
                value.as_deref(),
                (*found, expr.ty),
                indices,
                rust,
                line,
                mappings,
                representation,
            );
        }
        ExprKind::SupervisorStart(plan) => {
            supervisor::start(plan, expr.ty, indices, rust, line, mappings, representation)
        }
        ExprKind::GenServerReply(plan) => {
            gen_server::reply(plan, indices, rust, line, mappings, representation)
        }
        ExprKind::GenServerStopValue { actual } => {
            let place = if *actual {
                "_actual_reason.0"
            } else {
                "_payload"
            };
            rust.push_str(&owned(place, expr.ty, representation));
        }
        ExprKind::GenServerRequest(plan) => {
            gen_server::request(plan, expr, indices, rust, line, mappings, representation)
        }
        ExprKind::GenServerInput(index) => {
            rust.push_str(&owned(
                &format!("_server_arg{index}"),
                expr.ty,
                representation,
            ));
        }
        ExprKind::GenServerFailure => rust.push_str("_server_failure"),
        ExprKind::GenServerStart(plan) => {
            gen_server::start(plan, expr, indices, rust, line, mappings, representation)
        }
        ExprKind::BadMap { value, arguments } => {
            rust.push_str("{ let _term = ");
            expression(value, indices, rust, line, mappings, representation);
            rust.push_str("; let _source_arguments = ");
            expression(arguments, indices, rust, line, mappings, representation);
            let error = match_term_error(
                MatchException::BadMap,
                "&_term",
                value.ty,
                value.ty,
                representation,
            );
            let origin = representation
                .actor_frames
                .get(&actor_frames::site(expr))
                .copied();
            let error = if let Some(origin) = origin
                && let Some(failures) = representation.actor_failures
                && failures
                    .source_arguments
                    .contains_key(&representation.shapes.repr(arguments.ty))
                && failures
                    .matched
                    .contains_key(&(MatchException::BadMap, representation.shapes.repr(value.ty)))
            {
                let member = representation
                    .exception_member(&arguments.ty)
                    .expect("source error arguments retained");
                let frame = source_frame(origin, &expr.span, representation);
                format!(
                    "RuntimeError::Source(Box::new(SourceFailure {{ cause: {error}, origin: {frame}, partial: false, error_info: false, library: &[], origin_replaced: false, origin_arguments: Some(Box::new(MatchExceptionTerm::V{member}(_source_arguments))), builtin: None, callers: Vec::new() }}))"
                )
            } else {
                error
            };
            write!(rust, "; return Err({error}); }}").unwrap();
        }
        ExprKind::MapField {
            value,
            name,
            members,
            missing,
            bad_map,
        } => {
            write!(rust, "{{ let _key = {name:?}; let _product = ").unwrap();
            expression(value, indices, rust, line, mappings, representation);
            rust.push_str("; ");
            let origin = representation
                .actor_frames
                .get(&actor_frames::site(expr))
                .copied();
            let site = FieldSite {
                result: expr.ty,
                name: &name[..],
                missing: missing.as_ref(),
                bad_map: *bad_map,
                origin,
                span: &expr.span,
            };
            let read = |member, access| dot_field_read(member, access, site, representation);
            if let (Repr::Shape(id), Some(Shape::Union(alternatives))) =
                representation.shapes.layout(value.ty)
            {
                rust.push_str("match _product { ");
                for (index, (&member, access)) in alternatives.iter().zip(members).enumerate() {
                    let read = read(member, access);
                    write!(rust, "Shape{id}::V{index}(_product) => {read}, ").unwrap();
                }
                rust.push_str("} ");
            } else {
                rust.push_str(&read(value.ty, &members[0]));
            }
            rust.push_str(" }");
        }
        ExprKind::BadFunction(value) => {
            rust.push_str("{ let _invalid = ");
            expression(value, indices, rust, line, mappings, representation);
            let error = match_term_error(
                MatchException::BadFunction,
                "&_invalid",
                value.ty,
                value.ty,
                representation,
            );
            let origin = representation
                .actor_frames
                .get(&actor_frames::site(expr))
                .copied();
            let error = sourced_error(error, origin, &expr.span, representation);
            write!(rust, "; return Err({error}); }}").unwrap();
        }
        ExprKind::UndefinedMfa {
            module,
            function,
            arguments,
        } => {
            rust.push_str("{ let _actual_arguments = ");
            expression(arguments, indices, rust, line, mappings, representation);
            let arity = match representation.shapes.list_element(arguments.ty) {
                Some(None) => "0",
                Some(Some(_)) => "_actual_arguments.len()",
                None => unreachable!("undefined MFA only receives a proper argument list"),
            };
            write!(rust, "; return Err(RuntimeError::UndefinedMfa {{ module: {module:?}, function: {function:?}, arity: {arity} }}); }}").unwrap();
        }
        ExprKind::UndefinedExternalCall {
            module,
            function,
            arity,
        } => {
            rust.push_str("{ let _module = ");
            case::operand(module, indices, rust, line, mappings, representation);
            write!(
                rust,
                "; return Err(RuntimeError::UndefinedMfa {{ module: _module, function: {function:?}, arity: {arity} }}); }}"
            )
            .unwrap();
        }
        ExprKind::BadArity {
            function,
            arity,
            arguments,
            term,
        } => {
            rust.push_str("{ let _arguments = ");
            expression(arguments, indices, rust, line, mappings, representation);
            let details = if let Some(element) = list_element(arguments.ty, representation.shapes) {
                let text = case::value_text("item", element, representation);
                format!("_arguments.iter().map(|item| {text}).collect::<Vec<_>>().join(\", \")")
            } else {
                "String::new()".to_owned()
            };
            let term = term
                .and_then(|ty| representation.exception_member(&ty).ok())
                .map_or_else(|| "None".to_owned(), |member| {
                    format!("Some(Box::new(MatchExceptionTerm::V{member}(crate::ExnShared::new(((), _arguments)))))")
                });
            let error = format!(
                "RuntimeError::BadArity(Box::new(BadArityFailure {{ function: {function:?}, arity: {arity}, count: _arguments.len(), arguments: {details}, term: {term} }}))"
            );
            let origin = representation
                .actor_frames
                .get(&actor_frames::site(expr))
                .copied();
            let error = sourced_error(error, origin, &expr.span, representation);
            write!(rust, "; return Err({error}); }}").unwrap();
        }
        ExprKind::ActorMakeRef => rust.push_str("_actor.make_ref()?"),
        ExprKind::ActorIdentityText(kind, identity) => {
            rust.push_str("{ let _identity = ");
            expression(identity, indices, rust, line, mappings, representation);
            let message = match kind {
                ActorIdentityKind::Pid => "  * 1st argument: not a pid\n",
                ActorIdentityKind::Reference => "  * 1st argument: not a reference\n",
            };
            let error = sourced_error(
                format!("RuntimeError::BifArgument({message:?})"),
                representation
                    .actor_frames
                    .get(&actor_frames::site(expr))
                    .copied(),
                &expr.span,
                representation,
            );
            let text = references::variants(
                "&_identity",
                identity.ty,
                "_actor_identity",
                representation.shapes,
                |value, ty| match (kind, representation.shapes.get(ty)) {
                    (ActorIdentityKind::Pid, Some(Shape::ActorPid))
                    | (ActorIdentityKind::Reference, Some(Shape::ActorReference)) => {
                        format!("format!(\"{{:#}}\", {value})")
                    }
                    _ => format!("return Err({error})"),
                },
            );
            let point = if representation.bigint {
                "Integer::Small(i64::from(point))"
            } else {
                "i64::from(point)"
            };
            write!(rust, "; let _text: String = {text}; List::from_values(_text.bytes().map(|point| {point})) }}")
                .unwrap();
        }
        ExprKind::ActorAlias(None) => {
            rust.push_str("_actor.alias(actor_runtime::AliasMode::Explicit, false)?")
        }
        ExprKind::ActorAlias(Some(options)) => {
            rust.push_str("{ let _options = ");
            expression(options, indices, rust, line, mappings, representation);
            let settings =
                actor_options("_options", options.ty, ActorOptions::Alias, representation);
            write!(
                rust,
                "; let (mode, priority) = {settings}; _actor.alias(mode, priority)? }}"
            )
            .unwrap();
        }
        ExprKind::ActorUnalias { reference } => {
            rust.push_str("{ let _reference = ");
            expression(reference, indices, rust, line, mappings, representation);
            let revoke = references::variants(
                "_reference",
                reference.ty,
                "_ref",
                representation.shapes,
                |value, ty| match representation.shapes.get(ty) {
                    Some(Shape::ActorReference) => format!("_actor.unalias({value})"),
                    Some(Shape::BinaryPatternReference) => "false".into(),
                    _ => references::INVALID.into(),
                },
            );
            write!(rust, "; if {revoke} {{ \"true\" }} else {{ \"false\" }} }}").unwrap();
        }
        ExprKind::ActorAlive(pid) => {
            rust.push_str(if representation.record_calls {
                "{ let _pid = "
            } else {
                "if _actor.is_alive("
            });
            expression(pid, indices, rust, line, mappings, representation);
            if representation.record_calls {
                representation.record_call(rust, "erlang", "is_process_alive", 1);
                rust.push_str("; if _actor.is_alive(_pid");
            }
            rust.push_str(") { \"true\" } else { \"false\" }");
            if representation.record_calls {
                rust.push_str(" }");
            }
        }
        ExprKind::ActorRegister {
            pid,
            name,
            direct: true,
        } => {
            rust.push_str("{ let _name = ");
            expression(name, indices, rust, line, mappings, representation);
            rust.push_str("; let _pid = ");
            expression(pid, indices, rust, line, mappings, representation);
            representation.record_call(rust, "erlang", "register", 2);
            let result = process_names::registration(name.ty, pid.ty, representation);
            write!(rust, "; {result} }}").unwrap();
        }
        ExprKind::ActorRegister {
            pid,
            name,
            direct: false,
        } => {
            rust.push_str("{ let _pid = ");
            expression(pid, indices, rust, line, mappings, representation);
            rust.push_str("; let _name = ");
            expression(name, indices, rust, line, mappings, representation);
            representation.record_call(rust, "Elixir.Process", "register", 2);
            representation.record_call(rust, "erlang", "register", 2);
            let reserved = builtin_function_clause("Process.register/2");
            write!(rust, "; match _actor.register(_pid, _name) {{ Ok(()) => \"true\", Err(actor_runtime::RegisterError::Reserved) => return Err({reserved}), Err(actor_runtime::RegisterError::Unavailable | actor_runtime::RegisterError::AlreadyNamed | actor_runtime::RegisterError::Taken(_)) => return Err(RuntimeError::ProcessRegistration(_pid.to_string(), _name)), }} }}").unwrap();
        }
        ExprKind::GlobalName(op, args, pid) => {
            use crate::analysis::GlobalName;
            rust.push_str("{ let _key = ");
            expression(&args[0], indices, rust, line, mappings, representation);
            let key = map_keys::identity("&_key", args[0].ty, representation);
            match op {
                GlobalName::Lookup => {
                    let found = representation.shapes.convert("_owner", *pid, expr.ty);
                    let missing =
                        representation
                            .shapes
                            .convert("\"undefined\"", Type::ATOM, expr.ty);
                    write!(rust, "; match _actor.global_whereis(&({key}).0) {{ Some(_owner) => {found}, None => {missing} }} }}").unwrap();
                }
                GlobalName::Register => {
                    rust.push_str("; let _pid = ");
                    expression(&args[1], indices, rust, line, mappings, representation);
                    let owner = representation.project_operand("_pid", args[1].ty, *pid);
                    let failure = builtin_function_clause("global.register_name/2");
                    write!(rust, "; let Some(_owner) = {owner} else {{ return Err({failure}); }}; if _actor.global_register(({key}).0, _owner) {{ \"yes\" }} else {{ \"no\" }} }}").unwrap();
                }
                GlobalName::Unregister => {
                    write!(rust, "; _actor.global_unregister(&({key}).0); \"ok\" }}").unwrap();
                }
            }
        }
        ExprKind::ActorUnregister(name) => {
            rust.push_str("{ let _name = ");
            expression(name, indices, rust, line, mappings, representation);
            representation.record_call(rust, "erlang", "unregister", 1);
            let name = representation.project_operand("_name", name.ty, Type::ATOM);
            write!(
                rust,
                "; if ({name}).is_some_and(|name| _actor.unregister(name)) {{ \"true\" }} else {{ return Err(RuntimeError::ProcessArgument(\"not a pid\")); }} }}"
            ).unwrap();
        }
        ExprKind::ActorList { names } => {
            let method = if *names {
                "registered_names"
            } else {
                "local_processes"
            };
            write!(rust, "List::from_values(_actor.{method}().into_iter())").unwrap();
        }
        ExprKind::ActorWhereis { name, pid, direct } => {
            rust.push_str("{ let _name = ");
            expression(name, indices, rust, line, mappings, representation);
            if !direct {
                representation.record_call(rust, "Elixir.Process", "whereis", 1);
            }
            representation.record_call(rust, "erlang", "whereis", 1);
            let name = representation.project_operand("_name", name.ty, Type::ATOM);
            let found = representation.shapes.convert("_pid", *pid, expr.ty);
            let missing = if *direct { "\"undefined\"" } else { "\"nil\"" };
            let missing = representation.shapes.convert(missing, Type::ATOM, expr.ty);
            write!(rust, "; let Some(name) = {name} else {{ return Err(RuntimeError::BifArgument(\"  * 1st argument: not an atom\\n\")); }}; match _actor.whereis(name) {{ Some(_pid) => {found}, None => {missing} }} }}").unwrap();
        }
        ExprKind::ProcessInfo(call) => {
            rust.push_str("{ let _pid = ");
            expression(&call.pid, indices, rust, line, mappings, representation);
            let arity = if let Some(item) = &call.item {
                rust.push_str("; let _item = ");
                expression(item, indices, rust, line, mappings, representation);
                2
            } else {
                1
            };
            if call.elixir {
                representation.record_call(rust, "Elixir.Process", "info", arity);
            }
            representation.record_call(rust, "erlang", "process_info", arity);
            if let Some(snapshot) = &call.snapshot {
                process_info::snapshot_reader(
                    snapshot,
                    indices,
                    rust,
                    line,
                    mappings,
                    representation,
                );
            }
            let info = process_info::process_info(call, expr.ty, representation);
            write!(rust, "; {info} }}").unwrap();
        }
        ExprKind::ActorMonitor {
            target,
            options,
            named_subject,
            message,
        } => {
            if options.is_some() || named_subject.is_some() {
                rust.push_str("{ let _target = ");
                expression(target, indices, rust, line, mappings, representation);
                let Some(Shape::Tuple(fields)) = representation.shapes.get(*message) else {
                    unreachable!("monitor notifications are tuples");
                };
                let settings = if let Some(options) = options {
                    rust.push_str("; let _options = ");
                    expression(options, indices, rust, line, mappings, representation);
                    process_monitor::options("_options", options.ty, fields[0], representation)
                } else {
                    r#"(None, false, "DOWN")"#.into()
                };
                let monitor = process_monitor::configured(
                    "_target",
                    target.ty,
                    *named_subject,
                    *message,
                    representation,
                );
                write!(
                    rust,
                    "; let (alias, priority, tag) = {settings}; {monitor} }}"
                )
                .unwrap();
            } else {
                rust.push_str("_actor.monitor(");
                expression(target, indices, rust, line, mappings, representation);
                let notification = down_message(*message, representation);
                write!(rust, ", {notification})?").unwrap();
            }
        }
        ExprKind::ActorDemonitor {
            reference,
            flush,
            info,
        } => {
            rust.push_str("{ let _reference = ");
            expression(reference, indices, rust, line, mappings, representation);
            let remove = references::variants(
                "&_reference",
                reference.ty,
                "_ref",
                representation.shapes,
                |value, ty| match representation.shapes.get(ty) {
                    Some(Shape::ActorReference) => format!("_actor.demonitor(*({value}))"),
                    Some(Shape::BinaryPatternReference) => "false".into(),
                    _ => references::INVALID.into(),
                },
            );
            write!(rust, "; let _removed = {remove}; ").unwrap();
            if *flush && let Some(message) = representation.actor_message {
                let predicate = monitor_message_matches(
                    "&message.0",
                    message,
                    reference.ty,
                    representation.shapes,
                );
                write!(rust, "_actor.flush_monitor(|message| {predicate}); ").unwrap();
            }
            rust.push_str(if *info {
                "if _removed { \"true\" } else { \"false\" } }"
            } else {
                "\"true\" }"
            });
        }
        ExprKind::Ets(call) => {
            rust.push_str("{ ");
            for (index, argument) in call.args.iter().enumerate() {
                write!(rust, "let _ets_arg{index} = ").unwrap();
                expression(argument, indices, rust, line, mappings, representation);
                rust.push_str("; ");
            }
            let operation = ets::operation(call, expr.ty, representation);
            let names: Vec<_> = (0..call.args.len())
                .map(|index| format!("_ets_arg{index}"))
                .collect();
            let names: Vec<_> = names.iter().map(String::as_str).collect();
            if located_builtin(expr, "error", &names, representation).is_some() {
                // The operation moves its operands, and the frame needs them.
                let copies: String = names
                    .iter()
                    .zip(&call.args)
                    .filter(|(_, operand)| needs_clone(operand.ty, representation))
                    .map(|(name, _)| format!("let {name} = {name}.clone(); "))
                    .collect();
                let body = format!("{copies}{operation}");
                rust.push_str(&located_body(expr, &names, body, representation));
            } else {
                rust.push_str(&operation);
            }
            rust.push_str(" }");
        }
        ExprKind::ActorTimer(call) => {
            rust.push_str("{ ");
            for (index, argument) in call.args.iter().enumerate() {
                write!(rust, "let _timer_arg{index} = ").unwrap();
                expression(argument, indices, rust, line, mappings, representation);
                rust.push_str("; ");
            }
            rust.push_str(&process_timer::operation(call, representation));
            rust.push_str(" }");
        }
        ExprKind::ActorLink { pid, message } => {
            if message.is_some() {
                rust.push_str("if !_actor.link(");
            } else {
                rust.push_str("{ _actor.unlink(");
            }
            expression(pid, indices, rust, line, mappings, representation);
            if let Some(message) = message {
                let notification = exit_message(*message, representation);
                write!(rust, ", {notification}) {{ return Err(RuntimeError::ProcessNoProc); }} else {{ \"true\" }}").unwrap();
            } else {
                rust.push_str("); \"true\" }");
            }
        }
        ExprKind::ActorSaveCalls(args) => {
            rust.push_str("{ ");
            for (index, arg) in args.iter().enumerate() {
                write!(rust, "let _flag{index} = ").unwrap();
                expression(arg, indices, rust, line, mappings, representation);
                rust.push_str("; ");
            }
            rust.push_str(&process_flags::save_calls(args, representation));
            rust.push_str(" }");
        }
        ExprKind::ActorTrapExit(value) => {
            rust.push_str("{ let _trap = match ");
            if representation.record_calls {
                rust.push_str("{ let _value = ");
            }
            expression(value, indices, rust, line, mappings, representation);
            if representation.record_calls {
                representation.record_call(rust, "erlang", "process_flag", 2);
                rust.push_str("; _value }");
            }
            rust.push_str(" { \"true\" => true, \"false\" => false, _ => return Err(RuntimeError::InvalidTrapExit) }; if _actor.set_trap_exit(_trap) { \"true\" } else { \"false\" } }");
        }
        ExprKind::ActorExitSignal {
            pid,
            reason,
            message,
        } => {
            rust.push_str("{ let _recipient = ");
            expression(pid, indices, rust, line, mappings, representation);
            rust.push_str("; let _reason = ");
            case::operand(reason, indices, rust, line, mappings, representation);
            let signal = exit_message(*message, representation);
            let reason =
                representation
                    .shapes
                    .convert("_reason", reason.ty, representation.actor_exit);
            write!(
                rust,
                "; _actor.exit_signal(_recipient, ActorExitReason({reason}), {signal}).await; \"true\" }}"
            )
            .unwrap();
        }
        ExprKind::ActorMessage => rust.push_str("(*_actor_message).clone()"),
        ExprKind::ActorCallback => {
            rust.push_str("_actor_callback");
            if needs_clone(expr.ty, representation) {
                rust.push_str(".clone()");
            }
        }
        ExprKind::ActorHibernate { callback, body } => {
            rust.push_str("{ let _actor_callback = ");
            case::operand(callback, indices, rust, line, mappings, representation);
            let result = representation.rust_type(body.ty);
            rust.push_str("; hibernate::suspend(Box::new(move |_actor| ");
            representation.begin_actor_callback(rust);
            write!(rust, "let _: {result} = ").unwrap();
            expression(body, indices, rust, line, mappings, representation);
            rust.push_str("; Ok(()) }))).await?; unreachable!() }");
        }
        ExprKind::ActorSpawn {
            entry,
            callback,
            body,
            signal,
            settings,
        } => {
            rust.push_str("{ let _actor_callback = ");
            case::operand(callback, indices, rust, line, mappings, representation);
            let result = representation.rust_type(body.ty);
            if let Some(settings) = settings {
                rust.push_str("; let _options = ");
                expression(
                    &settings.option_list,
                    indices,
                    rust,
                    line,
                    mappings,
                    representation,
                );
            }
            // A forwarded argument list belongs to the spawning call.
            // Reject a bad list here even if nobody queries :initial_call.
            let initial = if let Some(entry) = entry {
                let arity = if let Some(n) = entry.arity {
                    n.to_string()
                } else {
                    let length = process_spawn::argument_count(callback.ty, representation);
                    write!(rust, "; let _arity: usize = {length}").unwrap();
                    "_arity".into()
                };
                format!("Some(({:?}, {:?}, {arity})), ", entry.module, entry.name)
            } else {
                "None, ".into()
            };
            let initial = if representation.track_function {
                initial.as_str()
            } else {
                ""
            };
            let spawn = if let Some(settings) = settings {
                let options = process_spawn::options(settings, representation);
                write!(rust, "; let (_link_enabled, _monitor_settings) = {options}; let (_child, _reference) = ").unwrap();
                "_actor.spawn_configured"
            } else {
                match signal {
                    Some(SpawnSignal::Down(_)) => "crate::ExnShared::new(_actor.spawn_monitor",
                    Some(SpawnSignal::Exit(_)) => "_actor.spawn_link",
                    None => "_actor.spawn",
                }
            };
            let separator = if settings.is_some() { "" } else { "; " };
            let (start, finish) = if representation.hibernation {
                ("hibernate::run(_actor, async { ", ".map(|_| ()) }).await")
            } else {
                ("", "")
            };
            write!(
                rust,
                "{separator}{spawn}({initial}move |child| async move {{ let _actor = &child; "
            )
            .unwrap();
            representation.reset_callers(rust);
            write!(
                rust,
                "let _result = {start}(async {{ Ok::<{result}, RuntimeError>("
            )
            .unwrap();
            expression(body, indices, rust, line, mappings, representation);
            let reason = actor_exit_reason("error", representation);
            write!(rust, ") }}).await{finish}; if let Err(error) = _result {{ _actor.mark_exit({reason}); if !matches!(error.source_error(), RuntimeError::Exited(_)) {{ let _ = error.report(true, false); }} }} }}").unwrap();
            match (settings, signal) {
                (Some(settings), _) => {
                    rust.push_str(&process_spawn::finish(settings, expr.ty, representation));
                }
                (None, Some(SpawnSignal::Down(message))) => {
                    let notification = down_message(*message, representation);
                    write!(rust, ", {notification})?) }}").unwrap();
                }
                (None, Some(SpawnSignal::Exit(message))) => {
                    let notification = exit_message(*message, representation);
                    write!(rust, ", {notification})? }}").unwrap();
                }
                (None, None) => rust.push_str(")? }"),
            }
        }
        ExprKind::ActorSend {
            pid,
            value,
            options,
        } => {
            rust.push_str("{ let _recipient = ");
            expression(pid, indices, rust, line, mappings, representation);
            rust.push_str("; let _message = ");
            expression(value, indices, rust, line, mappings, representation);
            let message = representation.shapes.convert(
                &owned("_message", value.ty, representation),
                value.ty,
                representation
                    .actor_message
                    .expect("an emitted send contributes to the message layout"),
            );
            let (priority, result) = if let Some(options) = options {
                rust.push_str("; let _options = ");
                expression(options, indices, rust, line, mappings, representation);
                let priority =
                    actor_options("_options", options.ty, ActorOptions::Send, representation);
                write!(rust, "; let _priority = {priority}").unwrap();
                ("_priority", "\"ok\"")
            } else {
                ("false", "_message")
            };
            if representation.record_calls {
                let arity = if options.is_some() { 3 } else { 2 };
                write!(rust,"; _actor.record_call(actor_runtime::SavedCall::Function(\"erlang\", \"send\", {arity})); _actor.record_call(actor_runtime::SavedCall::Send)").unwrap();
            }
            let post = actor_post(
                "_recipient",
                pid.ty,
                &message,
                priority,
                if options.is_some() {
                    r#"RuntimeError::BifArgument("  * 1st argument: invalid destination\n")"#
                } else {
                    r#"RuntimeError::ProcessArgument("invalid destination")"#
                },
                representation.shapes,
            );
            write!(rust, "; {post}; {result} }}").unwrap();
        }
        ExprKind::ActorWait { timeout, after, .. } => {
            rust.push_str("{ let _timeout = ");
            expression(timeout, indices, rust, line, mappings, representation);
            let delay = actor_delay("_timeout", timeout.ty, representation);
            let delay = actor_sourced_delay(&format!("({delay})"), expr, representation);
            write!(rust, "; actor_runtime::wait_milliseconds({delay}?).await; ").unwrap();
            if representation.record_calls {
                rust.push_str("_actor.record_call(actor_runtime::SavedCall::Timeout); ");
            }
            expression(after, indices, rust, line, mappings, representation);
            rust.push_str(" }");
        }
        ExprKind::NativeWait { timeout, after } => {
            rust.push_str("{ let _timeout = ");
            expression(timeout, indices, rust, line, mappings, representation);
            let delay = actor_delay("_timeout", timeout.ty, representation);
            write!(rust, "; native_wait(({delay})?); ").unwrap();
            expression(after, indices, rust, line, mappings, representation);
            rust.push_str(" }");
        }
        ExprKind::ActorReceive { matcher, after, .. } => {
            let ExprKind::Case { clauses, .. } = &matcher.kind else {
                unreachable!()
            };
            rust.push_str("{ enum ReceiveArm { ");
            for (index, clause) in clauses.iter().enumerate() {
                write!(rust, "Case{index}(").unwrap();
                for (_, binding) in moves::read_bindings(clause) {
                    write!(rust, "{}, ", representation.rust_type(binding.ty)).unwrap();
                }
                rust.push_str("), ");
            }
            rust.push_str("} ");
            if let Some((duration, _)) = after {
                rust.push_str("let _timeout = ");
                expression(duration, indices, rust, line, mappings, representation);
                let delay = actor_delay("_timeout", duration.ty, representation);
                write!(rust, "; let _delay = {delay}; let _deadline = match &_delay {{ Ok(delay) => actor_runtime::Deadline::after(*delay), Err(_) => actor_runtime::Deadline::Immediate, }}; ").unwrap();
            } else {
                rust.push_str("let _deadline = actor_runtime::Deadline::Infinite; ");
            }
            rust.push_str("let _selected = _actor.receive(_deadline, |message| { let _actor_message = &message.0; (|| -> Result<Option<ReceiveArm>, RuntimeError> { Ok(");
            case::select(matcher, indices, rust, line, mappings, representation);
            rust.push_str(") })().unwrap_or(None) }).await; ");
            if representation.record_calls {
                rust.push_str("_actor.record_call(if _selected.is_some() { actor_runtime::SavedCall::Receive } else { actor_runtime::SavedCall::Timeout }); ");
            }
            rust.push_str("match _selected { ");
            for (index, clause) in clauses.iter().enumerate() {
                write!(rust, "Some(ReceiveArm::Case{index}(").unwrap();
                let names = rust.len();
                rust.push_str(")) => ");
                let start = rust.len();
                emit_rescue_result(
                    &clause.body,
                    expr.ty,
                    indices,
                    rust,
                    line,
                    mappings,
                    representation,
                );
                let read = unread::variables(&rust[start..]);
                let mut pattern = String::new();
                for (version, _) in moves::read_bindings(clause) {
                    if read.contains(version) {
                        write!(pattern, "{}v{version}, ", moves::mutability(*version)).unwrap();
                    } else {
                        pattern.push_str("_, ");
                    }
                }
                rust.insert_str(names, &pattern);
                rust.push_str(", ");
            }
            rust.push_str("None => ");
            if let Some((_, fallback)) = after {
                let delay = actor_sourced_delay("_delay", expr, representation);
                write!(rust, "{{ let _ = {delay}?; ").unwrap();
                emit_rescue_result(
                    fallback,
                    expr.ty,
                    indices,
                    rust,
                    line,
                    mappings,
                    representation,
                );
                rust.push_str(" }");
            } else {
                rust.push_str("unreachable!(\"an infinite receive has no timeout\")");
            }
            rust.push_str(" } }");
        }
        ExprKind::FunctionRef => rust.push_str("()"),
        ExprKind::HasFunctionArity(function, arity) => {
            rust.push_str("{ let _function = ");
            expression(function, indices, rust, line, mappings, representation);
            rust.push_str("; let _arity = ");
            expression(arity, indices, rust, line, mappings, representation);
            let expected = representation.project_operand("_arity", arity.ty, Type::Integer);
            let noninteger = "  * 2nd argument: not an integer\n";
            let negative = "  * 2nd argument: out of range\n";
            let start = rust.len();
            write!(rust, "; let _requested = ({expected}).ok_or_else(|| RuntimeError::BifArgument({noninteger:?}))?; ").unwrap();
            let count = if representation.bigint {
                format!(
                    "match _requested {{ Integer::Small(n) if n >= 0 => Some(n), Integer::Big(n) if n.as_ref() >= &IBig::from(0) => None, _ => return Err(RuntimeError::BifArgument({negative:?})), }}"
                )
            } else {
                format!(
                    "if _requested < 0 {{ return Err(RuntimeError::BifArgument({negative:?})); }} else {{ Some(_requested) }}"
                )
            };
            write!(rust, "let _expected = {count}; let _actual: Option<i64> = ").unwrap();
            let domain = representation.shapes;
            if let (Repr::Shape(id), Some(Shape::Union(members))) = domain.layout(function.ty) {
                rust.push_str("match _function { ");
                for (index, &member) in members.iter().enumerate() {
                    let actual = domain.function_arity(member);
                    write!(rust, "Shape{id}::V{index}(_) => {actual:?}, ").unwrap();
                }
                rust.push('}');
            } else {
                write!(rust, "{:?}", domain.function_arity(function.ty)).unwrap();
            }
            rust.push_str("; if _expected.is_some() && _actual == _expected { \"true\" } else { \"false\" } }");
            place_rest(rust, start, expr, representation);
        }
        ExprKind::FunctionArity(function, arities) => {
            rust.push_str("{ let _function = ");
            expression(function, indices, rust, line, mappings, representation);
            rust.push_str("; ");
            if representation.bigint {
                rust.push_str("Integer::Small(");
            }
            if let (Repr::Shape(id), Some(Shape::Union(_))) =
                representation.shapes.layout(function.ty)
            {
                rust.push_str("match _function { ");
                for (member, arity) in arities.iter().enumerate() {
                    write!(rust, "Shape{id}::V{member}(_) => {arity}i64, ").unwrap();
                }
                rust.push('}');
            } else {
                write!(rust, "{}i64", arities[0]).unwrap();
            }
            if representation.bigint {
                rust.push(')');
            }
            rust.push_str(" }");
        }
        ExprKind::StringMyersDifference(left, right) => {
            rust.push_str("string_myers_difference(");
            expression(left, indices, rust, line, mappings, representation);
            rust.push_str(", ");
            expression(right, indices, rust, line, mappings, representation);
            rust.push_str(")?");
        }
        ExprKind::CharlistGrapheme {
            value,
            charlist,
            item,
            clustered,
        } => {
            rust.push_str("{ let _text = ");
            expression(value, indices, rust, line, mappings, representation);
            let outcome = raw_grapheme::charlist_result(
                value.ty,
                *charlist,
                *item,
                *clustered,
                expr.ty,
                representation,
            );
            write!(rust, "; {outcome} }}").unwrap();
        }
        ExprKind::UnicodeGrapheme {
            value,
            charlist,
            pair,
            list,
            error,
        } => {
            rust.push_str("{ let _text = ");
            expression(value, indices, rust, line, mappings, representation);
            let outcome = raw_grapheme::result(
                expr.ty,
                raw_grapheme::Layout {
                    charlist: *charlist,
                    pair: *pair,
                    list: *list,
                    error: *error,
                },
                representation,
            );
            write!(rust, "; {outcome} }}").unwrap();
        }
        ExprKind::JaroSimilarity {
            left,
            right,
            public,
            error,
        } => {
            rust.push_str("match binary_jaro_similarity(&(");
            expression(left, indices, rust, line, mappings, representation);
            rust.push_str("), &(");
            expression(right, indices, rust, line, mappings, representation);
            let error = bad_argument_binary("remainder", *error, representation);
            write!(
                rust,
                r#"), {public}) {{
                Ok(score) => Float(score.to_bits()),
                Err(JaroError::Grapheme) => return Err(RuntimeError::BifArgument("")),
                Err(JaroError::Malformed(remainder)) => return Err({error}),
            }}"#
            )
            .unwrap();
        }
        ExprKind::PosixCalendar(operation, value) => {
            rust.push_str("{ let _calendar = ");
            expression(value, indices, rust, line, mappings, representation);
            let outcome = posix_time::outcome(*operation, value.ty, representation);
            write!(rust, "; {outcome} }}").unwrap();
        }
        ExprKind::UnicodeTitlecase { value, error } => {
            rust.push_str("{ let _text = ");
            expression(value, indices, rust, line, mappings, representation);
            let error = bad_argument_binary("_text", *error, representation);
            write!(rust, "; match binary_titlecase(&_text) {{ Some(value) => value, None => return Err({error}), }} }}").unwrap();
        }
        ExprKind::UnicodeListTitlecase(value) => {
            rust.push_str("{ let _text = ");
            expression(value, indices, rust, line, mappings, representation);
            let decode = if representation.bigint {
                "|point| match point { Integer::Small(value) => u32::try_from(*value).ok(), Integer::Big(_) => None }"
            } else {
                "|point| u32::try_from(*point).ok()"
            };
            let encode = if representation.bigint {
                "|point: char| Integer::Small(i64::from(u32::from(point)))"
            } else {
                "|point: char| i64::from(u32::from(point))"
            };
            let one = builtin_function_clause(":unicode_util.cp/1");
            let many = builtin_function_clause(":unicode_util.cpl/2");
            write!(
                rust,
                "; match list_titlecase(&_text, {decode}, {encode}) {{
                    Some(value) => value,
                    None => return Err(if _text.len() == 1 {{ {one} }} else {{ {many} }}),
                }} }}"
            )
            .unwrap();
        }
        ExprKind::FlatUnicodeCodepoint(call) => {
            rust.push_str("{ let _input = ");
            expression(&call.value, indices, rust, line, mappings, representation);
            let outcome = flat_codepoint::outcome(call, expr.ty, representation);
            write!(rust, "; {outcome} }}").unwrap();
        }
        ExprKind::ImproperUnicodeCodepoint(call) => {
            rust.push_str("{ let _input = ");
            expression(&call.value, indices, rust, line, mappings, representation);
            let outcome = flat_codepoint::improper_outcome(call, expr.ty, representation);
            write!(rust, "; {outcome} }}").unwrap();
        }
        ExprKind::NestedUnicodeCodepoint(call) => {
            rust.push_str("{ let _input = ");
            expression(&call.value, indices, rust, line, mappings, representation);
            let outcome = nested_codepoint::outcome(call, expr.ty, representation);
            write!(rust, "; {outcome} }}").unwrap();
        }
        ExprKind::NestedUnicodeGrapheme(call) => {
            rust.push_str("{ let _input = ");
            expression(&call.value, indices, rust, line, mappings, representation);
            let outcome = nested_grapheme::outcome(call, expr.ty, representation);
            write!(rust, "; {outcome} }}").unwrap();
        }
        ExprKind::ErlangStringLength(call) => {
            rust.push_str("{ let _input = ");
            expression(&call.value, indices, rust, line, mappings, representation);
            let outcome = nested_grapheme::length(call, representation);
            write!(rust, "; {outcome} }}").unwrap();
        }
        ExprKind::UnicodeCodepoint {
            value,
            empty,
            found,
            error,
        } => {
            rust.push_str("{ let _text = ");
            expression(value, indices, rust, line, mappings, representation);
            let point = if representation.bigint {
                "Integer::Small(i64::from(point))"
            } else {
                "i64::from(point)"
            };
            let found = representation.shapes.convert(
                &format!(
                    "crate::ExnShared::new(({point}, _text.byte_slice(width, bytes.len() - width)))"
                ),
                *found,
                expr.ty,
            );
            let empty = representation
                .shapes
                .convert("List::from_array([])", *empty, expr.ty);
            let error = representation.shapes.convert(
                r#"crate::ExnShared::new(("error", _text))"#,
                *error,
                expr.ty,
            );
            write!(
                rust,
                "; let bytes = _text.as_bytes(); match first_utf8_codepoint(bytes) {{ Some((point, width)) => {found}, None if bytes.is_empty() => {empty}, None => {error} }} }}"
            )
            .unwrap();
        }
        ExprKind::Grapheme(operation, value) => {
            rust.push_str("{ let _text = ");
            expression(value, indices, rust, line, mappings, representation);
            let bytes = if representation.owned_binary {
                "_text.as_bytes()"
            } else {
                "_text"
            };
            let outcome = grapheme_outcome(*operation, expr.ty, bytes, representation);
            write!(rust, "; {outcome} }}").unwrap();
        }
        ExprKind::CompileBinaryPattern(value) => {
            rust.push_str("{ let _pattern = ");
            expression(value, indices, rust, line, mappings, representation);
            let needles = binary_pattern::needles("_pattern", value.ty, representation);
            write!(
                rust,
                "; crate::ExnShared::new(compile_binary_pattern({needles})?) }}"
            )
            .unwrap();
        }
        ExprKind::BinaryPatternNeedles {
            tag,
            reference,
            reference_type,
        } => {
            rust.push_str("{ let _tag = ");
            expression(tag, indices, rust, line, mappings, representation);
            rust.push_str("; let _reference = ");
            expression(reference, indices, rust, line, mappings, representation);
            let tag = representation.project_operand("_tag", tag.ty, Type::ATOM);
            let reference =
                representation.project_operand("_reference", reference.ty, *reference_type);
            write!(rust,
                "; let (Some(_tag), Some(_reference)) = ({tag}, {reference}) else {{ return Err(invalid_binary_pattern(2)); }};
                 _reference.needles(_tag)? }}").unwrap();
        }
        ExprKind::BinaryMatch(call) => {
            rust.push_str("{ let _subject_arg = ");
            expression(&call.args[0], indices, rust, line, mappings, representation);
            rust.push_str("; let _patterns_arg = ");
            expression(&call.args[1], indices, rust, line, mappings, representation);
            rust.push_str("; let _start_arg = ");
            expression(&call.args[2], indices, rust, line, mappings, representation);
            rust.push_str("; let _finish_arg = ");
            expression(&call.args[3], indices, rust, line, mappings, representation);
            if let Some(replacement) = call.args.get(4) {
                rust.push_str("; let _replacement_arg = ");
                expression(replacement, indices, rust, line, mappings, representation);
            }
            let body = binary_search::binary_match(call, expr.ty, representation);
            write!(rust, "; {body} }}").unwrap();
        }
        ExprKind::UnicodeConversion(call) => {
            rust.push_str("{ let _unicode_input = ");
            expression(&call.value, indices, rust, line, mappings, representation);
            rust.push_str("; ");
            for (encoding, name) in [
                (&call.input_encoding, "_unicode_source"),
                (&call.output_encoding, "_unicode_destination"),
            ] {
                if let Some(operand) = encoding.dynamic() {
                    write!(rust, "let {name} = ").unwrap();
                    expression(operand, indices, rust, line, mappings, representation);
                    rust.push_str("; ");
                }
            }
            rust.push_str(&unicode_conversion::conversion(
                call,
                expr.ty,
                representation,
            ));
            rust.push_str(" }");
        }
        ExprKind::UnicodeNormalization {
            form,
            value,
            error_tuple,
        } => {
            rust.push_str("{ let _text = ");
            expression(value, indices, rust, line, mappings, representation);
            let good = representation.shapes.convert(
                "Binary::from_buffer(text.into_bytes())",
                Type::Binary,
                expr.ty,
            );
            let invalid = representation.shapes.convert("crate::ExnShared::new((\"error\", Binary::from_buffer(prefix.into_bytes()), _text.byte_slice(offset, _text.byte_length() - offset)))", *error_tuple, expr.ty);
            write!(rust,
                "; match unicode_normalization::normalize(_text.as_bytes(), unicode_normalization::Form::{form:?}) {{
                    Ok(text) => {good},
                    Err(unicode_normalization::NormalizeError::Invalid {{ prefix, offset }}) => {invalid},
                    Err(unicode_normalization::NormalizeError::BadArgument) => return Err(RuntimeError::BifArgument(\"  * 1st argument: not valid character data (an iodata term)\\n\")),
                }} }}"
            ).unwrap();
        }
        ExprKind::GraphemeRange {
            operation,
            text,
            index,
            count,
        } => {
            rust.push_str("{ let _grapheme_text = ");
            expression(text, indices, rust, line, mappings, representation);
            rust.push_str("; let _grapheme_index = ");
            expression(index, indices, rust, line, mappings, representation);
            if let Some(count) = count {
                rust.push_str("; let _grapheme_count = ");
                expression(count, indices, rust, line, mappings, representation);
            }
            rust.push_str("; ");
            let outcome = grapheme_range(
                *operation,
                text.ty,
                index.ty,
                count.as_ref().map(|count| count.ty),
                expr.ty,
                representation,
            );
            write!(rust, "{outcome} }}").unwrap();
        }
        ExprKind::TryValue => rust.push_str("_try_value"),
        ExprKind::Unreachable => {
            rust.push_str("unreachable!(\"a call to a function that always raises returned\")")
        }
        ExprKind::TryReason => rust.push_str("_try_reason"),
        ExprKind::TryStacktrace { stop_before } => {
            let module = stop_before
                .as_ref()
                .map(|module| format!("Some({module:?})"));
            let boundary = module.as_deref().unwrap_or("None");
            let stack = if representation.paths.is_some() {
                "handler_stack(_callers, "
            } else {
                "source_stack("
            };
            write!(
                rust,
                "{{ let RuntimeError::Source(failure) = &_try_error else {{ return Err(RuntimeError::UnsupportedStacktrace); }}; if failure.partial {{ return Err(RuntimeError::UnsupportedStacktrace); }} {stack}failure, failure.cause.has_exception_info(), {boundary}) }}"
            )
            .unwrap();
        }
        ExprKind::Transfer(kind, value, origin) => {
            write!(
                rust,
                "{{ let _reason: {} = ",
                representation.rust_type(value.ty)
            )
            .unwrap();
            expression(value, indices, rust, line, mappings, representation);
            let reason =
                representation
                    .shapes
                    .convert("_reason", value.ty, representation.transfer_type);
            let variant = transfer_variant(*kind);
            let error = source_stack::raised(
                format!("RuntimeError::{variant}(TransferReason({reason}))"),
                origin.as_ref(),
                &expr.span,
                representation,
            );
            write!(rust, "; return Err({error}); }}").unwrap();
        }
        ExprKind::Raise(kind, message, origin) => {
            // The slots for formatting a failure otherwise occur in every
            // recursive frame, even on calls that never take this branch.
            // Keep the original Result context for errors in the message.
            let outline =
                representation.outline_raises && !matches!(message.kind, ExprKind::Binary(_));
            if outline {
                rust.push_str("{ #[cold] #[inline(never)] fn _failed<T>(make: impl FnOnce() -> Result<T, RuntimeError>) -> Result<T, RuntimeError> { make() } return _failed(|| ");
            }
            rust.push_str("{ let _message = ");
            expression(message, indices, rust, line, mappings, representation);
            let bytes = if representation.owned_binary {
                "_message.as_bytes()"
            } else {
                "_message"
            };
            let variant = match kind {
                RaiseKind::Runtime => "Raised",
                RaiseKind::ExplicitRuntime => "ExplicitRuntime",
                RaiseKind::Argument => "ExplicitArgument",
            };
            let error = sourced_error(
                format!("RuntimeError::{variant}({bytes}.to_vec())"),
                origin.as_ref(),
                &expr.span,
                representation,
            );
            if outline {
                write!(rust, "; Err({error}) }}); }}").unwrap();
            } else {
                write!(rust, "; return Err({error}); }}").unwrap();
            }
        }
        ExprKind::Binary(bytes) if representation.owned_binary => {
            write!(rust, "Binary::Literal(&{bytes:?})").unwrap()
        }
        ExprKind::Binary(bytes) => {
            write!(
                rust,
                "{{ let _binary: &'static [u8] = &{bytes:?}; _binary }}"
            )
            .unwrap();
        }
        ExprKind::RegexProgram {
            source,
            options,
            exported,
        } => {
            let (flags, any_crlf) = regex_options(options);
            let display = regex_display(options);
            write!(
                rust,
                "RegexProgram::compile(&{source:?}, {flags}, {any_crlf}, {exported}, {display})?"
            )
            .unwrap();
        }
        ExprKind::RegexCompile {
            source,
            options,
            terms,
            result,
        } => {
            rust.push_str("{ let _source = ");
            expression(source, indices, rust, line, mappings, representation);
            let (flags, crlf) = regex_options(options);
            let exported = options
                .iter()
                .any(|option| matches!(option, RegexOption::Export));
            let display = regex_display(options);
            write!(rust, "; let _compiled = RegexProgram::compile_dynamic(_source.as_bytes(), {flags}, {crlf}, {exported}, {display}); ").unwrap();
            if result.is_some() {
                rust.push_str("match _compiled { Ok(_program) => { let _regex = ");
            } else {
                let place = place_error(expr, representation).unwrap_or_default();
                write!(rust, "let _program = _compiled{place}?; ").unwrap();
            }
            if let Some(terms) = terms {
                rust.push_str("crate::ExnShared::new((");
                expression(terms, indices, rust, line, mappings, representation);
                rust.push_str(", _program, _source))");
            } else {
                rust.push_str("_program");
            }
            if let Some(result) = result {
                let success = representation.shapes.convert(
                    "crate::ExnShared::new((\"ok\", _regex))",
                    result.success,
                    expr.ty,
                );
                let failure = representation.shapes.convert("crate::ExnShared::new((\"error\", crate::ExnShared::new((_reason, _position))))", result.failure, expr.ty);
                let (point, position) = if representation.bigint {
                    (
                        "Integer::Small(i64::from(point))",
                        "Integer::Small(_position)",
                    )
                } else {
                    ("i64::from(point)", "_position")
                };
                write!(rust, "; {success} }}, Err(RuntimeError::RegexPattern(message, offset)) => {{ let _reason = List::from_values(message.bytes().map(|point| {point})); let _position = i64::try_from(offset).map_err(|_| RuntimeError::SystemLimit)?; let _position = {position}; {failure} }}, Err(error) => return Err(error), }}").unwrap();
            }
            rust.push_str(" }");
        }
        ExprKind::Regex {
            left,
            right,
            call,
            run,
        } => {
            rust.push_str("{ let _left = ");
            case::operand(left, indices, rust, line, mappings, representation);
            rust.push_str("; let _right = ");
            case::operand(right, indices, rust, line, mappings, representation);
            let mut start = rust.len();
            let jit = matches!(
                call,
                crate::analysis::RegexCall::JitMatch | crate::analysis::RegexCall::JitRun
            );
            let (program, subject) = if call.regex_first() {
                ("_left", "_right")
            } else {
                ("_right", "_left")
            };
            if let Some(run) = run {
                let offset = if let Some((first, rest)) = run.offsets.split_first() {
                    rust.push_str("; let _offset = ");
                    expression(first, indices, rust, line, mappings, representation);
                    for value in rest {
                        rust.push_str("; let _ = ");
                        expression(value, indices, rust, line, mappings, representation);
                    }
                    start = rust.len();
                    if representation.bigint {
                        rust.push_str("; let _offset = match _offset { Integer::Small(offset) => regex_runtime::regex_offset(offset)?, Integer::Big(_) => return Err(RuntimeError::RegexOptions) }");
                    } else {
                        rust.push_str("; let _offset = regex_runtime::regex_offset(_offset)?");
                    }
                    "_offset"
                } else {
                    "0"
                };
                if call.scans_all() {
                    if matches!(run.capture, RegexCapture::None) {
                        let list = empty_list(expr.ty, representation);
                        write!(rust, "; {program}.scan_subject({subject}.as_bytes(), {offset}, |_| Ok(()))?; {list} }}").unwrap();
                    } else {
                        let captures =
                            regex_capture_result(run, program, subject, representation.bigint);
                        write!(rust, "; let mut _rows = Vec::new(); {program}.scan_subject({subject}.as_bytes(), {offset}, |_found| {{ let _captures = {captures}; ").unwrap();
                        if matches!(run.capture, RegexCapture::AllNames) {
                            rust.push_str("if _captures.len() != 0 { _rows.push(_captures); } ");
                        } else {
                            rust.push_str("_rows.push(_captures); ");
                        }
                        rust.push_str("Ok(()) })?; List::from_values(_rows.into_iter()) }");
                    }
                } else {
                    let shapes = representation.shapes;
                    let captures_type = shapes
                        .alternatives(&expr.ty)
                        .iter()
                        .copied()
                        .find(|&ty| !ty.is_atom())
                        .expect("capture result includes a collection");
                    let none = shapes.convert("\"nil\"", Type::ATOM, expr.ty);
                    let some = shapes.convert("_captures", captures_type, expr.ty);
                    let captures =
                        regex_capture_result(run, program, subject, representation.bigint);
                    write!(rust, "; match {program}.match_subject::<{jit}>({subject}.as_bytes(), {offset})? {{ None => {none}, Some(_matched) => {{ let _found = _matched.captures(); let _captures = {captures}; {some} }} }} }}").unwrap();
                }
            } else if representation.owned_binary {
                write!(
                    rust,
                    "; {program}.is_match::<{jit}>({subject}.as_bytes())? }}"
                )
                .unwrap();
            } else {
                write!(rust, "; {program}.is_match::<{jit}>({subject})? }}").unwrap();
            }
            place_rest(rust, start, expr, representation);
        }
        ExprKind::RegexReplace {
            arguments,
            callback,
            global,
        } => {
            let [regex, subject, replacement] = arguments.as_ref();
            rust.push_str("{ let _regex = ");
            expression(regex, indices, rust, line, mappings, representation);
            rust.push_str("; let _subject = ");
            expression(subject, indices, rust, line, mappings, representation);
            rust.push_str("; let _replacement = ");
            expression(replacement, indices, rust, line, mappings, representation);
            let start = rust.len();
            if let Some((arity, body)) = callback {
                let defer_conversion = !body.ty.is_binary();
                write!(rust, "; _regex.replace_with::<_, {defer_conversion}>(_subject, {global}, {arity}, |_regex_input, _regex_captures| Ok(").unwrap();
                expression(body, indices, rust, line, mappings, representation);
                let append = iodata::append_element(body.ty, representation);
                write!(rust, "), |_iodata, _source| {{ {append}; Ok(()) }})? }}").unwrap();
            } else {
                write!(
                    rust,
                    "; _regex.replace(_subject, _replacement, {global})? }}"
                )
                .unwrap();
            }
            place_rest(rust, start, expr, representation);
        }
        ExprKind::RegexNames(regex) => {
            rust.push_str("List::from_values(regex_runtime::RegexProgram::names(&(");
            expression(regex, indices, rust, line, mappings, representation);
            rust.push_str("))?.map(|name| Binary::Owned(name.into())))");
        }
        ExprKind::RegexProgramLoaded(regex) => {
            rust.push_str("if regex_runtime::RegexProgram::is_loaded(&(");
            expression(regex, indices, rust, line, mappings, representation);
            rust.push_str(")) { \"true\" } else { \"false\" }");
        }
        ExprKind::RegexJit(regex, result) => {
            rust.push_str("{ let mut _program = ");
            expression(regex, indices, rust, line, mappings, representation);
            if let Some(result) = result {
                let ok = representation.shapes.convert(
                    "crate::ExnShared::new((\"ok\", crate::ExnShared::new((_program,))))",
                    result.success,
                    expr.ty,
                );
                let error = representation.shapes.convert(
                    "crate::ExnShared::new((\"error\", Binary::from_buffer(_reason)))",
                    result.failure,
                    expr.ty,
                );
                write!(rust, "; match _program.jit() {{ Ok(()) => {ok}, Err(_error) => {{ let _reason = match _error {{ RuntimeError::ExplicitRuntime(bytes) => bytes, other => other.to_string().into_bytes() }}; {error} }} }} }}").unwrap();
            } else {
                let place = place_error(expr, representation).unwrap_or_default();
                write!(
                    rust,
                    "; _program.jit(){place}?; crate::ExnShared::new((_program,)) }}"
                )
                .unwrap();
            }
        }
        ExprKind::RegexProgramImport(regex) => {
            rust.push_str("regex_runtime::RegexProgram::import_exported(");
            expression(regex, indices, rust, line, mappings, representation);
            rust.push(')');
        }
        ExprKind::RegexRawRun { .. } => {
            regex_raw::run(expr, indices, rust, line, mappings, representation)
        }
        ExprKind::RegexEscape(value) => {
            rust.push_str("regex_escape(");
            expression(value, indices, rust, line, mappings, representation);
            rust.push(')');
        }
        ExprKind::RegexReplacement => {
            rust.push_str("_replacement");
            if needs_clone(expr.ty, representation) {
                rust.push_str(".clone()");
            }
        }
        ExprKind::RegexReplacementCapture(index) => {
            write!(
                rust,
                "regex_runtime::replacement_capture(_regex_input, _regex_captures, {index})"
            )
            .unwrap();
        }
        ExprKind::Bitstring { bytes, bits } => {
            write!(rust, "Bitstring::literal(&{bytes:?}, {bits})").unwrap();
        }
        ExprKind::BitBuild(_) => {
            bit_build::build(expr, indices, rust, line, mappings, representation)
        }
        ExprKind::FloatScientific(value) => {
            rust.push_str("{ let _float = ");
            expression(value, indices, rust, line, mappings, representation);
            rust.push_str("; format_float_scientific(f64::from_bits(_float.0)) }");
        }
        ExprKind::RegexVersion { elixir } => {
            if *elixir {
                rust.push_str(r#"crate::ExnShared::new((Binary::from_buffer(regex_runtime::regex_version()?), if cfg!(target_endian = "little") { "little" } else { "big" }))"#);
            } else {
                rust.push_str("Binary::from_buffer(regex_runtime::regex_version()?)");
            }
        }
        ExprKind::PortableTermHash { term, range } => {
            rust.push_str("{ let _hash_term = ");
            expression(term, indices, rust, line, mappings, representation);
            rust.push_str("; ");
            if let Some(range) = range {
                rust.push_str("let _hash_range = ");
                expression(range, indices, rust, line, mappings, representation);
                rust.push_str("; ");
            }
            rust.push_str(&portable_term_hash::result(
                term,
                range.as_deref(),
                representation,
            ));
            rust.push_str(" }");
        }
        ExprKind::RegistryLockIdentity(key) => {
            rust.push_str("{ let key = ");
            expression(key, indices, rust, line, mappings, representation);
            let encoded = map_keys::identity("&key", key.ty, representation);
            write!(rust, "; Binary::from_buffer({encoded}.0) }}").unwrap();
        }
        ExprKind::SystemInfo(call) => {
            rust.push_str("{ ");
            if let Some(item) = &call.item {
                rust.push_str("let _system_info_item = ");
                expression(item, indices, rust, line, mappings, representation);
                rust.push_str("; ");
            }
            rust.push_str(&system_info::information(call, expr.ty, representation));
            rust.push_str(" }");
        }
        ExprKind::WorkingDirectory(call) => {
            rust.push_str(&system_info::working_directory(
                call,
                expr.ty,
                representation,
            ));
        }
        ExprKind::HomeDirectory { query, found } => {
            rust.push_str(&system_info::home_directory(
                *query,
                *found,
                expr.ty,
                representation,
            ));
        }
        ExprKind::ReadFile {
            path,
            options,
            ok,
            error,
        } => {
            rust.push_str("{ let _path = ");
            expression(path, indices, rust, line, mappings, representation);
            if let Some(options) = options {
                rust.push_str("; let _options = ");
                expression(options, indices, rust, line, mappings, representation);
            }
            let success = representation.shapes.convert(
                r#"crate::ExnShared::new(("ok", binary))"#,
                *ok,
                expr.ty,
            );
            let failure = representation.shapes.convert(
                r#"crate::ExnShared::new(("error", reason))"#,
                *error,
                expr.ty,
            );
            write!(
                rust,
                "; match read_local_file(_path.as_bytes()) {{ Ok(binary) => {success}, Err(reason) => {failure} }} }}"
            )
            .unwrap();
        }
        ExprKind::StdioIsTerminal(stream) => {
            write!(
                rust,
                "if std::io::IsTerminal::is_terminal(&std::io::{stream}()) {{ \"true\" }} else {{ \"false\" }}"
            )
            .unwrap();
        }
        ExprKind::StandardInput {
            prompt,
            count,
            error,
            translation_error,
            asynchronous,
        } => {
            rust.push_str("{ let _prompt = ");
            expression(prompt, indices, rust, line, mappings, representation);
            let mode = if let Some(count) = count {
                rust.push_str("; let _count = ");
                expression(count, indices, rust, line, mappings, representation);
                let count = if representation.bigint {
                    "match _count { Integer::Small(value) => usize::try_from(value).unwrap_or(usize::MAX), Integer::Big(value) => usize::try_from(value.as_ref()).unwrap_or(usize::MAX) }"
                } else {
                    "usize::try_from(_count).unwrap_or(usize::MAX)"
                };
                format!("standard_input::StandardInputRead::Characters({count})")
            } else {
                "standard_input::StandardInputRead::Line".to_owned()
            };
            let shapes = representation.shapes;
            let data = shapes.convert("Binary::from_buffer(bytes)", Type::Binary, expr.ty);
            let eof = shapes.convert("\"eof\"", Type::ATOM, expr.ty);
            let failure = shapes.convert(
                r#"crate::ExnShared::new(("error", "terminated"))"#,
                *error,
                expr.ty,
            );
            let encoding = if translation_error.is_some() {
                "standard_input::StandardInputEncoding::Latin1"
            } else {
                "standard_input::StandardInputEncoding::Unicode"
            };
            let no_translation = translation_error.map_or_else(
                || "unreachable!(\"Unicode input can represent every decoded character\")".into(),
                |ty| shapes.convert(r#"crate::ExnShared::new(("error", crate::ExnShared::new(("no_translation", "unicode", "latin1"))))"#, ty, expr.ty),
            );
            let call = if *asynchronous {
                format!(
                    "standard_input::read_actor_input(_prompt.as_bytes().to_vec(), {mode}, {encoding}).await"
                )
            } else {
                format!(
                    "standard_input::read_standard_input(_prompt.as_bytes(), {mode}, {encoding})"
                )
            };
            write!(rust, "; match {call} {{ Ok(Some(bytes)) => {data}, Ok(None) => {eof}, Err(standard_input::StandardInputError::Terminated) => {failure}, Err(standard_input::StandardInputError::NoTranslation) => {no_translation} }} }}").unwrap();
        }
        ExprKind::OsEnvironmentList(pairs) => {
            let function = if *pairs {
                "os_environment_pairs"
            } else {
                "os_environment_assignments"
            };
            let point = if representation.bigint {
                "Integer::Small(i64::from(point))"
            } else {
                "i64::from(point)"
            };
            write!(rust, "{function}(|point| {point})").unwrap();
        }
        ExprKind::FilesystemMutation {
            operation,
            path,
            error,
        } => {
            rust.push_str("{ let _path = ");
            expression(path, indices, rust, line, mappings, representation);
            let success = representation
                .shapes
                .convert(r#""ok""#, Type::ATOM, expr.ty);
            let failure = representation.shapes.convert(
                r#"crate::ExnShared::new(("error", reason))"#,
                *error,
                expr.ty,
            );
            write!(
                rust,
                "; match {} {{ Ok(()) => {success}, Err(reason) => {failure} }} }}",
                operation.runtime_call()
            )
            .unwrap();
        }
        ExprKind::WriteBinaryFile { operands, error } => {
            rust.push_str("{ ");
            for (name, operand) in ["_path", "_bytes", "_write_modes", "_public"]
                .iter()
                .zip(operands.iter())
            {
                write!(rust, "let {name} = ").unwrap();
                expression(operand, indices, rust, line, mappings, representation);
                rust.push_str("; ");
            }
            let call = references::variants(
                "&_write_modes",
                operands[2].ty,
                "_modes",
                representation.shapes,
                |modes, ty| {
                    let values = match representation.shapes.list_element(ty) {
                        Some(None) => "std::iter::empty()".to_string(),
                        _ => format!("({modes}).iter().copied()"),
                    };
                    format!(
                        "write_local_file(_path.as_bytes(), _bytes.as_bytes(), {values}, _public == \"true\")"
                    )
                },
            );
            let success = representation
                .shapes
                .convert(r#""ok""#, Type::ATOM, expr.ty);
            let failure = representation.shapes.convert(
                r#"crate::ExnShared::new(("error", reason))"#,
                *error,
                expr.ty,
            );
            write!(
                rust,
                "match {call} {{ Ok(()) => {success}, Err(reason) => {failure} }} }}"
            )
            .unwrap();
        }
        ExprKind::CopyFile {
            paths,
            limit,
            ok,
            error,
        } => {
            rust.push_str("{ let _source = ");
            expression(&paths[0], indices, rust, line, mappings, representation);
            rust.push_str("; let _destination = ");
            expression(&paths[1], indices, rust, line, mappings, representation);
            let limit = if let Some(limit) = limit {
                rust.push_str("; let _length = ");
                expression(limit, indices, rust, line, mappings, representation);
                references::variants(
                    "&_length",
                    limit.ty,
                    "_length_value",
                    representation.shapes,
                    |value, ty| match ty {
                        Type::Atom(_) => "Some(u64::MAX)".to_owned(),
                        Type::Integer if representation.bigint => format!(
                            "match {value} {{
                                Integer::Small(value) => u64::try_from(*value).ok(),
                                Integer::Big(value) if value.as_ref() >= &IBig::from(0) =>
                                    Some(u64::try_from(value.as_ref()).unwrap_or(u64::MAX)),
                                _ => None,
                            }}"
                        ),
                        Type::Integer => format!("u64::try_from(*({value})).ok()"),
                        _ => "None".to_owned(),
                    },
                )
            } else {
                "Some(u64::MAX)".to_owned()
            };
            let count = if representation.bigint {
                "Integer::Small(bytes)"
            } else {
                "bytes"
            };
            let success = representation.shapes.convert(
                &format!(r#"crate::ExnShared::new(("ok", {count}))"#),
                *ok,
                expr.ty,
            );
            let failure = representation.shapes.convert(
                r#"crate::ExnShared::new(("error", reason))"#,
                *error,
                expr.ty,
            );
            write!(
                rust,
                "; match copy_local_file(_source.as_bytes(), _destination.as_bytes(), {limit}) {{ Ok(bytes) => {success}, Err(reason) => {failure} }} }}"
            )
            .unwrap();
        }
        ExprKind::FileInfo(call) => {
            let [path, mode, follow] = call.operands.as_ref();
            rust.push_str("{ let _path = ");
            expression(path, indices, rust, line, mappings, representation);
            rust.push_str("; let _mode = ");
            expression(mode, indices, rust, line, mappings, representation);
            rust.push_str("; let _follow = ");
            expression(follow, indices, rust, line, mappings, representation);
            let outcome = file_info::outcome(call, expr.ty, representation);
            write!(rust, "; {outcome} }}").unwrap();
        }
        ExprKind::FileTypeInfo {
            follow,
            path,
            options,
            ok,
            error,
        } => {
            rust.push_str("{ let _path = ");
            expression(path, indices, rust, line, mappings, representation);
            if let Some(options) = options {
                rust.push_str("; let _options = ");
                expression(options, indices, rust, line, mappings, representation);
            }
            let success = representation.shapes.convert(
                r#"crate::ExnShared::new(("ok", kind))"#,
                *ok,
                expr.ty,
            );
            let failure = representation.shapes.convert(
                r#"crate::ExnShared::new(("error", reason))"#,
                *error,
                expr.ty,
            );
            write!(
                rust,
                "; match local_file_type(_path.as_bytes(), {follow}) {{ Ok(kind) => {success}, Err(reason) => {failure} }} }}"
            )
            .unwrap();
        }
        ExprKind::ReadFileLink { path, ok, error } => {
            rust.push_str("{ let _path = ");
            expression(path, indices, rust, line, mappings, representation);
            let point = if representation.bigint {
                "Integer::Small(i64::from(point))"
            } else {
                "i64::from(point)"
            };
            let success = representation.shapes.convert(
                r#"crate::ExnShared::new(("ok", target))"#,
                *ok,
                expr.ty,
            );
            let failure = representation.shapes.convert(
                r#"crate::ExnShared::new(("error", reason))"#,
                *error,
                expr.ty,
            );
            write!(
                rust,
                "; match read_local_link(_path.as_bytes(), |point| {point}) {{ Ok(target) => {success}, Err(reason) => {failure} }} }}"
            )
            .unwrap();
        }
        ExprKind::WildcardFiles(call) => {
            rust.push_str("{ let _pattern = ");
            expression(
                &call.arguments[0],
                indices,
                rust,
                line,
                mappings,
                representation,
            );
            rust.push_str("; let _selector = ");
            expression(
                &call.arguments[1],
                indices,
                rust,
                line,
                mappings,
                representation,
            );
            write!(
                rust,
                "; {} }}",
                wildcard::result(call, expr.ty, representation)
            )
            .unwrap();
        }
        ExprKind::SafeRelativePath { paths, charlist } => {
            rust.push_str("{ let _path = ");
            expression(&paths[0], indices, rust, line, mappings, representation);
            rust.push_str("; let _cwd = ");
            expression(&paths[1], indices, rust, line, mappings, representation);
            let path = filelib_name::argument("&_path", paths[0].ty, representation);
            let cwd = filelib_name::argument("&_cwd", paths[1].ty, representation);
            let point = if representation.bigint {
                "Integer::Small(i64::from(point))"
            } else {
                "i64::from(point)"
            };
            let characters = representation.shapes.convert(
                &format!("List::from_values(points.into_iter().map(|point| {point}))"),
                *charlist,
                expr.ty,
            );
            let binary = representation
                .shapes
                .convert("bytes", Type::Binary, expr.ty);
            let unsafe_path = representation
                .shapes
                .convert(r#""unsafe""#, Type::ATOM, expr.ty);
            write!(
                rust,
                "; match safe_relative_path({path}, {cwd})? {{
                    Some(FilelibName::Characters(points)) => {characters},
                    Some(FilelibName::Binary(bytes)) => {binary},
                    None => {unsafe_path},
                }} }}"
            )
            .unwrap();
        }
        ExprKind::FilesystemPairOperation {
            paths,
            operation,
            error,
        } => {
            rust.push_str("{ let _existing = ");
            expression(&paths[0], indices, rust, line, mappings, representation);
            rust.push_str("; let _new = ");
            expression(&paths[1], indices, rust, line, mappings, representation);
            let success = representation
                .shapes
                .convert(r#""ok""#, Type::ATOM, expr.ty);
            let failure = representation.shapes.convert(
                r#"crate::ExnShared::new(("error", reason))"#,
                *error,
                expr.ty,
            );
            write!(
                rust,
                "; match {} {{ Ok(()) => {success}, Err(reason) => {failure} }} }}",
                operation.runtime_call()
            )
            .unwrap();
        }
        ExprKind::ListDirectory { path, ok, error } => {
            rust.push_str("{ let _path = ");
            expression(path, indices, rust, line, mappings, representation);
            let point = if representation.bigint {
                "Integer::Small(i64::from(point))"
            } else {
                "i64::from(point)"
            };
            let success = representation.shapes.convert(
                r#"crate::ExnShared::new(("ok", names))"#,
                *ok,
                expr.ty,
            );
            let failure = representation.shapes.convert(
                r#"crate::ExnShared::new(("error", reason))"#,
                *error,
                expr.ty,
            );
            write!(
                rust,
                "; match list_local_directory(_path.as_bytes(), |point| {point}) {{ Ok(names) => {success}, Err(reason) => {failure} }} }}"
            )
            .unwrap();
        }
        ExprKind::LocalNodes(selector) => {
            rust.push_str("{ let _node_selector = ");
            expression(selector, indices, rust, line, mappings, representation);
            rust.push_str("; ");
            rust.push_str(&local_nodes::list(selector, representation));
            rust.push_str(" }");
        }
        ExprKind::Iodata { value, operation } => {
            rust.push_str("{ let _source = ");
            expression(value, indices, rust, line, mappings, representation);
            rust.push_str("; ");
            let body = iodata::result(value.ty, *operation, representation);
            rust.push_str(&located_body(expr, &["_source"], body, representation));
            rust.push_str(" }");
        }
        ExprKind::UniqueInteger(options) => {
            rust.push_str("{ ");
            if let Some(options) = options {
                rust.push_str("let _modifiers = ");
                expression(options, indices, rust, line, mappings, representation);
                let flags = unique_integer::options(options.ty, representation);
                write!(
                    rust,
                    "; let (_positive, _monotonic): (bool, bool) = {flags}; "
                )
                .unwrap();
            } else {
                rust.push_str("let (_positive, _monotonic) = (false, false); ");
            }
            if representation.bigint {
                rust.push_str("Integer::Small(unique_integer(_positive, _monotonic)?) }");
            } else {
                rust.push_str("unique_integer(_positive, _monotonic)? }");
            }
        }
        ExprKind::ClockTime {
            clock,
            unit,
            operands,
            origin,
        } => {
            let native = match clock {
                Clock::Monotonic => "exn_monotonic_native()",
                Clock::System => "exn_system_native()",
                Clock::Offset => "exn_time_offset_native()",
                Clock::OperatingSystem => "exn_os_native()",
            };
            match unit {
                None | Some(UnitSource::Parts(NATIVE_TIME_PARTS)) if representation.bigint => {
                    write!(rust, "Integer::Small({native})").unwrap();
                }
                None | Some(UnitSource::Parts(NATIVE_TIME_PARTS)) => rust.push_str(native),
                Some(UnitSource::Parts(parts)) => {
                    let units = format!("({native}, {NATIVE_TIME_PARTS}, {parts})");
                    if representation.bigint {
                        write!(
                            rust,
                            "Integer::normalize(ibig::IBig::from(exn_convert_time{units}))"
                        )
                        .unwrap();
                    } else {
                        // Analysis selects bigints for a unit finer than
                        // the native one, so a coarser result fits.
                        write!(rust, "exn_coarser_time{units}").unwrap();
                    }
                }
                Some(UnitSource::Operand(index)) => {
                    // Analysis selects bigints for a unit known only at run
                    // time.
                    rust.push_str("{ let _unit = ");
                    expression(
                        &operands[*index],
                        indices,
                        rust,
                        line,
                        mappings,
                        representation,
                    );
                    let parts = time_argument_lookup(
                        "_unit",
                        operands[*index].ty,
                        representation.shapes,
                        true,
                    );
                    let error = sourced_error(
                        format!(
                            "RuntimeError::BifArgument({:?})",
                            "  * 1st argument: invalid time unit\n"
                        ),
                        origin.as_ref(),
                        &expr.span,
                        representation,
                    );
                    let parts = layout::before_else(parts);
                    write!(
                        rust,
                        "; let Some(_parts) = {parts} else {{ return Err({error}) }}; exn_convert_time_units(&Integer::Small({native}), &Integer::Small({NATIVE_TIME_PARTS}), &_parts) }}"
                    )
                    .unwrap();
                }
            }
        }
        ExprKind::DeprecatedTimeUnit { unit, caller } => {
            let (atom, parts) = unit.atom_and_parts();
            let index = *unit as u8;
            let value = if representation.bigint {
                format!("Integer::Small({parts})")
            } else {
                format!("{parts}i64")
            };
            write!(
                rust,
                "{{ exn_deprecated_time_unit_warning({atom:?}, {index}, "
            )
            .unwrap();
            expression(caller, indices, rust, line, mappings, representation);
            write!(rust, "); {value} }}").unwrap();
        }
        ExprKind::ConvertTimeUnit {
            operands,
            from,
            to,
            origin,
        } => {
            rust.push_str("{ let _time = ");
            expression(&operands[0], indices, rust, line, mappings, representation);
            let mut parts = Vec::new();
            for (name, unit) in [("_from", from), ("_to", to)] {
                match unit {
                    UnitSource::Parts(value) => {
                        parts.push(format!("Some(Integer::Small({value}))"));
                    }
                    UnitSource::Operand(index) => {
                        write!(rust, "; let {name}_unit = ").unwrap();
                        expression(
                            &operands[*index],
                            indices,
                            rust,
                            line,
                            mappings,
                            representation,
                        );
                        parts.push(time_argument_lookup(
                            &format!("{name}_unit"),
                            operands[*index].ty,
                            representation.shapes,
                            true,
                        ));
                    }
                }
            }
            if let (UnitSource::Parts(from), UnitSource::Parts(to)) = (from, to)
                && operands[0].ty.is_integer()
            {
                if representation.bigint {
                    write!(rust, "; exn_convert_time_integer(&_time, {from}, {to}) }}").unwrap();
                } else {
                    // Analysis selects bigints when converting to a finer
                    // unit.
                    write!(rust, "; exn_coarser_time(_time, {from}, {to}) }}").unwrap();
                }
            } else {
                // Arguments keep their evaluated layouts until validation, so
                // a single report can name every invalid argument.
                let error = |details: &str| {
                    sourced_error(
                        format!("RuntimeError::BifArgument({details:?})"),
                        origin.as_ref(),
                        &expr.span,
                        representation,
                    )
                };
                let time =
                    time_argument_lookup("_time", operands[0].ty, representation.shapes, false);
                write!(
                    rust,
                    "; match ({time}, {}, {}) {{ (Some(_time), Some(_from), Some(_to)) => exn_convert_time_units(&_time, &_from, &_to), ",
                    parts[0], parts[1]
                )
                .unwrap();
                let messages = [
                    "  * 1st argument: not an integer\n",
                    "  * 2nd argument: invalid time unit\n",
                    "  * 3rd argument: invalid time unit\n",
                ];
                for invalid in 1..8 {
                    let patterns = std::array::from_fn::<_, 3, _>(|index| {
                        if invalid & (1 << index) == 0 {
                            "Some(_)"
                        } else {
                            "None"
                        }
                    });
                    let details: String = messages
                        .iter()
                        .enumerate()
                        .filter_map(|(index, &message)| {
                            (invalid & (1 << index) != 0).then_some(message)
                        })
                        .collect();
                    write!(
                        rust,
                        "({}) => return Err({}), ",
                        patterns.join(", "),
                        error(&details)
                    )
                    .unwrap();
                }
                rust.push_str("} }");
            }
        }
        ExprKind::OsGetenv {
            name,
            default,
            value,
        } => {
            rust.push_str("{ let _name = ");
            expression(name, indices, rust, line, mappings, representation);
            let (point, codepoint) = if representation.bigint {
                (
                    "match point { Integer::Small(point) => u32::try_from(*point).ok(), _ => None }",
                    "|point| Integer::Small(i64::from(point))",
                )
            } else {
                ("u32::try_from(*point).ok()", "|point| i64::from(point)")
            };
            let found = representation.shapes.convert("_value", *value, expr.ty);
            let missing = if let Some(default) = default {
                rust.push_str("; let _default = ");
                expression(default, indices, rust, line, mappings, representation);
                representation
                    .shapes
                    .convert("_default", default.ty, expr.ty)
            } else {
                representation
                    .shapes
                    .convert("\"false\"", Type::ATOM, expr.ty)
            };
            write!(
                rust,
                "; match os_getenv(_name.iter().map(|point| {point}), {codepoint})? {{ Some(_value) => {found}, None => {missing} }} }}"
            )
            .unwrap();
        }
        ExprKind::FindExecutable {
            name,
            path,
            characters,
        } => {
            rust.push_str("{ let _name = ");
            expression(name, indices, rust, line, mappings, representation);
            let make = if representation.bigint {
                "|point| Integer::Small(i64::from(u32::from(point)))"
            } else {
                "|point| i64::from(u32::from(point))"
            };
            let search = if let Some(path) = path {
                rust.push_str("; let _path = ");
                expression(path, indices, rust, line, mappings, representation);
                let points = system_info::charlist_points("_path", path.ty, representation);
                format!("Some({points})")
            } else {
                "None".into()
            };
            let name = system_info::charlist_points("_name", name.ty, representation);
            let found = representation
                .shapes
                .convert("_value", *characters, expr.ty);
            let missing = representation
                .shapes
                .convert("\"false\"", Type::ATOM, expr.ty);
            write!(
                rust,
                "; match os_find_executable(({name}).into_iter(), {search}, {make}) {{ Some(_value) => {found}, None => {missing} }} }}"
            )
            .unwrap();
        }
        ExprKind::SystemEnv {
            op,
            name,
            default,
            found,
        } => {
            rust.push_str("{ let _name = ");
            expression(name, indices, rust, line, mappings, representation);
            // Arguments are evaluated before the lookup, as on BEAM.
            let missing = if let Some(default) = default {
                rust.push_str("; let _default = ");
                expression(default, indices, rust, line, mappings, representation);
                representation
                    .shapes
                    .convert("_default", default.ty, expr.ty)
            } else {
                let atom = if *op == SystemEnvOp::Fetch {
                    "error"
                } else {
                    "nil"
                };
                representation
                    .shapes
                    .convert(&format!("{atom:?}"), Type::ATOM, expr.ty)
            };
            let value = if *op == SystemEnvOp::Fetch {
                "crate::ExnShared::new((\"ok\", _value))"
            } else {
                "_value"
            };
            let present = representation.shapes.convert(value, *found, expr.ty);
            write!(
                rust,
                "; match system_getenv(&_name)? {{ Some(_value) => {present}, None => {missing} }} }}"
            )
            .unwrap();
        }
        ExprKind::StringToCharlist(value) => {
            rust.push_str("binary_to_charlist(");
            expression(value, indices, rust, line, mappings, representation);
            rust.push_str(if representation.bigint {
                ", |point| Integer::Small(i64::from(point as u32)))?"
            } else {
                ", |point| i64::from(point as u32))?"
            });
        }
        ExprKind::AtomSpelling(mode, value) => {
            let function = match mode {
                AtomSpelling::Literal => "inspect_atom",
                AtomSpelling::Key => "atom_key",
                AtomSpelling::RemoteCall => "atom_function_name",
            };
            let key = *mode == AtomSpelling::Key;
            let binding = if key { "mut _spelling" } else { "_spelling" };
            write!(rust, "{{ let {binding} = {function}(").unwrap();
            expression(value, indices, rust, line, mappings, representation);
            rust.push_str("); ");
            if key {
                rust.push_str("_spelling.push(':'); ");
            }
            rust.push_str("Binary::from_buffer(_spelling.into_bytes()) }");
        }
        ExprKind::MfaText {
            module,
            function,
            suffix,
        } => {
            rust.push_str("Binary::from_buffer(format_mfa_text(");
            expression(module, indices, rust, line, mappings, representation);
            rust.push_str(", ");
            expression(function, indices, rust, line, mappings, representation);
            rust.push_str(", (");
            expression(suffix, indices, rust, line, mappings, representation);
            rust.push_str(").as_bytes()))");
        }
        ExprKind::StringChars(value) => {
            rust.push_str("{ let _item = ");
            expression(value, indices, rust, line, mappings, representation);
            let formatted = string_chars("_item", value.ty, representation);
            write!(rust, "; {formatted} }}").unwrap();
        }
        ExprKind::AtomToBinary {
            function,
            value,
            actor_arguments,
        } => {
            rust.push_str("{ let _value = ");
            expression(value, indices, rust, line, mappings, representation);
            if !value.ty.is_atom() {
                let atom = if representation
                    .shapes
                    .alternatives(&value.ty)
                    .iter()
                    .any(|member| member.is_atom())
                {
                    let borrowed = representation.project_operand("&_value", value.ty, Type::ATOM);
                    format!("({borrowed}).copied()")
                } else {
                    "None::<&str>".into()
                };
                let error = bif_error(
                    expr,
                    function,
                    "NonAtomArgument",
                    *actor_arguments,
                    |_| "_value.clone()".into(),
                    representation,
                );
                write!(rust, "; let _value = ({atom}).ok_or_else(|| {error})?").unwrap();
            }
            rust.push_str(if representation.owned_binary {
                "; Binary::Literal(_value.as_bytes()) }"
            } else {
                "; _value.as_bytes() }"
            });
        }
        ExprKind::FloatParse { value, parsed } => {
            rust.push_str("{ let _source = ");
            expression(value, indices, rust, line, mappings, representation);
            let hit = representation.shapes.convert("crate::ExnShared::new((_parsed, _source.byte_slice(_end, _source.byte_length() - _end)))", *parsed, expr.ty);
            let missing = representation
                .shapes
                .convert("\"error\"", Type::ATOM, expr.ty);
            write!(rust, "; match parse_float(_source.as_bytes()) {{ Some((_parsed, _end)) => {hit}, None => {missing} }} }}").unwrap();
        }
        ExprKind::RoundFloat(value) => {
            if let (Repr::Shape(id), Some(Shape::Union(members))) =
                representation.shapes.layout(value.ty)
            {
                rust.push_str("match ");
                expression(value, indices, rust, line, mappings, representation);
                rust.push_str(" { ");
                for (index, ty) in members.iter().enumerate() {
                    let rounded = if ty.is_float() {
                        "round_float(number)"
                    } else {
                        "number"
                    };
                    write!(rust, "Shape{id}::V{index}(number) => {rounded}, ").unwrap();
                }
                rust.push('}');
            } else {
                rust.push_str("round_float(");
                expression(value, indices, rust, line, mappings, representation);
                rust.push(')');
            }
        }
        ExprKind::RecursiveMapReturn { value, field } => {
            rust.push_str("{ let _recursive_result = ");
            expression(value, indices, rust, line, mappings, representation);
            rust.push_str("; crate::ExnShared::new((");
            let Some(Shape::Tuple(fields)) = representation.shapes.get(expr.ty) else {
                unreachable!("recursive map result retains its tuple layout");
            };
            for (index, &ty) in fields.iter().enumerate() {
                if index == *field {
                    let name = representation.rust_type(ty);
                    write!(rust, "{name}(_recursive_result.{index}.clone()), ").unwrap();
                } else {
                    write!(rust, "_recursive_result.{index}.clone(), ").unwrap();
                }
            }
            rust.push_str(")) }");
        }
        ExprKind::StringMatch(operation, subject, patterns) => {
            rust.push_str("{ let _subject = ");
            expression(subject, indices, rust, line, mappings, representation);
            rust.push_str("; let _patterns = ");
            expression(patterns, indices, rust, line, mappings, representation);
            if representation.owned_binary {
                rust.push_str("; let _subject = _subject.as_bytes()");
            }
            let matched = string_match(*operation, patterns.ty, representation);
            write!(
                rust,
                "; if {matched} {{ \"true\" }} else {{ \"false\" }} }}"
            )
            .unwrap();
        }
        ExprKind::ReplacePrefix {
            subject,
            prefix,
            replacement,
        } => {
            rust.push_str("replace_prefix(");
            for value in [subject, prefix, replacement] {
                expression(value, indices, rust, line, mappings, representation);
                rust.push_str(", ");
            }
            rust.push(')');
        }
        ExprKind::SplitWords(value) => {
            rust.push_str("split_words(&(");
            expression(value, indices, rust, line, mappings, representation);
            rust.push_str("))");
        }
        ExprKind::AtomWords(value) => {
            if representation.atom_table {
                rust.push_str("intern_atom_words((");
                expression(value, indices, rust, line, mappings, representation);
                rust.push_str(").as_bytes())?");
                return;
            }
            rust.push_str("{ let _words = ");
            expression(value, indices, rust, line, mappings, representation);
            rust.push_str("; match _words.as_bytes() { ");
            for input in &representation.atom_words[&expr.id] {
                write!(rust, "{input:?} => ").unwrap();
                match atom_words::atoms(input) {
                    Ok(words) => write!(rust, "List::from_array({words:?}), ").unwrap(),
                    Err(WordError::InvalidEncoding) => rust.push_str("return Err(RuntimeError::ComputedBifArgument(b\"  * 1st argument: invalid UTF8 encoding\\n\".to_vec())), "),
                    Err(WordError::LongAtom) => rust.push_str("return Err(RuntimeError::SystemLimit), "),
                }
            }
            rust.push_str("_ => return Err(RuntimeError::AtomWordInvariant), } }");
        }
        ExprKind::ListImproper(value) => {
            rust.push_str("{ let _list = ");
            expression(value, indices, rust, line, mappings, representation);
            let outcome = improper_test("_list", value.ty, representation.shapes);
            write!(rust, "; {outcome} }}").unwrap();
        }
        ExprKind::ListWrap { value, results } => {
            rust.push_str("{ let _wrap = ");
            expression(value, indices, rust, line, mappings, representation);
            rust.push_str("; ");
            if let (Repr::Shape(id), Some(Shape::Union(members))) =
                representation.shapes.layout(value.ty)
            {
                rust.push_str("match _wrap { ");
                for (index, (&input, &output)) in members.iter().zip(results).enumerate() {
                    let wrapped = list_wrap("_item", input, output, representation.shapes);
                    let converted = representation.shapes.convert(&wrapped, output, expr.ty);
                    write!(rust, "Shape{id}::V{index}(_item) => {converted}, ").unwrap();
                }
                rust.push('}');
            } else {
                rust.push_str(&list_wrap(
                    "_wrap",
                    value.ty,
                    expr.ty,
                    representation.shapes,
                ));
            }
            rust.push_str(" }");
        }
        ExprKind::RegexSplit {
            text,
            regex,
            options,
            regex_first,
        } => {
            let text = ("_text", text);
            let regex = ("_regex", regex);
            let arguments = if *regex_first {
                [regex, text]
            } else {
                [text, regex]
            };
            rust.push_str("{ ");
            for (local, argument) in arguments {
                write!(rust, "let {local} = ").unwrap();
                expression(argument, indices, rust, line, mappings, representation);
                rust.push_str("; ");
            }
            let captures = regex_capture_ranges(&options.on, "_regex");
            let captures = if matches!(options.on, RegexCapture::First) {
                "_found.capture_ranges().next().flatten()".to_owned()
            } else {
                format!("{captures}.flatten().collect::<Vec<_>>()")
            };
            let start = rust.len();
            write!(
                rust,
                "_regex.split(&_text, {:?}, {}, {}, |_found| Ok({captures}))? }}",
                options.parts, options.trim, options.include_captures,
            )
            .unwrap();
            place_rest(rust, start, expr, representation);
        }
        ExprKind::Filename(operation, arguments) => {
            use Filename::*;
            if let Component(part) = operation {
                path_chardata::emit_component(
                    *part,
                    arguments,
                    indices,
                    rust,
                    line,
                    mappings,
                    representation,
                );
                return;
            }
            if let PathChardata(operation) = operation {
                path_chardata::emit_call(
                    *operation,
                    arguments,
                    indices,
                    rust,
                    line,
                    mappings,
                    representation,
                );
                return;
            }
            if let JoinMany(path) = operation {
                rust.push_str("{ let _parts = ");
                expression(&arguments[0], indices, rust, line, mappings, representation);
                let empty = representation.shapes.is_empty_list(arguments[0].ty);
                let parts = if empty {
                    "std::iter::empty::<&Binary>()"
                } else {
                    "_parts.iter()"
                };
                let function = if *path {
                    "Path.join/1"
                } else {
                    ":filename.join/1"
                };
                let error = builtin_function_clause(function);
                write!(
                    rust,
                    "; filename_join_many({parts}, {path}).ok_or_else(|| {error})? }}"
                )
                .unwrap();
                return;
            }
            let name = match operation {
                Type => "filename_type",
                Relative => "filename_relative",
                Join(false) => "filename_join",
                Join(true) => "path_join",
                Component(_) | JoinMany(_) | PathChardata(_) => {
                    unreachable!("handled filename call")
                }
                AbsoluteName { .. } => "filename_absolute",
            };
            write!(rust, "{name}(").unwrap();
            expression(&arguments[0], indices, rust, line, mappings, representation);
            match operation {
                Join(_) => {
                    rust.push_str(", ");
                    expression(&arguments[1], indices, rust, line, mappings, representation);
                }
                AbsoluteName { public } => {
                    rust.push_str(", ");
                    expression(&arguments[1], indices, rust, line, mappings, representation);
                    let function = if *public {
                        "Path.absname/2"
                    } else {
                        ":filename.absname/2"
                    };
                    let error = builtin_function_clause(function);
                    write!(rust, ", {public}).ok_or_else(|| {error})?").unwrap();
                    return;
                }
                _ => {}
            }
            rust.push(')');
        }
        ExprKind::SplitPattern {
            text,
            pattern,
            options,
            empty_pattern,
        } => {
            rust.push_str("{ let _text = ");
            expression(text, indices, rust, line, mappings, representation);
            rust.push_str("; let _pattern = ");
            expression(pattern, indices, rust, line, mappings, representation);
            rust.push_str("; ");
            let literal = match options {
                crate::analysis::StringSplitSettings::Static { parts, trim } => {
                    Some((*parts, *trim))
                }
                crate::analysis::StringSplitSettings::Keyword(options) => {
                    rust.push_str("let _keyword = ");
                    expression(options, indices, rust, line, mappings, representation);
                    let settings = split_keyword::options(options.ty, representation);
                    write!(rust, "; let _options: SplitKeywordOptions = {settings}; ").unwrap();
                    None
                }
            };
            let split = split_keyword::split(pattern.ty, *empty_pattern, literal, representation);
            write!(rust, "{split} }}").unwrap();
        }
        ExprKind::StringCase {
            value,
            transform,
            mode,
        } => {
            let uppercase = matches!(
                transform,
                StringCaseTransform::Upper | StringCaseTransform::OtpUpper
            );
            let capitalize = *transform == StringCaseTransform::Capitalize;
            if *mode == StringCaseMode::Ascii {
                if capitalize {
                    rust.push_str("ascii_capitalize(&(");
                    expression(value, indices, rust, line, mappings, representation);
                    rust.push_str("))");
                } else {
                    rust.push_str("ascii_case(&(");
                    expression(value, indices, rust, line, mappings, representation);
                    write!(rust, "), {uppercase})").unwrap();
                }
            } else {
                let turkic = *mode == StringCaseMode::Turkic;
                let table = match transform {
                    StringCaseTransform::Upper => "UPPERCASE",
                    StringCaseTransform::Lower | StringCaseTransform::Capitalize => "LOWERCASE",
                    StringCaseTransform::OtpUpper => "OTP_UPPER",
                    StringCaseTransform::OtpLower => "OTP_LOWER",
                    StringCaseTransform::OtpFold => "OTP_FOLD",
                };
                let greek = if *mode == StringCaseMode::Greek && !uppercase {
                    "Some(GreekCase { cased: CASED, ignorable: IGNORABLE })"
                } else {
                    "None"
                };
                if capitalize {
                    rust.push_str("binary_capitalize(&(");
                    expression(value, indices, rust, line, mappings, representation);
                    write!(rust, "), {turkic}, |tail, prefix| unicode_case::<false, {turkic}>(tail, {table}_SCALARS, {table}_EXPANSIONS, {greek}, prefix))?").unwrap();
                } else {
                    write!(rust, "unicode_case::<{uppercase}, {turkic}>(&(").unwrap();
                    expression(value, indices, rust, line, mappings, representation);
                    write!(
                        rust,
                        "), {table}_SCALARS, {table}_EXPANSIONS, {greek}, &[])"
                    )
                    .unwrap();
                }
            }
        }
        ExprKind::TrimWhitespace(operation, value) => {
            rust.push_str("trim_whitespace(&(");
            expression(value, indices, rust, line, mappings, representation);
            let leading = matches!(operation, TrimOp::Both | TrimOp::Leading);
            let trailing = matches!(operation, TrimOp::Both | TrimOp::Trailing);
            write!(rust, "), {leading}, {trailing})").unwrap();
        }
        ExprKind::TrimPattern(operation, text, pattern) => {
            rust.push_str("trim_pattern(");
            expression(text, indices, rust, line, mappings, representation);
            rust.push_str(", &(");
            expression(pattern, indices, rust, line, mappings, representation);
            let leading = matches!(operation, TrimOp::Both | TrimOp::Leading);
            let trailing = matches!(operation, TrimOp::Both | TrimOp::Trailing);
            let place = place_error(expr, representation).unwrap_or_default();
            write!(rust, "), {leading}, {trailing}){place}?").unwrap();
        }
        ExprKind::ChardataToBinary { value, mode } => {
            rust.push_str("chardata_to_binary(&(");
            expression(value, indices, rust, line, mappings, representation);
            let mode = match mode {
                ChardataMode::Io => "Io",
                ChardataMode::Binary => "Binary",
                ChardataMode::Charlist => "Charlist",
            };
            write!(rust, "), ChardataMode::{mode})?").unwrap();
        }
        ExprKind::Atom(atom) => write!(rust, "{atom:?}").unwrap(),
        ExprKind::Integer(value) if representation.bigint => {
            write!(rust, "Integer::Small({value}i64)").unwrap()
        }
        ExprKind::Integer(value) => write!(rust, "{value}i64").unwrap(),
        ExprKind::LargeInteger(decimal) => {
            assert!(representation.bigint, "large integer requires bigint");
            write!(rust, "Integer::from_decimal({decimal:?})?").unwrap();
        }
        ExprKind::Float(bits) => write!(rust, "Float({bits}u64)").unwrap(),
        ExprKind::Math(call, arguments) => {
            rust.push_str("{ ");
            let mut invalid = Vec::new();
            let mut numeric = Vec::new();
            for (index, argument) in arguments.iter().enumerate() {
                let name = format!("_math_argument{index}");
                write!(rust, "let {name} = ").unwrap();
                expression(argument, indices, rust, line, mappings, representation);
                rust.push_str("; ");
                let (bad, value) = math_argument(&name, argument.ty, representation);
                if let Some(bad) = bad {
                    invalid.push(format!("(u8::from({bad}) << {index})"));
                }
                numeric.push(value);
            }
            if !invalid.is_empty() {
                write!(rust, "let _bad_arguments = {}; ", invalid.join(" | ")).unwrap();
            }
            let numbers: Vec<_> = numeric
                .into_iter()
                .enumerate()
                .map(|(index, value)| {
                    let name = format!("_math_number{index}");
                    write!(rust, "let {name}: f64 = {value}; ").unwrap();
                    name
                })
                .collect();
            if call.function == "acosh" {
                // OTP rejects every input below one. Checking here keeps
                // that independent of what a library returns for them.
                rust.push_str("if _math_number0 < 1.0 { return Err(RuntimeError::Arithmetic); } ");
            }
            write!(
                rust,
                "Float(checked_float({})?.to_bits()) }}",
                math::call(*call, &numbers)
            )
            .unwrap();
        }
        ExprKind::IntegerUnary(operation, value) => {
            write!(rust, "integer_unary(Unary::{operation:?}, ").unwrap();
            expression(value, indices, rust, line, mappings, representation);
            rust.push_str(")?");
        }
        ExprKind::IntegerBinary(operation, left, right)
            if !left.ty.is_integer() || !right.ty.is_integer() =>
        {
            rust.push_str("{ let _left = ");
            case::operand(left, indices, rust, line, mappings, representation);
            rust.push_str("; let _right = ");
            case::operand(right, indices, rust, line, mappings, representation);
            let left = integer_operand("_left", left.ty, representation.shapes);
            let right = integer_operand("_right", right.ty, representation.shapes);
            if let (Some(left), Some(right)) = (left, right) {
                write!(
                    rust,
                    "; integer_binary(BinaryOp::{operation:?}, {left}, {right})? }}"
                )
                .unwrap();
            } else {
                rust.push_str("; return Err(RuntimeError::Arithmetic); }");
            }
        }
        ExprKind::IntegerBinary(operation, left, right)
            if representation.native_arithmetic
                && let Some(name) = actor_division_name(&expr.kind)
                && let Some(origin) = representation
                    .actor_frames
                    .get(&actor_frames::site(expr))
                    .copied() =>
        {
            write!(rust, "integer_binary_at(BinaryOp::{operation:?}, ").unwrap();
            expression(left, indices, rust, line, mappings, representation);
            rust.push_str(", ");
            expression(right, indices, rust, line, mappings, representation);
            let origin = source_frame(origin, &expr.span, representation);
            write!(
                rust,
                ", Some(&ArithmeticSite {{ name: {name:?}, origin: {origin} }}))?"
            )
            .unwrap();
        }
        ExprKind::IntegerBinary(operation, left, right)
            if representation
                .actor_failures
                .is_some_and(|failures| failures.arithmetic.is_some())
                && let Some(name) = actor_division_name(&expr.kind)
                && let Some(origin) = representation
                    .actor_frames
                    .get(&actor_frames::site(expr))
                    .copied() =>
        {
            rust.push_str("{ let _left = ");
            case::operand(left, indices, rust, line, mappings, representation);
            rust.push_str("; let _right = ");
            case::operand(right, indices, rust, line, mappings, representation);
            let zero = if representation.bigint {
                "matches!(&_right, Integer::Small(0))"
            } else {
                "_right == 0"
            };
            let error = sourced_error(
                format!(
                    "RuntimeError::ArithmeticCall({name:?}, Box::new(ArithmeticOperands([_left, _right])))"
                ),
                Some(origin),
                &expr.span,
                representation,
            );
            write!(rust, "; if {zero} {{ return Err({error}); }} integer_binary(BinaryOp::{operation:?}, _left, _right)? }}").unwrap();
        }
        ExprKind::IntegerBinary(operation, left, right) => {
            write!(rust, "integer_binary(BinaryOp::{operation:?}, ").unwrap();
            expression(left, indices, rust, line, mappings, representation);
            rust.push_str(", ");
            expression(right, indices, rust, line, mappings, representation);
            rust.push(')');
            if representation.locates_failures
                && actor_division_name(&expr.kind).is_some()
                && let Some(origin) = representation.actor_frames.get(&actor_frames::site(expr))
            {
                let error = located_error("error".into(), origin, &expr.span, representation);
                write!(rust, ".map_err(|error| {error})").unwrap();
            }
            rust.push('?');
        }
        ExprKind::FloatUnary(operation, value) => {
            let (prefix, suffix) = match operation {
                crate::int_checked::Unary::Plus => {
                    ("Float((f64::from_bits((", ").0) + 0.0).to_bits())")
                }
                crate::int_checked::Unary::Negate => ("Float((", ").0 ^ (1u64 << 63))"),
                crate::int_checked::Unary::Abs => ("Float((", ").0 & !(1u64 << 63))"),
                crate::int_checked::Unary::BitNot => {
                    unreachable!("bitwise NOT requires an integer")
                }
            };
            rust.push_str(prefix);
            expression(value, indices, rust, line, mappings, representation);
            rust.push_str(suffix);
        }
        ExprKind::FloatBinary(operation, left, right) => {
            rust.push_str("{ let _left = ");
            case::operand(left, indices, rust, line, mappings, representation);
            rust.push_str("; let _right = ");
            case::operand(right, indices, rust, line, mappings, representation);
            let site = actor_frames::site(expr);
            let float_multiply = representation.native_float_multiply.contains(&site);
            let float_operands = left.ty.is_float() && right.ty.is_float();
            let left = float_operand("_left", left.ty, representation.bigint);
            let right = float_operand("_right", right.ty, representation.bigint);
            let operator = operation.symbol();
            write!(rust, "; Float(checked_float(({left}) {operator} ({right}))").unwrap();
            if (!float_multiply || float_operands)
                && let Some(origin) = representation.actor_frames.get(&site)
            {
                let (parameter, cause) = if float_multiply {
                    (
                        "_",
                        "RuntimeError::FloatMultiply(Box::new([_left.0, _right.0]))",
                    )
                } else {
                    ("error", "error")
                };
                let error = located_error(cause.into(), origin, &expr.span, representation);
                write!(rust, ".map_err(|{parameter}| {error})").unwrap();
            }
            rust.push_str("?.to_bits()) }");
        }
        ExprKind::StrictFloat(operation, value) => {
            rust.push_str("{ let _float_input = ");
            expression(value, indices, rust, line, mappings, representation);
            let start = rust.len();
            let parsed = strict_float::parse(*operation, value.ty, representation);
            write!(rust, "; {parsed} }}").unwrap();
            place_rest(rust, start, expr, representation);
        }
        ExprKind::StringUtf8 {
            operation,
            arguments,
        } => {
            rust.push_str("{ ");
            for (name, argument) in ["_utf8_text", "_utf8_option", "_utf8_count"]
                .into_iter()
                .zip(arguments)
            {
                write!(rust, "let {name} = ").unwrap();
                expression(argument, indices, rust, line, mappings, representation);
                rust.push_str("; ");
            }
            let result = string_utf8::result(*operation, arguments, representation);
            write!(rust, "{result} }}").unwrap();
        }
        ExprKind::ListAtomParse { value, existing } => {
            rust.push_str("{ let _chars = ");
            expression(value, indices, rust, line, mappings, representation);
            let chars = charlist_values("_chars", value.ty, true, representation);
            write!(rust, "; parse_charlist_atom({chars}, {existing})? }}").unwrap();
        }
        ExprKind::BinaryAtom(call) => {
            rust.push_str("{ let _atom_input = ");
            expression(&call.value, indices, rust, line, mappings, representation);
            if let Some(encoding) = &call.encoding {
                rust.push_str("; let _atom_encoding = ");
                expression(encoding, indices, rust, line, mappings, representation);
            }
            let body = binary_atoms::parse(call, representation);
            let names = ["_atom_input", "_atom_encoding"];
            let body = located_body(expr, &names, body, representation);
            write!(rust, "; {body} }}").unwrap();
        }
        ExprKind::IntegerRadix {
            operation,
            value,
            radix,
        } => {
            let format = matches!(operation, RadixOp::Format | RadixOp::FormatChars);
            if let Some(error) =
                located_builtin(expr, "error", &["_input", "_radix"], representation)
            {
                rust.push_str("{ let _input = ");
                expression(value, indices, rust, line, mappings, representation);
                rust.push_str("; let _radix = ");
                if let Some(radix) = radix {
                    expression(radix, indices, rust, line, mappings, representation);
                } else if representation.bigint {
                    rust.push_str("Integer::Small(10)");
                } else {
                    rust.push_str("10i64");
                }
                let result = if format {
                    let shapes = representation.shapes;
                    let number = optional_integer("_number", value.ty, shapes);
                    let base = match radix {
                        Some(radix) => optional_integer("_base", radix.ty, shapes),
                        None => "Some(_base)".into(),
                    };
                    format!(
                        "let _number = _input.clone(); let _base = _radix.clone(); format_integer_arguments({number}, {base})"
                    )
                } else if *operation == RadixOp::ParseChars {
                    let bytes = charlist_values("_input", value.ty, false, representation);
                    format!(
                        "let _text: Option<Vec<u8>> = {bytes}; required_radix(_radix.clone()).and_then(|radix| parse_integer_digits(&_text.ok_or(RuntimeError::InvalidIntegerText)?, radix))"
                    )
                } else {
                    let bytes = |name: &str| {
                        if representation.owned_binary {
                            format!("{name}.as_bytes()")
                        } else {
                            format!("*{name}")
                        }
                    };
                    let text = if value.ty.is_binary() {
                        format!("Some({})", bytes("(&_input)"))
                    } else {
                        let pattern = representation
                            .shapes
                            .pattern_for("_binary", value.ty, Type::Binary)
                            .expect("analysis admits a binary alternative");
                        let text = bytes("_binary");
                        format!("match &_input {{ {pattern} => Some({text}), _ => None }}")
                    };
                    format!(
                        "let _text = {text}; parse_integer_optional_binary(_text, _radix.clone())"
                    )
                };
                write!(rust, "; {result}.map_err(|error| {error})? }}").unwrap();
                return;
            }
            if *operation == RadixOp::ParseChars {
                rust.push_str("{ let _chars = ");
                expression(value, indices, rust, line, mappings, representation);
                rust.push_str("; let _base = ");
                if let Some(radix) = radix {
                    expression(radix, indices, rust, line, mappings, representation);
                } else if representation.bigint {
                    rust.push_str("Integer::Small(10)");
                } else {
                    rust.push_str("10i64");
                }
                let bytes = charlist_values("_chars", value.ty, false, representation);
                write!(
                    rust,
                    "; let _radix = required_radix(_base)?; let _text: Option<Vec<u8>> = {bytes}"
                )
                .unwrap();
                rust.push_str("; parse_integer_digits(&_text.ok_or(RuntimeError::InvalidIntegerText)?, _radix)? }");
                return;
            }
            if format
                && (!value.ty.is_integer()
                    || radix.as_ref().is_some_and(|radix| !radix.ty.is_integer()))
            {
                rust.push_str("{ let _number = ");
                expression(value, indices, rust, line, mappings, representation);
                let number = optional_integer("_number", value.ty, representation.shapes);
                let base = if let Some(radix) = radix {
                    rust.push_str("; let _base = ");
                    expression(radix, indices, rust, line, mappings, representation);
                    optional_integer("_base", radix.ty, representation.shapes)
                } else if representation.bigint {
                    "Some(Integer::Small(10))".into()
                } else {
                    "Some(10i64)".into()
                };
                write!(rust, "; format_integer_arguments({number}, {base})? }}").unwrap();
                return;
            }
            if *operation == RadixOp::Parse && !value.ty.is_binary() {
                rust.push_str("{ let _input = ");
                expression(value, indices, rust, line, mappings, representation);
                rust.push_str("; let _base = ");
                if let Some(radix) = radix {
                    expression(radix, indices, rust, line, mappings, representation);
                } else if representation.bigint {
                    rust.push_str("Integer::Small(10)");
                } else {
                    rust.push_str("10i64");
                }
                let pattern = representation
                    .shapes
                    .pattern_for("_binary", value.ty, Type::Binary)
                    .expect("analysis admits a binary alternative");
                let text = if representation.owned_binary {
                    "_binary.as_bytes()"
                } else {
                    "*_binary"
                };
                write!(rust, "; let _text = match &_input {{ {pattern} => Some({text}), _ => None }}; parse_integer_optional_binary(_text, _base)? }}").unwrap();
                return;
            }
            let borrow = *operation == RadixOp::Parse && representation.owned_binary;
            match operation {
                RadixOp::Parse => rust.push_str("parse_integer("),
                RadixOp::Format | RadixOp::FormatChars => rust.push_str("format_integer("),
                RadixOp::ParseChars => unreachable!("charlists use byte collection"),
            }
            if borrow {
                rust.push('(');
            }
            expression(value, indices, rust, line, mappings, representation);
            if borrow {
                rust.push_str(").as_bytes()");
            }
            rust.push_str(", ");
            if let Some(radix) = radix {
                expression(radix, indices, rust, line, mappings, representation);
            } else if representation.bigint {
                rust.push_str("Integer::Small(10)");
            } else {
                rust.push_str("10i64");
            }
            rust.push_str(")?");
        }
        ExprKind::IntegerPrefix {
            value,
            radix,
            parsed,
        } => {
            rust.push_str("{ let _text = ");
            expression(value, indices, rust, line, mappings, representation);
            let mut start = rust.len();
            if let Some(radix) = radix {
                rust.push_str("; let _base = ");
                expression(radix, indices, rust, line, mappings, representation);
                start = rust.len();
                let base = optional_integer("_base.clone()", radix.ty, representation.shapes);
                let displayed = inspect_scalar("_base", radix.ty, representation.shapes);
                write!(
                    rust,
                    r#"; let _radix = match {base}.and_then(|value| required_radix(value).ok()) {{
                        Some(radix) => radix,
                        None => {{
                            let mut message = b"invalid base ".to_vec();
                            message.extend_from_slice(({displayed}).as_bytes());
                            return Err(RuntimeError::RaisedArgument(message));
                        }}
                    }}; "#
                )
                .unwrap();
            } else {
                rust.push_str("; let _radix = 10; ");
            }
            let fail = format!("return Err({})", builtin_function_clause("Integer.parse/2"));
            if !value.ty.is_binary() {
                let Some(pattern) =
                    representation
                        .shapes
                        .pattern_for("_binary", value.ty, Type::Binary)
                else {
                    write!(rust, "{fail}; }}").unwrap();
                    return;
                };
                write!(
                    rust,
                    "let _text = match _text {{ {pattern} => _binary, _ => {fail} }}; "
                )
                .unwrap();
            }
            let hit = representation.shapes.convert("crate::ExnShared::new((parse_integer_digits(&_text.as_bytes()[.._end], _radix)?, _text.byte_slice(_end, _text.byte_length() - _end)))", *parsed, expr.ty);
            let missing = representation
                .shapes
                .convert("\"error\"", Type::ATOM, expr.ty);
            write!(rust, "match int_digits::digit_prefix(_text.as_bytes(), _radix) {{ Some(_end) => {hit}, None => {missing} }} }}").unwrap();
            place_rest(rust, start, expr, representation);
        }
        ExprKind::Compare(..) => {
            comparison_expression(expr, indices, rust, line, mappings, representation, true);
        }
        ExprKind::MapKeyOrder(left, right) => {
            rust.push_str("{ let _left = ");
            case::operand(left, indices, rust, line, mappings, representation);
            rust.push_str("; let _right = ");
            case::operand(right, indices, rust, line, mappings, representation);
            let order = case::map_key_order(left.ty, right.ty, representation);
            write!(
                rust,
                "; let _left = &_left; let _right = &_right; let order = ({order}) as i64; "
            )
            .unwrap();
            if representation.bigint {
                rust.push_str("Integer::Small(order) }");
            } else {
                rust.push_str("order }");
            }
        }
        ExprKind::TypePredicate(predicate, value) => {
            write!(
                rust,
                "{{ let _type_value: {} = ",
                representation.rust_type(value.ty)
            )
            .unwrap();
            expression(value, indices, rust, line, mappings, representation);
            let test = type_test(*predicate, value.ty, representation.shapes);
            write!(rust, "; if {test} {{ \"true\" }} else {{ \"false\" }} }}").unwrap();
        }
        ExprKind::Extremum(operation, left, right) => {
            rust.push_str("{ let _left = ");
            case::operand(left, indices, rust, line, mappings, representation);
            rust.push_str("; let _right = ");
            case::operand(right, indices, rust, line, mappings, representation);
            let test = scalar_test(*operation, left.ty, right.ty, representation);
            let left = representation.shapes.convert("_left", left.ty, expr.ty);
            let right = representation.shapes.convert("_right", right.ty, expr.ty);
            write!(rust, "; if {{ let (_left, _right) = (&_left, &_right); {test} }} {{ {left} }} else {{ {right} }} }}").unwrap();
        }
        ExprKind::StrictBoolean(operation, left, right) => {
            use crate::analysis::StrictBoolean;
            let operator = match operation {
                StrictBoolean::And => '&',
                StrictBoolean::Or => '|',
                StrictBoolean::Xor => '^',
            };
            // Evaluate both operands before validating either one. A failing
            // right side takes precedence over a non-boolean left value.
            rust.push_str("{ let _lhs = ");
            expression(left, indices, rust, line, mappings, representation);
            rust.push_str("; let _rhs = ");
            expression(right, indices, rust, line, mappings, representation);
            for (name, operand) in [("_lhs", left), ("_rhs", right)] {
                let atom = representation.project_operand(name, operand.ty, Type::ATOM);
                write!(rust, "; let {name} = match {atom} {{ Some(\"true\") => true, Some(\"false\") => false, _ => return Err(RuntimeError::BifArgument(\"\")) }}").unwrap();
            }
            write!(
                rust,
                "; if _lhs {operator} _rhs {{ \"true\" }} else {{ \"false\" }} }}"
            )
            .unwrap();
        }
        ExprKind::ShortBoolean(operation, left, right) => {
            let (short, evaluate) = match operation {
                BooleanOp::And => ("false", "true"),
                BooleanOp::Or => ("true", "false"),
            };
            rust.push_str("match ");
            expression(left, indices, rust, line, mappings, representation);
            let short_result =
                representation
                    .shapes
                    .convert(&format!("{short:?}"), Type::ATOM, expr.ty);
            write!(
                rust,
                " {{ {short:?} => {short_result}, {evaluate:?} => {{ let _right: {} = ",
                representation.rust_type(right.ty)
            )
            .unwrap();
            expression(right, indices, rust, line, mappings, representation);
            let result = representation.shapes.convert("_right", right.ty, expr.ty);
            write!(
                rust,
                "; {result} }}, _ => return Err(RuntimeError::InvalidBoolean) }}"
            )
            .unwrap();
        }
        ExprKind::Discard(value) => {
            let block = rust.len();
            // An empty list does not tell the type of its items.
            let ty = representation.rust_type(value.ty);
            write!(rust, "{{ let _: {ty} = ").unwrap();
            let start = rust.len();
            expression(value, indices, rust, line, mappings, representation);
            if case::ungroup(rust, start) {
                // Reading a place has no effect.
                rust.truncate(block);
                rust.push_str("\"nil\"");
            } else {
                rust.push_str("; \"nil\" }");
            }
        }
        ExprKind::BooleanNot(value) => {
            let error = "RuntimeError::BifArgument(\"\")";
            let origin = representation.actor_frames.get(&actor_frames::site(expr));
            let error = match origin {
                Some(origin) if representation.reports_places => {
                    Cow::Owned(partial_error(error, origin, &expr.span, representation))
                }
                _ => Cow::Borrowed(error),
            };
            rust.push_str("{ let _operand = ");
            expression(value, indices, rust, line, mappings, representation);
            let atom = match representation.shapes.repr(value.ty) {
                Repr::Atom => Some("_operand".into()),
                Repr::Shape(id) => representation.shapes.alternatives(&value.ty).iter().position(|ty| ty.is_atom()).map(|member| {
                    format!("match _operand {{ Shape{id}::V{member}(atom) => atom, _ => return Err({error}) }}")
                }),
                _ => None,
            };
            if let Some(atom) = atom {
                write!(rust, "; match {atom} {{ \"true\" => \"false\", \"false\" => \"true\", _ => return Err({error}) }} }}").unwrap();
            } else {
                write!(rust, "; return Err({error}); }}").unwrap();
            }
        }
        ExprKind::BadBoolean {
            operation,
            value,
            origin,
        } => {
            rust.push_str("{ let _operator = ");
            expression(operation, indices, rust, line, mappings, representation);
            rust.push_str("; let _bad_value = ");
            expression(value, indices, rust, line, mappings, representation);
            let error = match representation.exception_member(&value.ty) {
                Ok(member) => format!(
                    "RuntimeError::TypedBadBoolean(_operator, Box::new(MatchExceptionTerm::V{member}(_bad_value)))"
                ),
                Err(_) => {
                    let inspected = case::term_text("&_bad_value", value.ty, representation);
                    format!("RuntimeError::BadBoolean(_operator, {inspected})")
                }
            };
            let error = source_stack::raised(error, origin.as_ref(), &expr.span, representation);
            write!(rust, "; return Err({error}); }}").unwrap();
        }
        ExprKind::EmptyEnumeration(_) => {
            let place = placed(expr, representation).unwrap_or_default();
            write!(rust, "return Err(RuntimeError::EmptyEnumeration{place})").unwrap();
        }
        ExprKind::BifArgumentError { details, origin } => {
            use crate::analysis::BifArgumentDetails;

            let error = match details {
                BifArgumentDetails::Literal(details) => {
                    format!("RuntimeError::BifArgument({details:?})")
                }
                BifArgumentDetails::InvalidModule(value, function, arity) => {
                    rust.push_str("{ let _module = ");
                    case::operand(value, indices, rust, line, mappings, representation);
                    rust.push_str("; ");
                    let text = case::value_text("&_module", value.ty, representation);
                    let field = diagnostic_text::module_field(
                        "&_module",
                        value.ty,
                        function,
                        representation.shapes,
                    );
                    format!("RuntimeError::InvalidModule({text}, {function:?}, {arity}, {field})")
                }
                BifArgumentDetails::Computed(value) => {
                    rust.push_str("{ let _details = ");
                    expression(value, indices, rust, line, mappings, representation);
                    rust.push_str("; ");
                    "RuntimeError::ComputedBifArgument(_details.as_bytes().to_vec())".into()
                }
            };
            let error = sourced_error(error, origin.as_ref(), &expr.span, representation);
            write!(rust, "return Err({error})").unwrap();
            if !matches!(details, BifArgumentDetails::Literal(_)) {
                rust.push_str("; }");
            }
        }
        ExprKind::RaiseKeyError {
            exception,
            origin,
            error_info,
        } => {
            rust.push_str("{ let _exception = ");
            expression(exception, indices, rust, line, mappings, representation);
            let error = exception::key_struct(exception.ty, *error_info, representation);
            let error = source_stack::raised(error, origin.as_ref(), &expr.span, representation);
            write!(rust, "; return Err({error}); }}").unwrap();
        }
        ExprKind::RaiseException {
            module,
            message,
            exception,
            origin,
            error_info,
        } => {
            rust.push_str("{ let _exception = ");
            expression(exception, indices, rust, line, mappings, representation);
            let error = exception::raised(
                module,
                message,
                exception.ty,
                *error_info,
                indices,
                representation,
            );
            let error = source_stack::raised(error, origin.as_ref(), &expr.span, representation);
            write!(rust, "; return Err({error}); }}").unwrap();
        }
        ExprKind::ErlangRaise { reason, origin } => {
            rust.push_str("{ let _reason = ");
            case::operand(reason, indices, rust, line, mappings, representation);

            let retained = representation
                .exception_member(&reason.ty)
                .ok()
                .map(|member| format!("Box::new(MatchExceptionTerm::V{member}(_reason))"));
            let error = if matches!(&reason.kind, ExprKind::Atom(name) if name == "badarith") {
                "RuntimeError::Arithmetic".to_owned()
            } else if let Some(payload) = reason.bad_argument_payload() {
                let text = case::value_text("&_reason.1", payload.ty, representation);
                let retained =
                    retained.map_or_else(|| "None".into(), |term| format!("Some({term})"));
                format!("RuntimeError::BadArgumentValue({text}, {retained})")
            } else if let Some(term) = retained {
                format!("RuntimeError::TypedErlang({term})")
            } else {
                let inspected = case::value_text("&_reason", reason.ty, representation);
                format!("RuntimeError::Erlang({inspected})")
            };
            let error = source_stack::raised(error, origin.as_ref(), &expr.span, representation);
            write!(rust, "; return Err({error}); }}").unwrap();
        }
        ExprKind::ErlangAtomRaise { reason, origin } => {
            rust.push_str("{ let _reason = ");
            case::operand(reason, indices, rust, line, mappings, representation);
            if matches!(origin, crate::analysis::RaiseOrigin::Caught) {
                exception::forward_atom_error(rust, reason.ty, representation);
            }
            let error = if let crate::analysis::RaiseOrigin::Call(origin) = origin {
                let module = origin
                    .module
                    .strip_prefix("Elixir.")
                    .unwrap_or(&origin.module);
                let name = &origin.name;
                let arity = origin.arity;
                let formatted = format!("{module}.{name}/{arity}");
                format!(
                    "RuntimeError::ErlangAtom {{ reason: _reason, function: &FunctionClauseInfo {{ module: {:?}, name: {name:?}, arity: {arity}, formatted: {formatted:?} }} }}",
                    origin.module
                )
            } else {
                "RuntimeError::TracedAtom { reason: _reason, identity: None }".to_owned()
            };
            let error = source_stack::raised(error, Some(origin), &expr.span, representation);
            if !matches!(origin, crate::analysis::RaiseOrigin::Call(_))
                && ["undef", "function_clause"]
                    .iter()
                    .any(|atom| representation.shapes.can_be_atom(reason.ty, atom))
            {
                write!(rust, "; let mut raised = {error}; ").unwrap();
                source_stack::trace_identity(rust, representation);
                rust.push_str("return Err(raised); }");
            } else {
                write!(rust, "; return Err({error}); }}").unwrap();
            }
        }
        ExprKind::ErlangMatchRaise {
            exception,
            value,
            origin,
        } => {
            rust.push_str("{ let _term = ");
            expression(value, indices, rust, line, mappings, representation);
            let error = match exception {
                MatchException::ExplicitMapKey => erlang_error::bad_key(value.ty, representation),
                MatchException::BadArity => erlang_error::bad_arity(value.ty, representation),
                _ => match_term_error(*exception, "&_term", value.ty, value.ty, representation),
            };
            let error = source_stack::raised(error, origin.as_ref(), &expr.span, representation);
            write!(rust, "; return Err({error}); }}").unwrap();
        }
        ExprKind::Cond(clauses) => {
            rust.push_str("'exn_cond: { ");
            for (condition, body) in clauses {
                write!(
                    rust,
                    "let _condition: {} = ",
                    representation.rust_type(condition.ty)
                )
                .unwrap();
                expression(condition, indices, rust, line, mappings, representation);
                let test = truth_test(condition.ty, representation.shapes);
                write!(rust, "; if {test} {{ ").unwrap();
                if body.diverges() {
                    expression(body, indices, rust, line, mappings, representation);
                    rust.push_str("; } ");
                } else {
                    write!(rust, "let _body: {} = ", representation.rust_type(body.ty)).unwrap();
                    expression(body, indices, rust, line, mappings, representation);
                    let result = representation.shapes.convert("_body", body.ty, expr.ty);
                    write!(rust, "; break 'exn_cond {result}; }} ").unwrap();
                }
            }
            let error = "RuntimeError::CondClause".to_owned();
            let origin = representation
                .actor_frames
                .get(&actor_frames::site(expr))
                .copied();
            let error = if let Some(span) = cond_failure_span(&expr.kind, representation.shapes) {
                sourced_error(error, origin, span, representation)
            } else {
                error
            };
            write!(rust, "return Err({error}); }}").unwrap();
        }
        ExprKind::ForCollect { .. } => {
            comprehension::collect(expr, indices, rust, line, mappings, representation)
        }
        ExprKind::ForCustomCollect { .. } => {
            comprehension::custom_collect(expr, indices, rust, line, mappings, representation)
        }
        ExprKind::CollectorValue(value) => {
            let local = match value {
                CollectorValue::Callback => "_for_callback",
                CollectorValue::Initial => "_for_initial",
                CollectorValue::Item => "_for_yielded_item",
            };
            rust.push_str(local);
            if !matches!(value, CollectorValue::Item) && needs_clone(expr.ty, representation) {
                rust.push_str(".clone()");
            }
        }
        ExprKind::ForYield { value, unique } => {
            rust.push_str("{ let _yield = ");
            expression(value, indices, rust, line, mappings, representation);
            let await_push = if representation.asynchronous_push {
                ".await"
            } else {
                ""
            };
            if *unique {
                write!(
                    rust,
                    "; if _for_seen.insert(_yield.clone()) {{ _for_push(_yield){await_push}?; }} "
                )
                .unwrap();
            } else {
                write!(rust, "; _for_push(_yield){await_push}?; ").unwrap();
            }
            rust.push_str("\"nil\" }");
        }
        ExprKind::ForTake {
            body,
            amount,
            element,
        } => {
            let item = element.map_or_else(|| "()".into(), |ty| representation.rust_type(ty));
            write!(rust, "{{ let mut _for_taken: Vec<{item}> = Vec::new(); let mut _for_remaining = {amount}i64; let _ = ").unwrap();
            expression(body, indices, rust, line, mappings, representation);
            rust.push_str("; List::from_values(_for_taken.into_iter()) }");
        }
        ExprKind::ForTakeItem(value) => {
            rust.push_str("{ _for_taken.push(");
            expression(value, indices, rust, line, mappings, representation);
            write!(
                rust,
                "); _for_remaining -= 1; if _for_remaining == 0 {{ break {}; }} \"nil\" }}",
                loop_label::current()
            )
            .unwrap();
        }
        ExprKind::ForTakeResult => {
            let remaining = if representation.bigint {
                "Integer::Small(_for_remaining)"
            } else {
                "_for_remaining"
            };
            write!(rust, "crate::ExnShared::new((if _for_remaining == 0 {{ \"halted\" }} else {{ \"done\" }}, crate::ExnShared::new((List::from_values(_for_taken.iter().rev().cloned()), {remaining}))))").unwrap();
        }
        ExprKind::StreamConsume { .. } => {
            comprehension::consume_stream(expr, indices, rust, line, mappings, representation)
        }
        ExprKind::ResourceConsume { .. } => {
            resource::consume(expr, indices, rust, line, mappings, representation)
        }
        ExprKind::ForReduce {
            source,
            initial,
            body,
            accumulator,
        } => {
            write!(
                rust,
                "{{ let _for_source: {} = ",
                representation.rust_type(source.ty)
            )
            .unwrap();
            expression(source, indices, rust, line, mappings, representation);
            write!(
                rust,
                "; let _for_initial: {} = ",
                representation.rust_type(initial.ty)
            )
            .unwrap();
            expression(initial, indices, rust, line, mappings, representation);
            let accumulator_ty = accumulator.unwrap_or(expr.ty);
            let seed = representation
                .shapes
                .convert("_for_initial", initial.ty, accumulator_ty);
            write!(
                rust,
                "; let mut _for_accumulator: {} = {seed}; ",
                representation.rust_type(accumulator_ty)
            )
            .unwrap();
            if accumulator.is_none() {
                rust.push_str("let _ = ");
            }
            expression(body, indices, rust, line, mappings, representation);
            if accumulator.is_none() {
                rust.push_str("; _for_accumulator");
            }
            rust.push_str(" }");
        }
        ExprKind::ForSource { .. } => rust.push_str("_for_source"),
        ExprKind::ForEnumerable { prepare, body } => {
            rust.push_str("{ let _enumerable_prepared = ");
            expression(prepare, indices, rust, line, mappings, representation);
            rust.push_str("; ");
            expression(body, indices, rust, line, mappings, representation);
            rust.push_str(" }");
        }
        ExprKind::EnumerableField { index, prepared } => {
            let read = project(
                *prepared,
                &Projection::TupleElement(*index),
                expr.ty,
                representation,
            );
            write!(rust, "{{ let _product = &_enumerable_prepared; {read} }}").unwrap();
        }
        ExprKind::StreamField(index) => write!(rust, "_for_source.{index}.clone()").unwrap(),
        ExprKind::ForUpdate { value, .. } if value.diverges() => {
            expression(value, indices, rust, line, mappings, representation);
        }
        ExprKind::ForUpdate { value, destination } => {
            write!(
                rust,
                "{{ let _next: {} = ",
                representation.rust_type(value.ty)
            )
            .unwrap();
            expression(value, indices, rust, line, mappings, representation);
            let next = representation
                .shapes
                .convert("_next", value.ty, *destination);
            write!(rust, "; _for_accumulator = {next}; \"nil\" }}").unwrap();
        }
        ExprKind::ForAccumulator => {
            rust.push_str("_for_accumulator");
            if needs_clone(expr.ty, representation) && !moves::is_moved(expr) {
                rust.push_str(".clone()");
            }
        }
        ExprKind::ForLoop {
            source,
            domain,
            body,
        } => {
            rust.push_str("{ let _source = ");
            expression(source, indices, rust, line, mappings, representation);
            let variable = matches!(domain, ForDomain::VariableBits { .. });
            rust.push_str("; ");
            if variable {
                rust.push_str("let mut _remaining = _source.bit_view(); ");
            }
            let label = loop_label::open(rust);
            if !variable {
                rust.push_str("for _for_item in ");
            }
            match domain {
                ForDomain::List(list) => {
                    list_iteration(rust, source.ty, list, representation.shapes)
                }
                ForDomain::ListOrRange { members, element } => {
                    mixed_iteration(rust, source.ty, members, *element, representation)
                }
                ForDomain::Map => {
                    let [key, value] = match representation.shapes.get(source.ty) {
                        Some(Shape::Map(Some((key, value)), _)) => {
                            [("*key", *key), ("*value", *value)]
                                .map(|(place, ty)| owned(place, ty, representation))
                        }
                        _ => ["key.clone()".to_owned(), "value.clone()".to_owned()],
                    };
                    write!(
                        rust,
                        "_source.iter().map(|(key, value)| crate::ExnShared::new(({key}, {value})))"
                    )
                    .unwrap();
                }
                ForDomain::Range { first, last, step } => {
                    rust.push_str(&range_iteration(
                        "_source",
                        [*first, *last, *step],
                        representation.bigint,
                    ));
                }
                ForDomain::Bits { width } => {
                    write!(rust, "{{ let _view = _source.bit_view(); (0..(_view.bits / {width})).map(move |index| _view.frame(index * {width}, {width})) }}").unwrap();
                }
                ForDomain::VariableBits { measure } => {
                    rust.push_str("loop { let _for_item = _remaining; let _width = ");
                    expression(measure, indices, rust, line, mappings, representation);
                    if representation.bigint {
                        rust.push_str("; let Integer::Small(_width) = _width else { unreachable!(\"frame width fits a native integer\") }; ");
                    } else {
                        rust.push_str("; ");
                    }
                    write!(
                        rust,
                        "if _width < 0 {{ break {}; }} ",
                        loop_label::current()
                    )
                    .unwrap();
                    rust.push_str("if _width == 0 { return Err(RuntimeError::ZeroWidthGenerator); } let _width = _width as usize; let _for_item = _remaining.frame(0, _width); _remaining = _remaining.frame(_width, _remaining.bits - _width); ");
                }
            }
            rust.push_str(if variable { "let _ = " } else { " { let _ = " });
            expression(body, indices, rust, line, mappings, representation);
            rust.push_str("; } ");
            loop_label::close(rust, label);
            rust.push_str("\"nil\" }");
        }
        ExprKind::ForFilter { condition, body } => {
            rust.push_str("{ let _condition = ");
            expression(condition, indices, rust, line, mappings, representation);
            let test = truth_test(condition.ty, representation.shapes);
            write!(rust, "; if {test} {{ ").unwrap();
            expression(body, indices, rust, line, mappings, representation);
            rust.push_str(" } else { \"nil\" } }");
        }
        ExprKind::ListMember(needle, list) => {
            rust.push_str("{ let _needle = ");
            expression(needle, indices, rust, line, mappings, representation);
            rust.push_str("; let _list = ");
            expression(list, indices, rust, line, mappings, representation);
            let search = list_member("&_list", list.ty, needle.ty, representation.shapes);
            write!(rust, "; if {search} {{ \"true\" }} else {{ \"false\" }} }}").unwrap();
        }
        ExprKind::Maps { .. } => maps::maps(expr, indices, rust, line, mappings, representation),
        ExprKind::ListSubtract {
            left,
            right,
            left_domain,
            left_element,
            right_domain,
            right_element,
        } => {
            rust.push_str("{ let _source = ");
            expression(left, indices, rust, line, mappings, representation);
            rust.push_str("; let _right = ");
            case::operand(right, indices, rust, line, mappings, representation);
            let shapes = representation.shapes;
            match (left_element, right_element) {
                (Some(item), Some(removed))
                    if order::sorted_subtraction(*item, *removed, shapes) =>
                {
                    // Each removal takes the first exactly equal element still
                    // present, so a value the right list holds n times removes
                    // its first n exact occurrences on the left. Past BEAM's
                    // threshold of 16 on both sides, the right list is sorted
                    // in term order and each left element searches its range of
                    // term-equal entries for an unused exactly equal one, as
                    // 1 and 1.0 are equal in term order but not exactly.
                    let compare =
                        equality::function_name(true, shapes.repr(*item), shapes.repr(*removed));
                    let search = order::function_name(shapes.repr(*item), shapes.repr(*removed));
                    let sort = order::function_name(shapes.repr(*removed), shapes.repr(*removed));
                    rust.push_str("; let mut _items: Vec<_> = ");
                    list_iteration(rust, left.ty, left_domain, shapes);
                    rust.push_str(
                        ".collect(); let mut _removed: Vec<_> = { let _source = _right; ",
                    );
                    list_iteration(rust, right.ty, right_domain, shapes);
                    write!(
                        rust,
                        ".collect() }}; if _items.len() > 16 && _removed.len() > 16 {{ \
                         _removed.sort_by(|left, right| {sort}(left, right)); \
                         let mut _used = vec![false; _removed.len()]; \
                         _items.retain(|item| {{ \
                         let _low = _removed.partition_point(|entry| {search}(item, entry) == std::cmp::Ordering::Greater); \
                         let _high = _low + _removed[_low..].partition_point(|entry| {search}(item, entry) == std::cmp::Ordering::Equal); \
                         match (_low.._high).find(|&index| !_used[index] && {compare}(item, &_removed[index])) {{ \
                         Some(index) => {{ _used[index] = true; false }} None => true }} }}); \
                         }} else {{ for _entry in _removed {{ \
                         if let Some(_position) = _items.iter().position(|item| {compare}(item, &_entry)) {{ _items.remove(_position); }} }} }} \
                         List::from_values(_items.into_iter()) }}"
                    )
                    .unwrap();
                }
                (Some(item), Some(removed)) => {
                    // Each removal takes the first exactly equal element
                    // still present, so duplicates are removed in order.
                    let compare =
                        equality::function_name(true, shapes.repr(*item), shapes.repr(*removed));
                    rust.push_str("; let mut _items: Vec<_> = ");
                    list_iteration(rust, left.ty, left_domain, shapes);
                    rust.push_str(".collect(); { let _source = _right; for _removed in ");
                    list_iteration(rust, right.ty, right_domain, shapes);
                    write!(rust, " {{ if let Some(_position) = _items.iter().position(|item| {compare}(item, &_removed)) {{ _items.remove(_position); }} }} }} List::from_values(_items.into_iter()) }}").unwrap();
                }
                (Some(_), None) => {
                    // Nothing to remove: the right list is always empty.
                    rust.push_str("; let _ = _right; let _items: Vec<_> = ");
                    list_iteration(rust, left.ty, left_domain, shapes);
                    rust.push_str(".collect(); List::from_values(_items.into_iter()) }");
                }
                (None, _) => {
                    let list = empty_list(expr.ty, representation);
                    write!(rust, "; let _ = (_source, _right); {list} }}").unwrap();
                }
            }
        }
        ExprKind::ListMyers { .. } => {
            list_myers::emit(expr, indices, rust, line, mappings, representation)
        }
        ExprKind::ListMyersInput(input) => match input {
            crate::analysis::list_myers::Input::Callback => rust.push_str("_diff_callback.clone()"),
            _ => rust.push_str(&owned(
                &format!("*{}", input.name()),
                expr.ty,
                representation,
            )),
        },
        ExprKind::ListDedup {
            value,
            domain,
            element,
        } => {
            rust.push_str("{ let _source = ");
            expression(value, indices, rust, line, mappings, representation);
            if let Some(item) = element {
                let compare = equality::function_name(
                    true,
                    representation.shapes.repr(*item),
                    representation.shapes.repr(*item),
                );
                rust.push_str("; let mut _items = Vec::new(); for item in ");
                list_iteration(rust, value.ty, domain, representation.shapes);
                write!(rust, " {{ if _items.last().is_none_or(|previous| !{compare}(previous, &item)) {{ _items.push(item); }} }} List::from_values(_items.into_iter()) }}").unwrap();
            } else {
                let list = empty_list(expr.ty, representation);
                write!(rust, "; let _ = _source; {list} }}").unwrap();
            }
        }
        ExprKind::ListPredicate {
            operation,
            source,
            predicate,
            domain,
        } => {
            rust.push_str("{ let _source = ");
            expression(source, indices, rust, line, mappings, representation);
            match operation {
                ListPredicate::FindIndex => rust.push_str("; 'found: { for (_index, _for_item) in "),
                ListPredicate::SplitWith => rust.push_str("; let mut _matching = Vec::new(); let mut _remaining = Vec::new(); for _for_item in "),
            }
            list_iteration(rust, source.ty, domain, representation.shapes);
            if *operation == ListPredicate::FindIndex {
                rust.push_str(".enumerate()");
            }
            rust.push_str(" { let _condition = ");
            expression(predicate, indices, rust, line, mappings, representation);
            let shapes = representation.shapes;
            let truth = truth_test(predicate.ty, shapes);
            match operation {
                ListPredicate::FindIndex => {
                    // The allocated list and argv have at least one byte of storage per element.
                    let index = if representation.bigint {
                        "Integer::Small(_index as i64)"
                    } else {
                        "_index as i64"
                    };
                    let found = shapes.convert(index, Type::Integer, expr.ty);
                    let missing = shapes.convert("\"nil\"", Type::ATOM, expr.ty);
                    write!(
                        rust,
                        "; if {truth} {{ break 'found {found}; }} }} {missing} }} }}"
                    )
                    .unwrap();
                }
                ListPredicate::SplitWith => {
                    write!(rust, "; if {truth} {{ _matching.push(_for_item); }} else {{ _remaining.push(_for_item); }} }} crate::ExnShared::new((List::from_values(_matching.into_iter()), List::from_values(_remaining.into_iter()))) }}").unwrap();
                }
            }
        }
        ExprKind::ForItem { preserve, .. } => {
            rust.push_str("_for_item");
            if *preserve && needs_clone(expr.ty, representation) {
                rust.push_str(".clone()");
            }
        }
        ExprKind::BitOffset(position) => {
            let position = format!(
                "i64::try_from({}).map_err(|_| RuntimeError::SystemLimit)?",
                bit_position(*position)
            );
            if representation.bigint {
                write!(rust, "Integer::Small({position})").unwrap();
            } else {
                rust.push_str(&position);
            }
        }
        ExprKind::Map(entries) => {
            let name = representation.rust_type(expr.ty);
            let fields = map_fields(expr.ty, representation.shapes);
            if let Some((key_type, value_type)) = fields
                && let Some(order) = map_keys::literal_order(entries, key_type, representation)
            {
                rust.push_str("{ ");
                for (index, (_, value)) in entries.iter().enumerate() {
                    let ty = representation.rust_type(value.ty);
                    write!(rust, "let _value{index}: {ty} = ").unwrap();
                    let start = rust.len();
                    expression(value, indices, rust, line, mappings, representation);
                    case::ungroup(rust, start);
                    rust.push_str("; ");
                }
                write!(
                    rust,
                    "let _map: {name} = crate::ExnShared::new(NativeMap::from_literal(vec!["
                )
                .unwrap();
                for index in order {
                    let (key, value) = &entries[index];
                    let shapes = representation.shapes;
                    let mut constant = String::from("{ let _key = ");
                    expression(key, indices, &mut constant, line, mappings, representation);
                    constant.push_str("; _key }");
                    let key = shapes.convert(&constant, key.ty, key_type);
                    let value = shapes.convert(&format!("_value{index}"), value.ty, value_type);
                    write!(rust, "Some(({key}, {value})), ").unwrap();
                }
                rust.push_str("])); _map }");
                return;
            }
            let capacity = entries.len().to_string();
            let create =
                map_keys::constructor(fields.map(|(key, _)| key), Some(&capacity), representation);
            write!(rust, "{{ let mut _entries = {create}; ").unwrap();
            if let Some((key_type, value_type)) = fields {
                for (key, value) in entries {
                    write!(rust, "let _key: {} = ", representation.rust_type(key.ty)).unwrap();
                    expression(key, indices, rust, line, mappings, representation);
                    write!(
                        rust,
                        "; let _value: {} = ",
                        representation.rust_type(value.ty)
                    )
                    .unwrap();
                    let start = rust.len();
                    expression(value, indices, rust, line, mappings, representation);
                    case::ungroup(rust, start);
                    let key = representation.shapes.convert("_key", key.ty, key_type);
                    let value = representation
                        .shapes
                        .convert("_value", value.ty, value_type);
                    write!(rust, "; _entries.insert({key}, {value}); ").unwrap();
                }
            }
            write!(
                rust,
                "let _map: {name} = crate::ExnShared::new(_entries); _map }}"
            )
            .unwrap();
        }
        ExprKind::MapUpdateInput(input) => {
            rust.push_str(input.name());
            if *input != crate::analysis::map_update::Input::Previous
                && needs_clone(expr.ty, representation)
            {
                rust.push_str(".clone()");
            }
        }
        ExprKind::MapUpdateSame {
            arguments,
            update,
            missing,
            path_len,
        } => {
            rust.push_str("{ ");
            let bindings = [
                "mut _update_map",
                "_update_key",
                "_update_callback",
                "_update_fallback",
            ];
            for (argument, binding) in arguments.iter().zip(bindings) {
                write!(rust, "let {binding} = ").unwrap();
                if *path_len > 0 && binding == "_update_key" {
                    let ExprKind::Tuple(keys) = &argument.kind else {
                        unreachable!("fused map update paths contain literal keys");
                    };
                    // The path only supplies keys to this descent. It never becomes a term.
                    mappings.push(Mapping {
                        generated_line: line,
                        node: &argument.id,
                        source: &argument.span,
                    });
                    tuple_values(keys, indices, rust, line, mappings, representation);
                } else {
                    expression(argument, indices, rust, line, mappings, representation);
                }
                rust.push_str("; ");
            }
            rust.push_str("if let Some(_update_slot) = crate::ExnShared::make_mut(&mut _update_map).value_mut(&_update_key");
            if *path_len == 0 {
                rust.push(')');
            } else {
                rust.push_str(".0)");
                for index in 1..*path_len {
                    write!(rust, ".and_then(|map| crate::ExnShared::make_mut(map).value_mut(&_update_key.{index}))").unwrap();
                }
            }
            rust.push_str(" { let _update_previous = _update_slot.clone(); *_update_slot = ");
            expression(update, indices, rust, line, mappings, representation);
            rust.push_str("; _update_map } else { ");
            expression(missing, indices, rust, line, mappings, representation);
            rust.push_str(" } }");
        }
        ExprKind::MapPut {
            map,
            key,
            value,
            map_first,
            require_present,
        } => {
            let operands = if *map_first && !moves::has_late_base(expr) {
                [("_map", map), ("_key", key), ("_value", value)]
            } else {
                [("_key", key), ("_value", value), ("_map", map)]
            };
            rust.push_str("{ ");
            for (name, operand) in operands {
                write!(
                    rust,
                    "let {name}: {} = ",
                    representation.rust_type(operand.ty)
                )
                .unwrap();
                expression(operand, indices, rust, line, mappings, representation);
                rust.push_str("; ");
            }
            let shapes = representation.shapes;
            let missing_key = require_present.then(|| missing_key_error(expr, key, representation));
            if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(map.ty) {
                rust.push_str("match _map { ");
                for (index, &member) in members.iter().enumerate() {
                    write!(rust, "Shape{id}::V{index}(_map) => {{ ").unwrap();
                    emit_map_insertion(
                        rust,
                        member,
                        key.ty,
                        value.ty,
                        expr.ty,
                        missing_key.as_deref(),
                        representation,
                    );
                    rust.push_str(" }, ");
                }
                rust.push('}');
            } else {
                emit_map_insertion(
                    rust,
                    map.ty,
                    key.ty,
                    value.ty,
                    expr.ty,
                    missing_key.as_deref(),
                    representation,
                );
            }
            rust.push('}');
        }
        ExprKind::KeywordGet {
            list,
            key,
            default,
            domain,
            element,
            possible,
        } => {
            rust.push_str("{ let _source = ");
            expression(list, indices, rust, line, mappings, representation);
            rust.push_str("; let _key = ");
            expression(key, indices, rust, line, mappings, representation);
            rust.push_str("; let _fallback = ");
            if let Some(default) = default {
                expression(default, indices, rust, line, mappings, representation);
            } else {
                rust.push_str("\"nil\"");
            }
            rust.push_str("; ");
            let label = rust.len();
            rust.push_str("'lookup: { ");
            if let Some(element) = element {
                rust.push_str("for _entry in ");
                if matches!(domain, ListDomain::Direct) {
                    rust.push_str("_source.iter()");
                } else {
                    list_iteration(rust, list.ty, domain, representation.shapes);
                }
                rust.push_str(" { ");
                let visit = |index: usize, ty: Type| {
                    if representation.shapes.lacks_tuple_key(ty) {
                        return "{}".to_owned();
                    }
                    if possible.as_ref().is_some_and(|allowed| !allowed[index]) {
                        return "{ debug_assert_ne!(_pair.0, _key); }".to_owned();
                    }
                    let Some(Shape::Tuple(fields)) = representation.shapes.get(ty) else {
                        unreachable!("analyzed keyword tuple");
                    };
                    let output = representation.shapes.convert(
                        &owned("_pair.1", fields[1], representation),
                        fields[1],
                        expr.ty,
                    );
                    format!("if _pair.0 == _key {{ break 'lookup {output}; }}")
                };
                if let (Repr::Shape(id), Some(Shape::Union(items))) =
                    representation.shapes.layout(*element)
                {
                    if let Some(allowed) = possible {
                        assert_eq!(allowed.len(), items.len());
                    }
                    rust.push_str("match &_entry { ");
                    for (index, &item) in items.iter().enumerate() {
                        write!(
                            rust,
                            "Shape{id}::V{index}(_pair) => {}, ",
                            visit(index, item)
                        )
                        .unwrap();
                    }
                    rust.push_str("} ");
                } else {
                    if let Some(allowed) = possible {
                        assert_eq!(allowed.len(), 1);
                    }
                    write!(rust, "let _pair = _entry; {} ", visit(0, *element)).unwrap();
                }
                rust.push_str("} ");
            }
            let fallback = default.as_ref().map_or(Type::ATOM, |value| value.ty);
            let fallback = representation
                .shapes
                .convert("_fallback", fallback, expr.ty);
            write!(rust, "{fallback} }} }}").unwrap();
            // No entry can have the key, so nothing leaves the block early.
            if element.is_none() {
                rust.truncate(label);
                write!(rust, "{fallback} }}").unwrap();
            } else if !rust[label..].contains("break 'lookup ") {
                rust.replace_range(label..label + "'lookup: ".len(), "");
            }
        }
        ExprKind::MapGet {
            map,
            key,
            default,
            known,
            present,
        } => {
            let shapes = representation.shapes;
            let union = match shapes.layout(map.ty) {
                (Repr::Shape(id), Some(Shape::Union(members))) => Some((id, members)),
                _ => None,
            };
            let fields = union
                .is_none()
                .then(|| map_fields(map.ty, shapes))
                .flatten();
            let tuple = match (&key.kind, fields) {
                (ExprKind::Tuple(items), Some((domain, _)))
                    if shapes.same_repr(domain, key.ty) && !shapes.uses_encoded_keys(domain) =>
                {
                    Some(items)
                }
                _ => None,
            };
            rust.push_str("{ let _map = ");
            expression(map, indices, rust, line, mappings, representation);
            if let Some(items) = tuple {
                // Rc<T> can be looked up with a borrowed T.
                mappings.push(Mapping {
                    generated_line: line,
                    node: &key.id,
                    source: &key.span,
                });
                rust.push_str("; let _key = ");
                tuple_values(items, indices, rust, line, mappings, representation);
            } else {
                write!(rust, "; let _key: {} = ", representation.rust_type(key.ty)).unwrap();
                expression(key, indices, rust, line, mappings, representation);
            }
            let fallback_type = default.as_ref().map_or(Type::ATOM, |value| value.ty);
            write!(
                rust,
                "; let _fallback: {} = ",
                representation.rust_type(fallback_type)
            )
            .unwrap();
            if let Some(value) = default {
                expression(value, indices, rust, line, mappings, representation);
            } else {
                rust.push_str("\"nil\"");
            }
            if let Some(access) = known {
                let read = case::field_lookup(access, "_map", key.ty, expr.ty, representation);
                if *present {
                    write!(
                        rust,
                        "; ({read}).expect(\"proven map field is present\") }}"
                    )
                    .unwrap();
                } else {
                    let fallback = shapes.convert("_fallback", fallback_type, expr.ty);
                    write!(rust, "; ({read}).unwrap_or({fallback}) }}").unwrap();
                }
                return;
            }
            let fallback = shapes.convert("_fallback", fallback_type, expr.ty);
            if let Some((id, members)) = union {
                rust.push_str("; match _map { ");
                for (index, &member) in members.iter().enumerate() {
                    let field = map_fields(member, shapes);
                    let read = match field {
                        Some((domain, value)) if shapes.map_key_layouts_overlap(domain, key.ty) => {
                            let search =
                                map_lookup("_map", "&_key", key.ty, domain, representation);
                            let found = shapes.convert(
                                &owned("*value", value, representation),
                                value,
                                expr.ty,
                            );
                            format!(
                                "match {search} {{ Some(value) => {found}, None => {fallback} }}"
                            )
                        }
                        _ => fallback.to_string(),
                    };
                    write!(rust, "Shape{id}::V{index}(_map) => {read}, ").unwrap();
                }
                rust.push_str("} }");
                return;
            }
            match fields {
                Some((domain, value)) if shapes.map_key_layouts_overlap(domain, key.ty) => {
                    let search = map_lookup("_map", "&_key", key.ty, domain, representation);
                    let found =
                        shapes.convert(&owned("*value", value, representation), value, expr.ty);
                    write!(
                        rust,
                        "; match {search} {{ Some(value) => {found}, None => {fallback} }} }}"
                    )
                    .unwrap();
                }
                _ => write!(rust, "; {fallback} }}").unwrap(),
            }
        }
        ExprKind::MapGetRequired { .. } => {
            maps::get_required(expr, indices, rust, line, mappings, representation);
        }
        ExprKind::ValidateStructResult(result) => {
            struct_construction::validate(
                expr,
                result,
                indices,
                rust,
                line,
                mappings,
                representation,
            );
        }
        ExprKind::MapReplace(replacement) => {
            map_replacement::replace(
                expr,
                replacement,
                indices,
                rust,
                line,
                mappings,
                representation,
            );
        }
        ExprKind::MapFetch {
            map,
            key,
            hit,
            key_first,
        } => {
            let operands = if *key_first {
                [("_key", key), ("_map", map)]
            } else {
                [("_map", map), ("_key", key)]
            };
            rust.push_str("{ ");
            for (name, value) in operands {
                write!(
                    rust,
                    "let {name}: {} = ",
                    representation.rust_type(value.ty)
                )
                .unwrap();
                expression(value, indices, rust, line, mappings, representation);
                rust.push_str("; ");
            }
            if let Some(hit) = hit {
                maps::fetch(rust, map.ty, key.ty, *hit, expr.ty, representation);
                rust.push('}');
            } else {
                rust.push_str("\"error\" }");
            }
        }
        ExprKind::MapHasKey {
            map,
            key,
            key_first,
            raw_maps,
            bad_map,
            actor_arguments,
        } => {
            let operands = if *key_first {
                [("_key", key), ("_map", map)]
            } else {
                [("_map", map), ("_key", key)]
            };
            rust.push_str("{ ");
            for (name, operand) in operands {
                write!(
                    rust,
                    "let {name}: {} = ",
                    representation.rust_type(operand.ty)
                )
                .unwrap();
                expression(operand, indices, rust, line, mappings, representation);
                rust.push_str("; ");
            }
            let raise = |value: &str, ty| {
                let term = bad_map.expect("invalid map layout recorded");
                let error =
                    match_term_error(MatchException::BadMap, value, ty, term, representation);
                if let Some(arguments) = *actor_arguments
                    && let Some(failures) = representation.actor_failures
                    && failures
                        .builtin_arguments
                        .contains_key(&representation.shapes.repr(arguments))
                    && let Some(origin) = representation.actor_frames.get(&actor_frames::site(expr))
                {
                    let shapes = representation.shapes;
                    let element =
                        list_element(arguments, shapes).expect("BIF arguments have an element");
                    let key =
                        shapes.convert(&owned("_key", key.ty, representation), key.ty, element);
                    let bad_value = owned(&format!("*({value})"), ty, representation);
                    let bad_value = shapes.convert(&bad_value, ty, element);
                    let member = representation
                        .exception_member(&arguments)
                        .expect("actor BIF arguments retained");
                    let frame = source_frame(origin, &expr.span, representation);
                    let (module, function, error_info_module) = if *raw_maps {
                        ("maps", "is_key", "erl_stdlib_errors")
                    } else {
                        ("erlang", "is_map_key", "erl_erts_errors")
                    };
                    format!(
                        "RuntimeError::Source(Box::new(SourceFailure {{ cause: {error}, origin: {frame}, partial: false, error_info: false, library: &[], origin_replaced: false, origin_arguments: None, builtin: Some(BuiltinFrame {{ module: {module:?}, function: {function:?}, error_info_module: {error_info_module:?}, error_info_cause: None, arguments: Box::new(MatchExceptionTerm::V{member}(List::from_array([{key}, {bad_value}]))) }}), callers: Vec::new() }}))"
                    )
                } else {
                    error
                }
            };
            let present = map_has_key("&_map", map.ty, key.ty, &raise, representation);
            write!(rust, "{present} }}").unwrap();
        }
        ExprKind::MapSize {
            value,
            bad_map,
            actor_arguments,
        } => {
            rust.push_str("{ let _map = ");
            expression(value, indices, rust, line, mappings, representation);
            let raise = |value: &str, ty| {
                let term = bad_map.expect("invalid map layout recorded");
                let error =
                    match_term_error(MatchException::BadMap, value, ty, term, representation);
                located_bif_error(
                    expr,
                    "map_size",
                    error,
                    *actor_arguments,
                    |_| {
                        let value = owned(&format!("*({value})"), ty, representation);
                        representation.shapes.convert(&value, ty, term)
                    },
                    representation,
                )
            };
            let size = map_size("&_map", value.ty, &raise, representation);
            if representation.bigint {
                write!(rust, "; Integer::Small({size}) }}").unwrap();
            } else {
                write!(rust, "; {size} }}").unwrap();
            }
        }
        ExprKind::ListLength {
            value,
            actor_arguments,
        } => {
            if !representation.shapes.is_flattenable_list(value.ty) {
                rust.push_str("{ let _list = ");
                expression(value, indices, rust, line, mappings, representation);
                let error = bif_error(
                    expr,
                    "length",
                    "InvalidListLength",
                    *actor_arguments,
                    |_| "_list.clone()".into(),
                    representation,
                );
                let outcome = list_length("&_list", value.ty, &error, representation);
                write!(rust, "; {outcome} }}").unwrap();
                return;
            }
            if representation.bigint {
                rust.push_str("Integer::Small((");
            } else {
                rust.push('(');
            }
            expression(value, indices, rust, line, mappings, representation);
            let method = length_method(value.ty, representation.shapes);
            write!(rust, ").{method}() as i64").unwrap();
            if representation.bigint {
                rust.push(')');
            }
        }
        ExprKind::TupleSize {
            value,
            actor_arguments,
        } => {
            rust.push_str("{ let _tuple = ");
            expression(value, indices, rust, line, mappings, representation);
            let error = bif_error(
                expr,
                "tuple_size",
                "TupleSizeType",
                *actor_arguments,
                |_| "_tuple.clone()".into(),
                representation,
            );
            let size = tuple_size("&_tuple", value.ty, &error, representation);
            write!(rust, "; {size} }}").unwrap();
        }
        ExprKind::Tuple(items) => {
            let inline = matches!(representation.shapes.get(expr.ty),
                Some(Shape::Closure { captures, .. }) if inline_closure(captures, representation.shapes));
            if !inline {
                rust.push_str("crate::ExnShared::new(");
            }
            tuple_values(items, indices, rust, line, mappings, representation);
            if !inline {
                rust.push(')');
            }
        }
        ExprKind::Struct(values) => {
            let Some(Shape::Struct { fields, .. }) = representation.shapes.get(expr.ty) else {
                unreachable!("analysis requires a struct");
            };
            rust.push_str("{ ");
            for (index, value) in values {
                write!(
                    rust,
                    "let _field{index}: {} = ",
                    representation.rust_type(value.ty)
                )
                .unwrap();
                expression(value, indices, rust, line, mappings, representation);
                rust.push_str("; ");
            }
            rust.push_str("crate::ExnShared::new((");
            for index in 0..fields.len() {
                write!(rust, "_field{index}, ").unwrap();
            }
            rust.push_str(")) }");
        }
        ExprKind::ConsVariants {
            items,
            tail,
            layouts,
        } => {
            rust.push_str("{ ");
            for (index, item) in items.iter().enumerate() {
                write!(rust, "let _head{index} = ").unwrap();
                expression(item, indices, rust, line, mappings, representation);
                rust.push_str("; ");
            }
            rust.push_str("let _tail = ");
            expression(tail, indices, rust, line, mappings, representation);
            rust.push_str("; ");
            cons_result(
                rust,
                items,
                tail.ty,
                layouts,
                expr.ty,
                representation.shapes,
            );
            rust.push_str(" }");
        }
        ExprKind::List { items, tail } => {
            let shapes = representation.shapes;
            let name = representation.rust_type(expr.ty);
            rust.push_str("{ let items = ");
            list_values(
                items,
                expr.ty,
                indices,
                rust,
                line,
                mappings,
                representation,
            );
            rust.push_str("; ");
            let construction = if let Some(tail) = tail {
                rust.push_str("let _tail = ");
                expression(tail, indices, rust, line, mappings, representation);
                rust.push_str("; ");
                list_prepend("_tail", tail.ty, expr.ty, shapes)
            } else {
                "List::from_array(items)".into()
            };
            write!(rust, "let list: {name} = {construction}; list }}").unwrap();
        }
        ExprKind::Project {
            value,
            projection: Projection::ActorTupleElement { index, arguments },
        } => {
            rust.push_str("{ let _tuple = ");
            expression(value, indices, rust, line, mappings, representation);
            let error = bif_error(
                expr,
                "element",
                "TupleElementType",
                Some(*arguments),
                |arguments| {
                    let shapes = representation.shapes;
                    let element =
                        list_element(arguments, shapes).expect("BIF arguments have an element");
                    let position = index + 1;
                    let position = if representation.bigint {
                        format!("Integer::Small({position})")
                    } else {
                        format!("{position}i64")
                    };
                    let position = shapes.convert(&position, Type::Integer, element);
                    let argument = shapes.convert("_tuple.clone()", value.ty, element);
                    format!("{position}, {argument}")
                },
                representation,
            );
            let read = project_with_tuple_error(
                value.ty,
                &Projection::TupleElement(*index),
                expr.ty,
                &error,
                representation,
            );
            write!(rust, "; let _product = &_tuple; {read} }}").unwrap();
        }
        ExprKind::Project { value, projection } => {
            write!(
                rust,
                "{{ let _product: {} = ",
                representation.rust_type(value.ty)
            )
            .unwrap();
            expression(value, indices, rust, line, mappings, representation);
            let read = project(value.ty, projection, expr.ty, representation);
            write!(rust, "; {read} }}").unwrap();
        }
        ExprKind::TupleSet {
            tuple,
            index,
            value,
        } => {
            let Some(Shape::Tuple(fields)) = representation.shapes.get(tuple.ty) else {
                unreachable!("analysis requires one tuple layout");
            };
            let mut operands = [("_product", tuple), ("_value", value)];
            if moves::has_late_base(expr) {
                operands.reverse();
            }
            rust.push_str("{ ");
            for (name, operand) in operands {
                let ty = representation.rust_type(operand.ty);
                write!(rust, "let {name}: {ty} = ").unwrap();
                expression(operand, indices, rust, line, mappings, representation);
                rust.push_str("; ");
            }
            rust.push_str("crate::ExnShared::new((");
            for position in 0..fields.len() {
                if position == *index {
                    rust.push_str("_value, ");
                } else {
                    write!(rust, "_product.{position}.clone(), ").unwrap();
                }
            }
            rust.push_str(")) }");
        }
        ExprKind::DynamicTupleSet(call) => {
            let (first, second) = if call.zero_based {
                (("_tuple", &call.tuple), ("_index", &call.index))
            } else {
                (("_index", &call.index), ("_tuple", &call.tuple))
            };
            rust.push_str("{ ");
            for (name, operand) in [first, second] {
                write!(rust, "let {name} = ").unwrap();
                expression(operand, indices, rust, line, mappings, representation);
                rust.push_str("; ");
            }
            rust.push_str("let _value = ");
            expression(&call.value, indices, rust, line, mappings, representation);
            let update = tuple_set::dynamic(call, expr.ty, representation);
            write!(rust, "; {update} }}").unwrap();
        }
        ExprKind::DynamicTupleElement {
            tuple,
            index,
            actor_arguments,
        } => {
            rust.push_str("{ let _tuple = ");
            expression(tuple, indices, rust, line, mappings, representation);
            rust.push_str("; let _index = ");
            expression(index, indices, rust, line, mappings, representation);
            let position = integer_option("_index", "usize", representation);
            let error = |variant: &str| {
                bif_error(
                    expr,
                    "element",
                    variant,
                    *actor_arguments,
                    |arguments| {
                        let shapes = representation.shapes;
                        let element =
                            list_element(arguments, shapes).expect("BIF arguments have an element");
                        let one_based = if representation.bigint {
                            "integer_binary(BinaryOp::Add, _index.clone(), Integer::Small(1))?"
                        } else {
                            "(_index + 1)"
                        };
                        let position = shapes.convert(one_based, Type::Integer, element);
                        let argument = shapes.convert("_tuple.clone()", tuple.ty, element);
                        format!("{position}, {argument}")
                    },
                    representation,
                )
            };
            let read = tuple_element_at("&_tuple", tuple.ty, expr.ty, &error, representation);
            write!(rust, "; let _position = {position}; {read} }}").unwrap();
        }
        ExprKind::ListAccess(operation, value) => {
            rust.push_str("{ let _list = ");
            expression(value, indices, rust, line, mappings, representation);
            let error = "RuntimeError::NonemptyList";
            let located = located_builtin(expr, error, &["_list"], representation);
            // The error needs the whole list, so reading must not move it.
            let list = if located.is_some() {
                "(&_list)"
            } else {
                "_list"
            };
            let error = located.as_deref().unwrap_or(error);
            let outcome = list_access(list, value.ty, expr.ty, *operation, error, representation);
            write!(rust, "; {outcome} }}").unwrap();
        }
        ExprKind::ListEndpoint {
            end,
            empty,
            list,
            default,
        } => {
            let shapes = representation.shapes;
            rust.push_str("{ let _list = ");
            expression(list, indices, rust, line, mappings, representation);
            rust.push_str("; ");
            let fallback = match empty {
                ListFallback::Nil => shapes.convert("\"nil\"", Type::ATOM, expr.ty),
                ListFallback::Default => {
                    let value = default.as_ref().expect("explicit default");
                    write!(
                        rust,
                        "let _fallback: {} = ",
                        representation.rust_type(value.ty)
                    )
                    .unwrap();
                    expression(value, indices, rust, line, mappings, representation);
                    rust.push_str("; ");
                    shapes.convert("_fallback", value.ty, expr.ty)
                }
                ListFallback::Raise => {
                    let item = match end {
                        ListEnd::First => "first",
                        ListEnd::Last => "last",
                    };
                    let place = placed(expr, representation).unwrap_or_default();
                    format!(
                        "return Err(RuntimeError::RaisedArgument(b\"attempted to get the {item} element of an empty list\".to_vec()){place})"
                    )
                }
            };
            let read = list_endpoint("_list", list.ty, expr.ty, *end, *empty, &fallback, shapes);
            write!(rust, "{read} }}").unwrap();
        }
        ExprKind::BinaryCopy(binary, None) => {
            rust.push_str("{ let _binary = ");
            expression(binary, indices, rust, line, mappings, representation);
            let copy = references::variants(
                "&_binary",
                binary.ty,
                "_value",
                representation.shapes,
                |value, ty| {
                    match ty {
                        Type::Binary => format!("binary_copy_once(Some(({value}).as_bytes()))"),
                        Type::Bitstring => format!(
                            "{{ let view = ({value}).bit_view(); if view.bits.is_multiple_of(8) {{
                                binary_copy_once(Some(view.binary_slice(0, view.bits).as_bytes()))
                            }} else {{
                                Err(RuntimeError::BifArgument(\"  * 1st argument: is a bitstring (expected a binary)\\n\"))
                            }} }}"
                        ),
                        _ => "binary_copy_once(None)".into(),
                    }
                },
            );
            let body = format!("({copy})?");
            let body = located_body(expr, &["_binary"], body, representation);
            write!(rust, "; {body} }}").unwrap();
        }
        ExprKind::BinaryCopy(binary, Some(count)) => {
            rust.push_str("{ let _binary = ");
            expression(binary, indices, rust, line, mappings, representation);
            rust.push_str("; let _count = ");
            expression(count, indices, rust, line, mappings, representation);
            let narrow = if representation.bigint {
                "binary_copy_big_count"
            } else {
                "binary_copy_count"
            };
            let names = ["_binary", "_count"];
            if located_builtin(expr, "error", &names, representation).is_some() {
                let body = format!("binary_copy(_binary.clone(), {narrow}(_count.clone())?)?");
                let body = located_body(expr, &names, body, representation);
                write!(rust, "; {body} }}").unwrap();
            } else {
                write!(rust, "; binary_copy(_binary, {narrow}(_count)?)? }}").unwrap();
            }
        }
        ExprKind::ListAppend(left, right) => {
            let shapes = representation.shapes;
            rust.push_str("{ let _left = ");
            case::operand(left, indices, rust, line, mappings, representation);
            rust.push_str("; let _right = ");
            case::operand(right, indices, rust, line, mappings, representation);
            rust.push_str("; ");
            rust.push_str(&append::unless_nothing(left.ty, right.ty, expr.ty, shapes));
            rust.push_str("{ let mut _items = Vec::new(); ");
            if let Some(element) = list_element(expr.ty, shapes) {
                collect_list_items(rust, "&_left", left.ty, element, false, representation);
                if !shapes.same_repr(right.ty, expr.ty) {
                    collect_list_items(rust, "&_right", right.ty, element, false, representation);
                }
            }
            if shapes.same_repr(right.ty, expr.ty) {
                rust.push_str("_right.prepend(_items.into_iter()) } }");
            } else {
                rust.push_str("List::from_values(_items.into_iter()) } }");
            }
        }
        ExprKind::ListAppendTail {
            left,
            right,
            element,
            layouts,
        } => {
            let shapes = representation.shapes;
            rust.push_str("{ let _left = ");
            case::operand(left, indices, rust, line, mappings, representation);
            write!(
                rust,
                "; let _right: {} = ",
                representation.rust_type(right.ty)
            )
            .unwrap();
            expression(right, indices, rust, line, mappings, representation);
            rust.push_str("; ");
            rust.push_str(&append::unless_nothing(left.ty, right.ty, expr.ty, shapes));
            rust.push_str("{ let mut _items = Vec::new(); ");
            collect_list_items(rust, "&_left", left.ty, *element, false, representation);
            let empty = shapes.convert("_right", right.ty, expr.ty);
            write!(
                rust,
                "if _items.is_empty() {{ {empty} }} else {{ let items = _items; "
            )
            .unwrap();
            if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(right.ty) {
                rust.push_str("match _right { ");
                for (index, (&member, &layout)) in members.iter().zip(layouts).enumerate() {
                    let result = append_tail(member, layout, expr.ty, shapes);
                    write!(rust, "Shape{id}::V{index}(_right) => {result}, ").unwrap();
                }
                rust.push('}');
            } else {
                rust.push_str(&append_tail(right.ty, layouts[0], expr.ty, shapes));
            }
            rust.push_str(" } } }");
        }
        ExprKind::ListFlatten { list, tail } => {
            let shapes = representation.shapes;
            rust.push_str("{ let _list = ");
            expression(list, indices, rust, line, mappings, representation);
            rust.push_str("; ");
            if let Some(tail) = tail {
                rust.push_str("let _tail = ");
                expression(tail, indices, rust, line, mappings, representation);
                rust.push_str("; ");
            }
            rust.push_str("let mut _items = Vec::new(); ");
            if let Some(element) = list_element(expr.ty, shapes) {
                collect_list_items(rust, "&_list", list.ty, element, true, representation);
            }
            if let Some(tail) = tail {
                rust.push_str("let items = _items; ");
                let prepend = list_prepend("_tail", tail.ty, expr.ty, shapes);
                write!(rust, "{prepend} }}").unwrap();
            } else {
                rust.push_str("List::from_values(_items.into_iter()) }");
            }
        }
        ExprKind::WidenImproperList(value) => {
            let mut output = String::new();
            expression(value, indices, &mut output, line, mappings, representation);
            rust.push_str(
                &representation
                    .shapes
                    .widen_argument(&output, value.ty, expr.ty),
            );
        }
        ExprKind::RecursiveList(value) => {
            let Some(Shape::RecursiveList(leaf)) = representation.shapes.get(expr.ty) else {
                unreachable!("the recursive result has a recursive list type");
            };
            rust.push_str("{ let _list = ");
            expression(value, indices, rust, line, mappings, representation);
            let converted = recursive_list("&_list", value.ty, *leaf, false, representation.shapes);
            write!(rust, "; {converted} }}").unwrap();
        }
        ExprKind::ListDuplicate(item, count) => {
            rust.push_str("{ let _item = ");
            expression(item, indices, rust, line, mappings, representation);
            rust.push_str("; let _number = ");
            expression(count, indices, rust, line, mappings, representation);
            rust.push_str(signed_offset(representation.bigint));
            let failure = builtin_function_clause("List.duplicate/2");
            write!(rust, "if _negative {{ return Err({failure}); }} let _count = _offset.map_err(|_| RuntimeError::SystemLimit)?; List::from_values(std::iter::repeat_n(_item, _count)) }}").unwrap();
        }
        ExprKind::ListSequence {
            operation,
            list,
            index,
            element,
            hit,
            origin,
        } => {
            rust.push_str("{ let _list = ");
            expression(list, indices, rust, line, mappings, representation);
            if let Some(index) = index {
                rust.push_str("; let _number = ");
                expression(index, indices, rust, line, mappings, representation);
                rust.push_str(signed_offset(representation.bigint));
                rust.push_str("let _offset = _offset.unwrap_or(usize::MAX); ");
            } else {
                rust.push_str("; ");
            }
            let start = rust.len();
            let read = list_sequence(
                *operation,
                list.ty,
                *element,
                *hit,
                expr.ty,
                representation,
                origin.as_ref().map(|origin| (origin, &expr.span)),
            );
            write!(rust, "{read} }}").unwrap();
            if matches!(operation, ListOperation::Min | ListOperation::Max) {
                place_rest(rust, start, expr, representation);
            }
        }
        ExprKind::ListIntegerKeySort(list) => {
            rust.push_str("{ let _source = ");
            expression(list, indices, rust, line, mappings, representation);
            rust.push_str("; let mut _sorted: Vec<_> = _source.iter().cloned().collect(); ");
            if representation.bigint {
                rust.push_str(concat!(
                    "_sorted.sort_by(|left, right| match (&left.0, &right.0) { ",
                    "(Integer::Small(left), Integer::Small(right)) => left.cmp(right), ",
                    "(left, right) => left.as_big().cmp(&right.as_big()), }); "
                ));
            } else {
                rust.push_str("_sorted.sort_by_key(|entry| entry.0); ");
            }
            rust.push_str("List::from_values(_sorted.into_iter()) }");
        }
        ExprKind::Variable(binding) => {
            let place = optional_guard_place(*binding, representation);
            let moved = place.is_none() && moves::is_moved(expr);
            if let Some(place) = place {
                rust.push_str(&place);
            } else {
                write!(rust, "v{binding}").unwrap();
            }
            if needs_clone(expr.ty, representation) && !moved {
                rust.push_str(".clone()");
            }
        }
        ExprKind::CaseValue { subject, steps } => {
            if steps.is_empty()
                && let Some(parameter) = moves::subject_move(*subject)
            {
                rust.push_str(&parameter);
                return;
            }
            rust.push_str(&match_value(*subject, steps, representation));
            // A segment slice already produces an owned value.
            if needs_clone(expr.ty, representation)
                && !matches!(steps.last(), Some(MatchStep::Slice { .. }))
                && !moves::is_moved(expr)
            {
                rust.push_str(".clone()");
            }
        }
        ExprKind::BitLengthCheck { value, width } => {
            rust.push_str("if ");
            let start = rust.len();
            borrow_bit_subject(value, false, indices, rust, line, mappings, representation);
            let bits = view::bits(&rust.split_off(start));
            write!(
                rust,
                "{bits} == {} {{ \"true\" }} else {{ \"false\" }}",
                bit_position(*width)
            )
            .unwrap();
        }
        ExprKind::BitLiteralCheck {
            value,
            offset,
            bytes,
        } => {
            rust.push_str("if ");
            let start = rust.len();
            borrow_bit_subject(value, true, indices, rust, line, mappings, representation);
            let view = view::open(&rust.split_off(start));
            write!(
                rust,
                "{view}.matches({}, &{bytes:?}) {{ \"true\" }} else {{ \"false\" }}",
                bit_position(*offset)
            )
            .unwrap();
        }
        ExprKind::BitPopulation(value) => {
            assert!(representation.bigint);
            rust.push_str("Integer::from_usize((");
            expression(value, indices, rust, line, mappings, representation);
            rust.push_str(").bit_view().count_ones())");
        }
        ExprKind::BitSize {
            value,
            in_bytes,
            actor_arguments,
        } => {
            rust.push_str("{ let _bit_input = ");
            expression(value, indices, rust, line, mappings, representation);
            rust.push_str("; ");
            if representation.bigint {
                rust.push_str("Integer::Small(");
            }
            let error = || {
                bif_error(
                    expr,
                    if *in_bytes { "byte_size" } else { "bit_size" },
                    "BitSizeType",
                    *actor_arguments,
                    |_| "_bit_input.clone()".into(),
                    representation,
                )
            };
            if !representation
                .shapes
                .alternatives(&value.ty)
                .iter()
                .any(|ty| ty.is_bit_sequence())
            {
                write!(rust, "Err::<usize, _>({})?", error()).unwrap();
            } else if let (Repr::Shape(id), Some(Shape::Union(members))) =
                representation.shapes.layout(value.ty)
                && members.iter().any(|ty| !ty.is_bit_sequence())
            {
                rust.push_str("(match &_bit_input { ");
                for (index, _) in members
                    .iter()
                    .enumerate()
                    .filter(|(_, ty)| ty.is_bit_sequence())
                {
                    write!(
                        rust,
                        "Shape{id}::V{index}(_value) => _value.bit_view().bits, "
                    )
                    .unwrap();
                }
                let error = error();
                write!(rust, "_ => return Err({error}), }})").unwrap();
            } else {
                rust.push_str("_bit_input.bit_view().bits");
            }
            if *in_bytes {
                rust.push_str(".div_ceil(8)");
            }
            rust.push_str(" as i64");
            if representation.bigint {
                rust.push(')');
            }
            rust.push_str(" }");
        }
        ExprKind::BinaryPart {
            args,
            actor_arguments,
        } => {
            rust.push_str("{ ");
            for (index, arg) in args.iter().enumerate() {
                write!(rust, "let _part_{index} = ").unwrap();
                expression(arg, indices, rust, line, mappings, representation);
                rust.push_str("; ");
            }
            let subject = args[0].ty;
            let input = if !representation
                .shapes
                .alternatives(&subject)
                .iter()
                .any(|ty| ty.is_binary())
            {
                "None".into()
            } else if let (Repr::Shape(id), Some(Shape::Union(members))) =
                representation.shapes.layout(subject)
            {
                let binary = members
                    .iter()
                    .position(|member| member.is_binary())
                    .expect("validated binary_part subject");
                format!(
                    "match &_part_0 {{ Shape{id}::V{binary}(binary) => Some(binary), _ => None }}"
                )
            } else {
                "Some(&_part_0)".into()
            };
            let pair = args.len() == 2;
            let (start, len) = if pair {
                ("_part_1.0", "_part_1.1")
            } else {
                ("_part_1", "_part_2")
            };
            if representation.bigint {
                write!(rust, "binary_part({input}, narrow_binary_position(&{start}), narrow_binary_length(&{len}), {pair})").unwrap();
            } else {
                write!(
                    rust,
                    "binary_part({input}, Some({start}), Some({len}), {pair})"
                )
                .unwrap();
            }
            let error = located_bif_error(
                expr,
                "binary_part",
                "error".into(),
                *actor_arguments,
                |arguments| {
                    let shapes = representation.shapes;
                    let element =
                        list_element(arguments, shapes).expect("BIF arguments have an element");
                    args.iter()
                        .enumerate()
                        .map(|(index, arg)| {
                            shapes.convert(&format!("_part_{index}.clone()"), arg.ty, element)
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
                },
                representation,
            );
            if error != "error" {
                write!(rust, ".map_err(|error| {error})").unwrap();
            }
            rust.push_str("? }");
        }
        ExprKind::Case { .. } => case::emit(expr, indices, rust, line, mappings, representation),
        ExprKind::TryAfter {
            body,
            cleanup,
            on_error,
        } => {
            rust.push_str("{ let _attempt = ");
            emit_protected(body, indices, rust, line, mappings, representation);
            rust.push_str("; ");
            if !*on_error && cleanup.diverges() {
                // Its error replaces whatever the body did.
                expression(cleanup, indices, rust, line, mappings, representation);
                return rust.push_str(" }");
            }
            if *on_error {
                rust.push_str("if _attempt.is_err() { ");
            }
            rust.push_str("let _ = ");
            expression(cleanup, indices, rust, line, mappings, representation);
            rust.push_str(if *on_error { "; } " } else { "; " });
            // The protected region returns a Result even when only the error
            // arm is reachable. Preserve divergence through the cleanup.
            rust.push_str(if body.diverges() {
                "_attempt?; unreachable!(\"diverging protected body returned\") }"
            } else {
                "_attempt? }"
            });
        }
        ExprKind::TryHandle {
            body,
            success,
            rescues,
            caught,
        } => {
            rust.push_str("{ match ");
            emit_protected(body, indices, rust, line, mappings, representation);
            if let Some(success) = success {
                rust.push_str(" { Ok(_try_value) => ");
                emit_rescue_result(
                    success,
                    expr.ty,
                    indices,
                    rust,
                    line,
                    mappings,
                    representation,
                );
            } else {
                rust.push_str(" { Ok(_) => unreachable!(\"nonreturning try body\")");
            }
            rust.push_str(", Err(_try_error) => { ");
            let mut transfer_count = 0;
            let mut error = None;
            for (rule, handler) in caught {
                let kind = match rule {
                    CatchReason::Transfer(kind) => kind,
                    CatchReason::Error(layout) => {
                        error = Some((layout, handler));
                        continue;
                    }
                };
                transfer_count += 1;
                let ExprKind::Case { subjects, .. } = &handler.kind else {
                    unreachable!("catch handlers match a transfer reason");
                };
                let reason =
                    caught_value(subjects.last().expect("catch reason").ty, representation);
                let variant = transfer_variant(*kind);
                write!(rust, "if let RuntimeError::{variant}(TransferReason(_reason)) = _try_error.source_error() {{ let _try_reason = {reason}; ").unwrap();
                emit_rescue_result(
                    handler,
                    expr.ty,
                    indices,
                    rust,
                    line,
                    mappings,
                    representation,
                );
                rust.push_str(" } else { ");
            }
            rust.push_str("match _try_error.class() { ");
            for rescue in rescues {
                if let Some(classes) = &rescue.classes {
                    let raw_erlang = rescue.binding.is_none()
                        && classes.iter().any(|class| class == "ErlangError");
                    let classes: Vec<_> =
                        classes.iter().map(|class| format!("{class:?}")).collect();
                    let pattern = classes.join(" | ");
                    if rescue.raw_only {
                        write!(
                            rust,
                            "Some({pattern}) if _try_error.has_raw_erlang_reason() => "
                        )
                        .unwrap();
                    } else if raw_erlang {
                        write!(
                            rust,
                            "Some(_class) if matches!(_class, {pattern}) || _try_error.has_raw_erlang_reason() => "
                        )
                        .unwrap();
                    } else {
                        write!(rust, "Some({pattern}) => ").unwrap();
                    }
                } else {
                    rust.push_str("Some(_) => ");
                }
                if let Some(binding) = &rescue.binding {
                    let ty = representation.rust_type(binding.ty);
                    if let RescueMessage::ExceptionStruct = binding.message {
                        let value = exception::rescued(binding.ty, representation);
                        write!(rust, "{{ let v{}: {ty} = {value}; ", binding.version).unwrap();
                    }
                    if binding.mixed_native.is_some() {
                        let raised = exception::rescued(binding.ty, representation);
                        write!(rust, "{{ let v{}: {ty} = if matches!(_try_error.source_error(), RuntimeError::Exception(_)) {{ {raised} }} else ",binding.version).unwrap();
                    }
                    let message = match binding.message {
                        RescueMessage::ExceptionStruct => "",
                        RescueMessage::Raised => {
                            rust.push_str("{ let (RuntimeError::Raised(bytes) | RuntimeError::ExplicitRuntime(bytes)) = _try_error.source_error() else { unreachable!(\"RuntimeError has a message\") }; ");
                            "Binary::from_buffer(bytes.clone())"
                        }
                        RescueMessage::Arithmetic => {
                            rust.push_str("{ ");
                            if representation.owned_binary {
                                "Binary::Literal(ARITHMETIC_ERROR_MESSAGE.as_bytes())"
                            } else {
                                "ARITHMETIC_ERROR_MESSAGE.as_bytes()"
                            }
                        }
                        RescueMessage::EmptyEnumeration => {
                            rust.push_str("{ ");
                            if representation.owned_binary {
                                "Binary::Literal(EMPTY_ENUMERATION_MESSAGE.as_bytes())"
                            } else {
                                "EMPTY_ENUMERATION_MESSAGE.as_bytes()"
                            }
                        }
                        RescueMessage::Argument => {
                            rust.push_str("{ ");
                            "Binary::from_buffer(_try_error.argument_message())"
                        }
                        RescueMessage::UnicodeConversion {
                            binary,
                            charlist,
                            includes_raised,
                        } => {
                            let value = exception::rescued_unicode_conversion(
                                binding.ty,
                                binary,
                                charlist,
                                includes_raised,
                                representation,
                            );
                            write!(rust, "{{ let v{}: {ty} = {value}; ", binding.version).unwrap();
                            ""
                        }
                        RescueMessage::SystemLimit => {
                            rust.push_str("{ ");
                            "Binary::from_buffer(_try_error.system_limit_message())"
                        }
                        RescueMessage::RegexCompile => {
                            rust.push_str("{ ");
                            "Binary::from_buffer(_try_error.regex_compile_message())"
                        }
                        RescueMessage::Erlang(original) => {
                            let payload = match_exception_value(original, representation);
                            let atom = representation.shapes.convert("_atom", Type::ATOM, original);
                            write!(rust, r#"{{ let _original = match _try_error.source_error() {{
                                RuntimeError::TypedErlang(_term) => {payload},
                                _ => {{ let Some(_atom) = _try_error.raw_atom_reason() else {{ return Err(_try_error); }}; {atom} }}
                            }}; "#).unwrap();
                            "_original, \"nil\""
                        }
                        RescueMessage::CondClause => {
                            rust.push_str("{ ");
                            ""
                        }
                        RescueMessage::FunctionClause {
                            native,
                            includes_raised,
                        } => {
                            let value = exception::rescued_function_clause(
                                binding.ty,
                                native,
                                includes_raised,
                                representation,
                            );
                            write!(rust, "{{ let v{}: {ty} = {value}; ", binding.version).unwrap();
                            ""
                        }
                        RescueMessage::EnumerableAtom => {
                            rust.push_str("{ let RuntimeError::EnumerableAtom(_atom) = _try_error.source_error() else { return Err(_try_error); }; ");
                            enumerable_error_fields(representation)
                        }
                        RescueMessage::UndefinedFunction => {
                            let fallback = if representation.traced_atom {
                                r#".or_else(|| _try_error.traced_identity("undef"))"#
                            } else {
                                ""
                            };
                            write!(rust,"{{ let Some((_module, _name, _arity)) = _try_error.undefined_function_info().map(|(m,f,a)| (m,f,Some(a))){fallback} else {{ return Err(_try_error); }}; ").unwrap();
                            let arity = exception::rescue_arity(
                                binding.mixed_native.unwrap_or(binding.ty),
                                representation,
                            );
                            write!(rust, "let _arity = {arity}; ").unwrap();
                            "_arity, _name, \"nil\", _module, \"nil\""
                        }
                        RescueMessage::BadArity {
                            term,
                            function,
                            args,
                        } => {
                            rust.push_str("{ let RuntimeError::BadArity(failure) = _try_error.source_error() else { return Err(_try_error); }; let Some(_term) = failure.term.as_ref() else { return Err(_try_error); }; ");
                            let value = match_exception_value(term, representation);
                            let args =
                                project(term, &Projection::TupleElement(1), args, representation);
                            let function = project(
                                term,
                                &Projection::TupleElement(0),
                                function,
                                representation,
                            );
                            write!(rust, "let _product = &({value}); let _args = {args}; let _function = {function}; ").unwrap();
                            "_args, _function"
                        }
                        RescueMessage::KeyError {
                            key,
                            term,
                            update_keys,
                            missing_pairs,
                            native,
                            includes_raised,
                        } => {
                            // A body that also raises KeyError structs binds
                            // the raised value as it was raised.
                            if includes_raised {
                                let raised = exception::rescued(binding.ty, representation);
                                write!(rust, "{{ let v{}: {ty} = if matches!(_try_error.source_error(), RuntimeError::KeyStruct(_)) {{ {raised} }} else {{ ", binding.version).unwrap();
                            }
                            rust.push_str(
                                "{ let (_key, _term) = match _try_error.source_error() { ",
                            );
                            if let Some(update_keys) = update_keys {
                                let value = match_exception_value(update_keys, representation);
                                let key = representation.shapes.convert(&value, update_keys, key);
                                let term =
                                    representation.shapes.convert("\"nil\"", Type::ATOM, term);
                                write!(rust, "RuntimeError::TypedMatchException {{ term: _term, .. }} => ({key}, {term}), ").unwrap();
                            }
                            if let Some(pairs) = missing_pairs {
                                let value = match_exception_value(pairs, representation);
                                let key = project(
                                    pairs,
                                    &Projection::TupleElement(0),
                                    key,
                                    representation,
                                );
                                let term = project(
                                    pairs,
                                    &Projection::TupleElement(1),
                                    term,
                                    representation,
                                );
                                write!(rust, "RuntimeError::MapKey {{ payload: Some(_term), .. }} | RuntimeError::MapLookup {{ payload: Some(_term), .. }} => {{ let _product = &({value}); ({key}, {term}) }}, ").unwrap();
                            }
                            rust.push_str("_ => return Err(_try_error), }; ");
                            if includes_raised {
                                let value = representation.shapes.convert(
                                    "crate::ExnShared::new((\"true\", _key, \"nil\", _term))",
                                    native,
                                    binding.ty,
                                );
                                write!(rust, "{value} }} }}; ").unwrap();
                                ""
                            } else {
                                "_key, \"nil\", _term"
                            }
                        }
                        RescueMessage::MatchException(term) | RescueMessage::BadBoolean(term) => {
                            let (pattern, fields) = match binding.message {
                                RescueMessage::BadBoolean(_) => {
                                    ("TypedBadBoolean(_operator, _term)", "*_operator, _term")
                                }
                                _ => ("TypedMatchException { term: _term, .. }", "_term"),
                            };
                            write!(rust, "{{ let RuntimeError::{pattern} = _try_error.source_error() else {{ return Err(_try_error); }}; ").unwrap();
                            let value = match_exception_value(term, representation);
                            write!(rust, "let _term = {value}; ").unwrap();
                            fields
                        }
                    };
                    if !matches!(
                        binding.message,
                        RescueMessage::ExceptionStruct
                            | RescueMessage::FunctionClause { .. }
                            | RescueMessage::UnicodeConversion { .. }
                            | RescueMessage::KeyError {
                                includes_raised: true,
                                ..
                            }
                    ) {
                        let native = format!("crate::ExnShared::new((\"true\", {message}))");
                        if let Some(source) = binding.mixed_native {
                            let value = representation.shapes.convert(&native, source, binding.ty);
                            write!(rust, "{value} }}; ").unwrap();
                        } else {
                            write!(rust, "let v{}: {ty} = {native}; ", binding.version).unwrap();
                        }
                    }
                }
                let release = clause_report::is_kept(rescue.classes.as_deref());
                if release {
                    rust.push_str("{ ");
                    rust.push_str(clause_report::release(&rescue.body, representation));
                }
                emit_rescue_result(
                    &rescue.body,
                    expr.ty,
                    indices,
                    rust,
                    line,
                    mappings,
                    representation,
                );
                if release {
                    rust.push_str(" }");
                }
                if rescue.binding.is_some() {
                    rust.push_str(" }");
                }
                rust.push_str(", ");
            }
            if let Some((layout, handler)) = error {
                let reason = layout::before_else(catch_error_reason(layout, representation));
                write!(
                    rust,
                    "_ => {{ let Some(_try_reason) = {reason} else {{ return Err(_try_error); }}; "
                )
                .unwrap();
                emit_rescue_result(
                    handler,
                    expr.ty,
                    indices,
                    rust,
                    line,
                    mappings,
                    representation,
                );
                rust.push_str(" }, }");
            } else {
                rust.push_str("_ => return Err(_try_error), }");
            }
            rust.push_str(&" }".repeat(transfer_count));
            rust.push_str(" }, } }");
        }
        ExprKind::Block(items) => {
            // Rust needs no marker after an item that leaves by itself.
            let items = match items.as_slice() {
                [items @ .., last]
                    if matches!(last.kind, ExprKind::Unreachable)
                        && items.last().is_some_and(TypedExpr::diverges) =>
                {
                    items
                }
                items => items,
            };
            // These have braces of their own.
            if let [only] = items
                && matches!(only.kind, ExprKind::Block(_) | ExprKind::MapField { .. })
            {
                return expression(only, indices, rust, line, mappings, representation);
            }
            rust.push_str("{ ");
            if let Some((last, prefix)) = items.split_last() {
                block_prefix(prefix, indices, rust, line, mappings, representation);
                let start = rust.len();
                expression(last, indices, rust, line, mappings, representation);
                case::ungroup(rust, start);
            } else {
                rust.push_str("\"nil\"");
            }
            rust.push_str(" }");
        }
        ExprKind::Call(id, args) => {
            let path = representation.caller_arg(id, expr);
            let caller = representation
                .warning_callers
                .map(|sites| time_warnings::caller(sites, expr));
            let boxed = representation.boxed_futures.contains(id);
            let client = representation
                .suspending
                .contains(id)
                .then(|| representation.client_frames.get(&actor_frames::site(expr)))
                .flatten();
            if let Some(origin) = client {
                let frame = source_frame(origin, &expr.span, representation);
                if boxed {
                    write!(rust,"actor_runtime::gen_server::CALL_PATH.scope(actor_runtime::gen_server::nested_call_path(_actor, &{frame}), ").unwrap();
                } else {
                    write!(rust, "actor_runtime::gen_server::nested(_actor, &{frame}, ").unwrap();
                }
            }
            if boxed {
                rust.push_str("Box::pin(");
            }
            let prefix = if representation.in_message {
                message_inspection::FUNCTION_PREFIX
            } else if caller.is_some() || path.is_some() {
                "exn_with_caller"
            } else {
                "exn"
            };
            write!(rust, "{prefix}_{}(", indices[id]).unwrap();
            for (index, arg) in args.iter().enumerate() {
                if let Some(caller) = caller
                    && index + 1 == args.len()
                    && time_warnings::system_helper(id)
                {
                    rust.push_str(caller);
                } else {
                    let start = rust.len();
                    call_argument(
                        arg,
                        id,
                        index,
                        indices,
                        rust,
                        line,
                        mappings,
                        representation,
                    );
                    case::ungroup(rust, start);
                }
                rust.push_str(", ");
            }
            if representation.actor_context {
                rust.push_str("_actor");
                if caller.is_some() || path.is_some() {
                    rust.push_str(", ");
                }
            }
            if let Some(caller) = caller {
                rust.push_str(caller);
                if path.is_some() {
                    rust.push_str(", ");
                }
            }
            if let Some(path) = path {
                rust.push_str(&path);
            }
            if boxed {
                rust.push(')');
            }
            if client.is_some() {
                rust.push(')');
            }
            rust.push_str(if representation.suspending.contains(id) {
                ").await"
            } else {
                ")"
            });
            if let Some(origin) = representation.actor_frames.get(&actor_frames::site(expr)) {
                let frame = source_frame(origin, &expr.span, representation);
                write!(rust, ".map_err(|error| error.with_source_frame({frame}))").unwrap();
            }
            rust.push('?');
        }
        ExprKind::TailCall { .. } => {
            tail::transfer(expr, indices, rust, line, mappings, representation);
        }
        ExprKind::InspectScalar(value) => {
            rust.push_str("{ let _inspected = ");
            let start = rust.len();
            expression(value, indices, rust, line, mappings, representation);
            case::ungroup(rust, start);
            let printed = inspect_scalar("_inspected", value.ty, representation.shapes);
            write!(rust, "; {printed} }}").unwrap();
        }
        ExprKind::FlattenInspectionDocument {
            value,
            layout,
            width,
        } => {
            rust.push_str("{ let document = &(");
            expression(value, indices, rust, line, mappings, representation);
            if matches!(layout, crate::analysis::InspectionDocumentLayout::Group(_)) {
                write!(rust, "); let mut out = ValueInspection::new(usize::MAX, usize::MAX, {width:?}, InspectModes::default(), &[], \"\", None); ").unwrap();
                inspect::append_document(rust, layout, "out.text");
                rust.push_str("Binary::from_buffer(out.finish()) }");
            } else {
                rust.push_str("); let mut bytes = Vec::new(); ");
                inspect::append_document(rust, layout, "bytes");
                rust.push_str("Binary::from_buffer(bytes) }");
            }
        }
        ExprKind::CustomInspectInput => rust.push_str("(*value).clone()"),
        ExprKind::CustomInspectLimit => rust.push_str(if representation.bigint {
            "Integer::from_usize(out.remaining)"
        } else {
            "i64::try_from(out.remaining).expect(\"finite inspection limit\")"
        }),
        ExprKind::InspectValue {
            value,
            limit,
            printable_limit,
            width,
            modes,
            colors,
            reset_color,
            custom,
            sorted_maps,
        } => {
            rust.push_str("{ let _inspected = ");
            let start = rust.len();
            expression(value, indices, rust, line, mappings, representation);
            case::ungroup(rust, start);
            let name = inspect::function(representation.shapes.repr(value.ty));
            let styles = format!(
                "InspectModes {{ radix: InspectRadix::{:?}, binaries: InspectBinaries::{:?}, charlists: InspectCharlists::{:?} }}",
                modes.radix, modes.binaries, modes.charlists
            );
            let colors = colors
                .iter()
                .map(|(kind, text)| format!("(InspectColor::{kind:?}, {text:?})"))
                .collect::<Vec<_>>()
                .join(", ");
            let site = custom.as_ref().map(|dispatch| dispatch.site);
            let actor = if site.is_some() && representation.actor_context {
                "_out.actor = Some(_actor); "
            } else {
                ""
            };
            write!(rust, "; let mut _out = ValueInspection::new({limit}, {printable_limit}, {width:?}, {styles}, &[{colors}], {reset_color:?}, {site:?}); _out.sort_maps = {sorted_maps}; {actor}{name}(&mut _out, &_inspected); Binary::from_buffer(_out.finish()) }}").unwrap();
        }
        ExprKind::ExceptionMessage { exception, call } => {
            rust.push_str("{ let _exception = ");
            expression(exception, indices, rust, line, mappings, representation);
            rust.push_str("; match { let _try_value = _exception.clone(); ");
            emit_protected(call, indices, rust, line, mappings, representation);
            let inspected = case::value_text("&_exception", exception.ty, representation);
            // A result that is not a binary is described as Exception.message/1
            // describes it.
            let message = if call.ty.is_binary() {
                "_message".to_owned()
            } else {
                let bytes = exception::binary_of("&_message", call.ty, representation);
                let result = case::value_text("&_message", call.ty, representation);
                format!(
                    "match {bytes} {{ Some(_bytes) => Binary::from_buffer(_bytes), None => Binary::from_buffer(format!(\"got {{}} while retrieving Exception.message/1 for {{}} (expected a string)\", {result}, {inspected}).into_bytes()) }}"
                )
            };
            write!(
                rust,
                " }} {{ Ok(_message) => {message}, Err(_error) => Binary::from_buffer(ExceptionMessageFailure::from(_error).describe(&({inspected})).into_bytes()) }} }}"
            ).unwrap();
        }
        ExprKind::BuiltinExceptionMessage(message, value) => {
            rust.push_str("{ let _exception = ");
            expression(value, indices, rust, line, mappings, representation);
            let bytes = exception::builtin_message(*message, "_exception", representation);
            write!(rust, "; Binary::from_buffer({bytes}) }}").unwrap();
        }
        ExprKind::KeyExceptionMessage {
            exception,
            key: (key, key_type),
            term: (term, term_type),
            message: (message, message_type),
        } => {
            rust.push_str("{ let _exception = ");
            expression(exception, indices, rust, line, mappings, representation);
            let key = case::value_text(&format!("&_exception.{key}"), *key_type, representation);
            let term = case::term_text(&format!("&_exception.{term}"), *term_type, representation);
            let message = exception::binary_of(
                &format!("&_exception.{message}"),
                *message_type,
                representation,
            );
            write!(
                rust,
                "; Binary::from_buffer(({message}).unwrap_or_else(|| key_error_message_in(&({key}), &({term})).into_bytes())) }}"
            )
            .unwrap();
        }
        ExprKind::FunctionClauseMessage {
            exception,
            fields: [module, name, arity, args],
        } => {
            rust.push_str("{ let _exception = ");
            expression(exception, indices, rust, line, mappings, representation);
            let arity_text = exception::arity_text(
                &format!("_exception.{arity}"),
                exception::arity_field(exception.ty, representation),
                representation,
            );
            write!(rust, r#"; if _exception.{args} != "nil" {{
                return Err(RuntimeError::RaisedArgument(b"function clause message requires a normalized exception".to_vec()));
            }}
            Binary::from_buffer(function_clause_message(_exception.{module}, _exception.{name},
                &{arity_text}).into_bytes()) }}"#).unwrap();
        }
        ExprKind::Puts(value, channel, newline) => {
            if let (Repr::Shape(id), Some(Shape::Union(members))) =
                representation.shapes.layout(value.ty)
            {
                rust.push_str("(match ");
                expression(value, indices, rust, line, mappings, representation);
                rust.push_str(" { ");
                for (index, ty) in members.iter().enumerate() {
                    let function =
                        puts_function(*channel, representation.shapes.repr(*ty), *newline);
                    let suffix = if representation.owned_binary && ty.is_binary() {
                        ".as_bytes()"
                    } else {
                        ""
                    };
                    write!(
                        rust,
                        "Shape{id}::V{index}(member) => {function}(member{suffix}), "
                    )
                    .unwrap();
                }
                rust.push_str("})?");
            } else {
                write!(
                    rust,
                    "{}(",
                    puts_function(*channel, representation.shapes.repr(value.ty), *newline)
                )
                .unwrap();
                expression(value, indices, rust, line, mappings, representation);
                if representation.owned_binary && value.ty.is_binary() {
                    rust.push_str(".as_bytes()");
                }
                rust.push_str(")?");
            }
        }
        ExprKind::Argv => rust.push_str("system_argv()"),
        ExprKind::PersistentTermErase(cell) => {
            write!(rust, "exn_persistent_term_erase_{cell}()").unwrap()
        }
        ExprKind::LoggerPrimaryTransaction(operation) => {
            let result = representation.rust_type(expr.ty);
            write!(rust, "(|| -> Result<{result}, RuntimeError> {{ let _logger_writer = EXN_LOGGER_PRIMARY_WRITER.lock().unwrap_or_else(|poisoned| poisoned.into_inner()); Ok(").unwrap();
            expression(operation, indices, rust, line, mappings, representation);
            rust.push_str(") })()?");
        }
        ExprKind::PersistentTermSnapshot(snapshot) => {
            rust.push_str("{ ");
            if representation.actor_context {
                persistent_term::lock(rust);
            }
            expression(snapshot, indices, rust, line, mappings, representation);
            rust.push_str(" }");
        }
        ExprKind::EnvValue => rust.push_str(&owned("_env_value", expr.ty, representation)),
        ExprKind::EnvRead {
            cell,
            present,
            absent,
            ..
        } => app_env::read(
            expr,
            *cell,
            present,
            absent.as_deref(),
            indices,
            rust,
            line,
            mappings,
            representation,
        ),
        ExprKind::EnvWrite {
            cell,
            layout,
            value,
            persistent,
        } => app_env::write(
            *cell,
            *layout,
            value.as_deref(),
            *persistent,
            indices,
            rust,
            line,
            mappings,
            representation,
        ),
        ExprKind::EnvBatchWrite {
            cells,
            values,
            persistent,
        } => app_env::batch_write(
            cells,
            values,
            *persistent,
            indices,
            rust,
            line,
            mappings,
            representation,
        ),
        ExprKind::EnvironmentCall(call) => {
            app_env::controlled(call, indices, rust, line, mappings, representation)
        }
        ExprKind::EnvironmentArgument { index, shared } => {
            write!(rust, "_env_arg_{index}").unwrap();
            if *shared {
                rust.push_str(".clone()");
            }
        }
        ExprKind::EnvironmentSuspend(suspend) => {
            write!(
                rust,
                "{{ APPLICATION_ENVIRONMENT_CONTROLLER.set_suspended({suspend}).await?; \"ok\" }}"
            )
            .unwrap();
        }
        ExprKind::EnvTransition {
            app,
            index,
            load,
            failure,
        } => {
            app_env::transition(
                rust,
                (app, *index, *load),
                expr.ty,
                *failure,
                representation,
            );
        }
        ExprKind::EnvIfLoaded {
            index,
            loaded,
            unloaded,
        } => {
            write!(rust, "if exn_app_loaded_{index}() {{ let _metadata = ").unwrap();
            expression(loaded, indices, rust, line, mappings, representation);
            let present = representation
                .shapes
                .convert("_metadata", loaded.ty, expr.ty);
            write!(rust, "; {present} }} else {{ let _metadata = ").unwrap();
            expression(unloaded, indices, rust, line, mappings, representation);
            let absent = representation
                .shapes
                .convert("_metadata", unloaded.ty, expr.ty);
            write!(rust, "; {absent} }}").unwrap();
        }
        ExprKind::Dictionary {
            cell,
            layout,
            action,
            present,
            absent,
            undefined_is_absent,
        } => app_env::dictionary(
            expr,
            *cell,
            *layout,
            action,
            present,
            absent,
            *undefined_is_absent,
            indices,
            rust,
            line,
            mappings,
            representation,
        ),
        ExprKind::LegacyRandomSeed(seed, previous) => {
            rust.push_str("{ let _seed = ");
            expression(seed, indices, rust, line, mappings, representation);
            let fields = [30_268, 30_306, 30_322]
                .into_iter()
                .enumerate()
                .map(|(index, modulus)| random_seed_component(index, Some(modulus), representation))
                .collect::<Vec<_>>()
                .join(", ");
            let values: Vec<_> = (0..3)
                .map(|index| {
                    let small = format!("i64::from(values[{index}])");
                    if representation.bigint {
                        format!("Integer::Small({small})")
                    } else {
                        small
                    }
                })
                .collect();
            let tuple = format!(
                "crate::ExnShared::new(({}, {}, {}))",
                values[0], values[1], values[2]
            );
            let some = representation.shapes.convert(&tuple, *previous, expr.ty);
            let none = representation
                .shapes
                .convert("\"undefined\"", Type::ATOM, expr.ty);
            write!(rust, "; match random_runtime::legacy_seed([{fields}]) {{ Some(values) => {some}, None => {none} }} }}").unwrap();
        }
        ExprKind::LegacyRandomUniform(range) => {
            rust.push_str("{ let _range = ");
            expression(range, indices, rust, line, mappings, representation);
            let mut positive = "_range > 0";
            if representation.bigint {
                positive = "match &_range { Integer::Small(value) => *value > 0, Integer::Big(value) => value.as_ref() > &IBig::from(0) }";
            }
            let failure = builtin_function_clause(":random.uniform/1");
            write!(rust, "; if !({positive}) {{ return Err({failure}); }} let _unit = random_runtime::legacy_uniform(); ").unwrap();
            if representation.bigint {
                rust.push_str("let _product = checked_float(_unit * integer_float(&_range)?)?; integer_binary(BinaryOp::Add, integer_from_whole_float(_product.trunc()), Integer::Small(1))? }");
            } else {
                rust.push_str("(_unit * (_range as f64)).trunc() as i64 + 1 }");
            }
        }
        ExprKind::RandomUniform => rust.push_str("Float(random_runtime::uniform().to_bits())"),
        ExprKind::BoundedRandom(range) => {
            rust.push_str("{ let _range = ");
            expression(range, indices, rust, line, mappings, representation);
            let failure = builtin_function_clause(":rand.uniform/1");
            if representation.bigint {
                write!(rust, "; if _range.as_big().as_ref() <= &IBig::from(0) {{ return Err({failure}); }} random_runtime::uniform_big(&_range)? }}").unwrap();
            } else {
                write!(rust, "; if _range <= 0 {{ return Err({failure}); }} random_runtime::uniform_bounded(_range as u64) as i64 }}").unwrap();
            }
        }
        ExprKind::SeedRandom(algorithm, seed) => {
            rust.push_str("{ let _seed = ");
            expression(seed, indices, rust, line, mappings, representation);
            let fields = (0..3)
                .map(|index| random_seed_component(index, None, representation))
                .collect::<Vec<_>>()
                .join(", ");
            let name = match algorithm {
                RandomAlgorithm::Exs64 => "seed_exs64",
                RandomAlgorithm::Exsss => "seed_exsss",
            };
            write!(rust, "; random_runtime::{name}([{fields}]); \"nil\" }}").unwrap();
        }
        ExprKind::Shuffle(list) => {
            if let ExprKind::List { items, tail: None } = &list.kind
                && (1..=16).contains(&items.len())
            {
                mappings.push(Mapping {
                    generated_line: line,
                    node: &list.id,
                    source: &list.span,
                });
                rust.push_str("List::from_values(random_runtime::shuffle_array(");
                list_values(
                    items,
                    expr.ty,
                    indices,
                    rust,
                    line,
                    mappings,
                    representation,
                );
                rust.push_str("))");
            } else {
                rust.push_str("{ let _list = ");
                expression(list, indices, rust, line, mappings, representation);
                let shapes = representation.shapes;
                let element = list_element(expr.ty, shapes);
                if let Some(element) = element {
                    rust.push_str("; List::from_values(random_runtime::shuffle(");
                    if list_element(list.ty, shapes).is_some_and(|ty| shapes.same_repr(ty, element))
                    {
                        rust.push_str("_list.iter().cloned()");
                    } else {
                        rust.push_str("{ let mut _items = Vec::new(); ");
                        collect_list_items(rust, "&_list", list.ty, element, false, representation);
                        rust.push_str("_items.into_iter() }");
                    }
                    rust.push_str(")) }");
                } else {
                    rust.push_str("; List::<()>::from_array([]) }");
                }
            }
        }
        ExprKind::Join {
            items,
            separator,
            conversion,
        } => {
            if conversion.is_some() {
                rust.push_str("{ let _source = ");
            } else {
                rust.push_str("{ let _items = ");
            }
            expression(items, indices, rust, line, mappings, representation);
            rust.push_str("; let _separator = ");
            expression(separator, indices, rust, line, mappings, representation);
            if let Some((domain, item)) = conversion {
                rust.push_str(
                    "; let mut _joined = Vec::new(); let mut _first = true; for _for_item in ",
                );
                list_iteration(rust, items.ty, domain, representation.shapes);
                rust.push_str(" { if !_first { _joined.extend_from_slice(_separator.as_bytes()); } _first = false; let _text = ");
                expression(item, indices, rust, line, mappings, representation);
                rust.push_str("; _joined.extend_from_slice(_text.as_bytes()); } Binary::from_buffer(_joined) }");
            } else {
                write!(rust, "; {} }}", join_list(items.ty, representation.shapes)).unwrap();
            }
        }
        ExprKind::RangeNew { first, last, step } => {
            rust.push_str("{ let _first = ");
            expression(first, indices, rust, line, mappings, representation);
            rust.push_str("; let _last = ");
            expression(last, indices, rust, line, mappings, representation);
            if let Some(step) = step {
                rust.push_str("; let _step = ");
                expression(step, indices, rust, line, mappings, representation);
                let start = rust.len();
                emit_explicit_range_step(rust, [first.ty, last.ty, step.ty], representation);
                place_rest(rust, start, expr, representation);
                return;
            }
            let order = scalar_order(
                Comparison::LessEqual,
                Type::Integer,
                Type::Integer,
                representation,
            );
            let (up, down) = if representation.bigint {
                ("Integer::Small(1)", "Integer::Small(-1)")
            } else {
                ("1i64", "-1i64")
            };
            write!(rust, "; let (_left, _right) = (&_first, &_last); let _step = if ({order}).is_le() {{ {up} }} else {{ warn_descending_range(); {down} }}; crate::ExnShared::new((_first, _last, _step)) }}").unwrap();
        }
    }
}

fn scalar_to_c(
    value: &str,
    scalar: Scalar,
    argument: usize,
    representation: Representation<'_>,
) -> String {
    let name = scalar.name();
    let error = format!("RuntimeError::ForeignArgument({argument}, {name:?})");
    checked_scalar_to_c(value, scalar, &error, representation)
}

fn checked_scalar_to_c(
    value: &str,
    scalar: Scalar,
    error: &str,
    representation: Representation<'_>,
) -> String {
    match scalar {
        Scalar::I32 | Scalar::U32 | Scalar::I64 | Scalar::U64 => {
            let ty = scalar.rust();
            let checked = if representation.bigint {
                format!(
                    "match &({value}) {{ Integer::Small(value) => {ty}::try_from(*value).ok(), Integer::Big(value) => {ty}::try_from(value.as_ref()).ok() }}"
                )
            } else {
                format!("{ty}::try_from({value}).ok()")
            };
            format!("({checked}).ok_or({error})?")
        }
        Scalar::F64 => format!("f64::from_bits({value}.0)"),
        Scalar::F32 => format!(
            "{{ let _value = f64::from_bits({value}.0) as f32; if !_value.is_finite() {{ return Err({error}); }} _value }}"
        ),
        Scalar::Void => unreachable!("void can only be a return type"),
    }
}

fn emit_callback_bridge(rust: &mut String, bridge: &str, signature: &Callback) {
    let pointer_type = signature.rust();
    let result = signature.result.rust();
    let types = signature
        .args
        .iter()
        .map(|scalar| scalar.rust())
        .collect::<Vec<_>>()
        .join(", ");
    let binding = signature
        .args
        .iter()
        .enumerate()
        .map(|(index, scalar)| format!("value{index}: {}", scalar.rust()))
        .collect::<Vec<_>>()
        .join(", ");
    let args = (0..signature.args.len())
        .map(|index| format!("value{index}"))
        .collect::<Vec<_>>()
        .join(", ");
    writeln!(
        rust,
        r#"
fn {bridge}<F>(scope: &mut ScopedCallback<F>) -> ({pointer_type}, *mut std::ffi::c_void)
where
    F: FnMut({types}) -> Result<{result}, RuntimeError>,
{{
    unsafe extern "C" fn trampoline<F>(context: *mut std::ffi::c_void, {binding}) -> {result}
    where
        F: FnMut({types}) -> Result<{result}, RuntimeError>,
    {{
        // The linked C function returns the live scope pointer supplied with this trampoline.
        unsafe {{ ScopedCallback::<F>::invoke(context, |closure| closure({args})) }}
    }}
    (trampoline::<F>, std::ptr::from_mut(scope).cast())
}}
"#
    )
    .unwrap();
}

fn scalar_from_c(value: &str, scalar: Scalar, representation: Representation<'_>) -> String {
    match scalar {
        Scalar::U64 => format!("Integer::normalize(IBig::from({value}))"),
        Scalar::I32 | Scalar::U32 | Scalar::I64 if representation.bigint => {
            format!("Integer::Small(i64::from({value}))")
        }
        Scalar::I32 | Scalar::U32 | Scalar::I64 => format!("i64::from({value})"),
        Scalar::F32 | Scalar::F64 => format!("Float(checked_float(f64::from({value}))?.to_bits())"),
        Scalar::Void => "\"nil\"".into(),
    }
}

fn emit_foreign_call(
    rust: &mut String,
    prototype: &Prototype,
    shared: bool,
    representation: Representation<'_>,
) {
    let mut arguments = Vec::new();
    for (index, parameter) in prototype.parameters.iter().enumerate() {
        let argument = index + 1;
        match parameter {
            Parameter::BorrowedBytes => {
                let borrowed = if representation.owned_binary {
                    format!("_arg{index}.as_bytes()")
                } else {
                    format!("_arg{index}")
                };
                write!(rust, "let _bytes{index} = {borrowed}; let _native{index} = if _bytes{index}.is_empty() {{ b\"\\0\".as_ptr() }} else {{ _bytes{index}.as_ptr() }}; ").unwrap();
                arguments.push(format!("_native{index}, _bytes{index}.len()"));
                continue;
            }
            Parameter::BorrowedArray { scalar, count } => {
                write!(rust, "let _native{index} = [").unwrap();
                for position in 0..*count {
                    let value = format!("_arg{index}.{position}");
                    let item = scalar_to_c(&value, *scalar, argument, representation);
                    write!(rust, "{item}, ").unwrap();
                }
                rust.push_str("]; ");
                arguments.push(format!("_native{index}.as_ptr()"));
                continue;
            }
            Parameter::Callback(_) => {
                arguments.push("_ffi_trampoline, _ffi_context".into());
                continue;
            }
            Parameter::Value(CValue::Scalar(scalar)) => {
                let expression =
                    scalar_to_c(&format!("_arg{index}"), *scalar, argument, representation);
                write!(rust, "let _native{index} = {expression}; ").unwrap();
            }
            Parameter::Value(CValue::Handle(_)) => {
                write!(rust, "let _native{index} = _arg{index}.0; ").unwrap();
            }
            Parameter::Value(CValue::Record(record)) => {
                write!(rust, "let _native{index} = {} {{ ", record.rust()).unwrap();
                for (field_index, field) in record.fields.iter().enumerate() {
                    let value = format!("_arg{index}.{field_index}");
                    write!(rust, "f{field_index}: ").unwrap();
                    if let Some(count) = field.count {
                        rust.push('[');
                        for item in 0..count {
                            let item = scalar_to_c(
                                &format!("{value}.{item}"),
                                field.scalar,
                                argument,
                                representation,
                            );
                            write!(rust, "{item}, ").unwrap();
                        }
                        rust.push(']');
                    } else {
                        let value = scalar_to_c(&value, field.scalar, argument, representation);
                        rust.push_str(&value);
                    }
                    rust.push_str(", ");
                }
                rust.push_str("}; ");
            }
        }
        arguments.push(format!("_native{index}"));
    }
    let arguments = arguments.join(", ");
    if shared {
        let types = prototype
            .parameters
            .iter()
            .map(|parameter| match parameter {
                Parameter::Value(value) => value.rust(),
                Parameter::BorrowedBytes => "*const u8, usize".into(),
                Parameter::BorrowedArray { scalar, .. } => format!("*const {}", scalar.rust()),
                Parameter::Callback(signature) => {
                    format!("{}, *mut std::ffi::c_void", signature.rust())
                }
            })
            .collect::<Vec<_>>()
            .join(", ");
        let result = prototype.result.rust();
        let mut symbol = prototype.symbol.as_bytes().to_vec();
        symbol.push(0);
        let path = if representation.owned_binary {
            "_ffi_library.as_bytes()"
        } else {
            "_ffi_library"
        };
        write!(rust, "let _address = shared_library::symbol({path}, &{symbol:?})?; let _function: unsafe extern \"C\" fn({types}) -> {result} = unsafe {{ std::mem::transmute(_address) }}; let _result = unsafe {{ _function({arguments}) }}; ").unwrap();
    } else {
        write!(
            rust,
            "let _result = unsafe {{ exn_c_{}({arguments}) }}; ",
            prototype.symbol
        )
        .unwrap();
    }
    if prototype
        .parameters
        .iter()
        .any(|parameter| matches!(parameter, Parameter::Callback(_)))
    {
        rust.push_str("_ffi_scope.finish()?; ");
    }
    match &prototype.result {
        CValue::Scalar(scalar) => rust.push_str(&scalar_from_c("_result", *scalar, representation)),
        CValue::Handle(_) => rust.push_str("ForeignHandle(_result)"),
        CValue::Record(record) => {
            rust.push_str("crate::ExnShared::new((");
            for (index, field) in record.fields.iter().enumerate() {
                if let Some(count) = field.count {
                    rust.push_str("crate::ExnShared::new((");
                    for item in 0..count {
                        let item = scalar_from_c(
                            &format!("_result.f{index}[{item}]"),
                            field.scalar,
                            representation,
                        );
                        write!(rust, "{item}, ").unwrap();
                    }
                    rust.push_str(")), ");
                } else {
                    let value =
                        scalar_from_c(&format!("_result.f{index}"), field.scalar, representation);
                    write!(rust, "{value}, ").unwrap();
                }
            }
            rust.push_str("))");
        }
    }
    rust.push_str(" }");
}

fn emit_map_insertion(
    rust: &mut String,
    source: Type,
    key: Type,
    value: Type,
    destination: Type,
    missing_key: Option<&str>,
    representation: Representation<'_>,
) {
    let shapes = representation.shapes;
    let fields = map_fields(source, shapes);
    let (key_type, value_type) =
        map_fields(destination, shapes).expect("map insertion has entries");
    let same_layout = fields
        .is_some_and(|(k, v)| shapes.same_repr(k, key_type) && shapes.same_repr(v, value_type));
    let inserted_key = shapes.convert("_key", key, key_type);
    let inserted_value = shapes.convert("_value", value, value_type);
    if let Some(missing_key) = missing_key {
        if same_layout && shapes.same_repr(key, key_type) {
            let target = equality::map_key_call(
                "crate::ExnShared::make_mut(&mut _map)",
                "value_mut",
                "&_key",
                key,
                key_type,
                representation,
            );
            let target = layout::before_else(target);
            write!(rust, "let mut _map = _map; let Some(_entry) = {target} else {{ return Err({missing_key}); }}; *_entry = {inserted_value}; _map").unwrap();
            return;
        }
        let absent = match fields {
            Some((domain, _)) if shapes.map_key_layouts_overlap(domain, key) => {
                let found = map_lookup("_map", "&_key", key, domain, representation);
                format!("({found}).is_none()")
            }
            _ => "true".into(),
        };
        write!(rust, "if {absent} {{ Err({missing_key})?; }} ").unwrap();
    }
    if same_layout {
        write!(rust, "let mut _map = _map; crate::ExnShared::make_mut(&mut _map).insert({inserted_key}, {inserted_value}); _map").unwrap();
    } else {
        let create = map_keys::constructor(Some(key_type), Some("_map.len() + 1"), representation);
        write!(rust, "let mut _entries = {create}; ").unwrap();
        if let Some((old_key, old_value)) = fields {
            let widened_key = shapes.convert(
                &owned("*_old_key", old_key, representation),
                old_key,
                key_type,
            );
            let widened_value = shapes.convert(
                &owned("*_old_value", old_value, representation),
                old_value,
                value_type,
            );
            write!(rust, "for (_old_key, _old_value) in _map.unordered() {{ _entries.insert({widened_key}, {widened_value}); }} ").unwrap();
        }
        write!(
            rust,
            "_entries.insert({inserted_key}, {inserted_value}); crate::ExnShared::new(_entries)"
        )
        .unwrap();
    }
}

fn random_seed_component(
    index: usize,
    modulus: Option<u32>,
    representation: Representation<'_>,
) -> String {
    let (small, wide) = if let Some(modulus) = modulus {
        (
            format!("(number.unsigned_abs() % {modulus}u64) as u32 + 1"),
            format!(
                "u32::try_from(integer_magnitude(number.as_ref()) % ibig::UBig::from({modulus}u32)).expect(\"seed reduced to u32\") + 1"
            ),
        )
    } else {
        (
            "number as u64".to_owned(),
            "u64::try_from(number.as_ref() & &IBig::from(u64::MAX)).expect(\"seed masked to u64\")"
                .to_owned(),
        )
    };
    if representation.bigint {
        let small = small.replace("number as u64", "*number as u64");
        format!(
            "match &_seed.{index} {{ Integer::Small(number) => {small}, Integer::Big(number) => {wide} }}"
        )
    } else {
        format!("{{ let number = _seed.{index}; {small} }}")
    }
}

fn emit_explicit_range_step(
    rust: &mut String,
    arguments: [Type; 3],
    representation: Representation<'_>,
) {
    let values = ["&_first", "&_last", "&_step"];
    let [first_text, last_text, step_text] = std::array::from_fn(|index| {
        case::value_text(values[index], arguments[index], representation)
    });
    let error = format!(
        "return Err(RuntimeError::RaisedArgument(format!(\"ranges (first..last//step) expect both sides to be integers and the step to be a non-zero integer, got: {{}}..{{}}//{{}}\", {first_text}, {last_text}, {step_text}).into_bytes()))"
    );
    let [first, last, step] = arguments;
    let shapes = representation.shapes;
    if let (Some(first), Some(last), Some(step)) = (
        integer_pattern("_start", first, shapes),
        integer_pattern("_end", last, shapes),
        integer_pattern("_stride", step, shapes),
    ) {
        let nonzero = if representation.bigint {
            "!_stride.is_zero()"
        } else {
            "*_stride != 0"
        };
        write!(rust, "; match (&_first, &_last, &_step) {{ ({first}, {last}, {step}) if {nonzero} => crate::ExnShared::new((_start.clone(), _end.clone(), _stride.clone())), _ => {error}, }} }}").unwrap();
    } else {
        write!(rust, "; {error}; }}").unwrap();
    }
}

fn integer_option(value: &str, primitive: &str, representation: Representation<'_>) -> String {
    if representation.bigint {
        format!(
            "match &{value} {{ Integer::Small(value) => {primitive}::try_from(*value).ok(), Integer::Big(value) => {primitive}::try_from(value.as_ref()).ok() }}"
        )
    } else {
        format!("{primitive}::try_from({value}).ok()")
    }
}

fn signed_offset(bigint: bool) -> &'static str {
    if bigint {
        "; let (_negative, _offset) = match _number { Integer::Small(value) => (value < 0, usize::try_from(value.unsigned_abs()).map_err(|_| ())), Integer::Big(value) => (value.as_ref() < &IBig::from(0), usize::try_from(integer_magnitude(value.as_ref())).map_err(|_| ())), }; "
    } else {
        "; let (_negative, _offset) = (_number < 0, usize::try_from(_number.unsigned_abs())); "
    }
}

fn improper_test(value: &str, ty: Type, shapes: &Shapes) -> String {
    if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(ty) {
        let mut result = format!("match {value} {{ ");
        for (index, &member) in members.iter().enumerate() {
            let test = improper_test("_member", member, shapes);
            write!(result, "Shape{id}::V{index}(_member) => {test}, ").unwrap();
        }
        result.push('}');
        return result;
    }
    match shapes.get(ty) {
        Some(Shape::ImproperCons { .. } | Shape::ImproperList { .. }) => "\"true\"".into(),
        _ if shapes.is_flattenable_list(ty) => "\"false\"".into(),
        _ => format!(
            "return Err({})",
            builtin_function_clause("List.improper?/1")
        ),
    }
}

fn list_length(value: &str, ty: Type, error: &str, representation: Representation<'_>) -> String {
    let shapes = representation.shapes;
    if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(ty) {
        let mut result = format!("match {value} {{ ");
        for (index, &member) in members.iter().enumerate() {
            let length = list_length("_member", member, error, representation);
            write!(result, "Shape{id}::V{index}(_member) => {length}, ").unwrap();
        }
        result.push('}');
        return result;
    }
    if !shapes.is_flattenable_list(ty) {
        return format!("return Err({error})");
    }
    let length = format!("({value}).len() as i64");
    if representation.bigint {
        format!("Integer::Small({length})")
    } else {
        length
    }
}

/// The method that gives the length of a list. Each union of lists has one
/// with a name of its own, which lets the pass that leaves out unused code see
/// when nothing calls it.
fn length_method(ty: Type, shapes: &Shapes) -> String {
    match shapes.layout(ty) {
        (Repr::Shape(id), Some(Shape::Union(_))) => format!("union_len{id}"),
        _ => "len".into(),
    }
}

fn tuple_size(value: &str, ty: Type, error: &str, representation: Representation<'_>) -> String {
    match representation.shapes.get(ty) {
        Some(Shape::Tuple(fields)) if representation.bigint => {
            format!("Integer::Small({}i64)", fields.len())
        }
        Some(Shape::Tuple(fields)) => format!("{}i64", fields.len()),
        Some(Shape::Union(members)) => {
            let Repr::Shape(id) = representation.shapes.repr(ty) else {
                unreachable!("union layout");
            };
            let mut result = format!("match {value} {{ ");
            for (index, &member) in members.iter().enumerate() {
                let size = tuple_size("_member", member, error, representation);
                write!(result, "Shape{id}::V{index}(_member) => {size}, ").unwrap();
            }
            result.push('}');
            result
        }
        _ => format!("return Err({error})"),
    }
}

fn cons_result(
    rust: &mut String,
    items: &[TypedExpr],
    tail: Type,
    layouts: &[Type],
    result_ty: Type,
    shapes: &Shapes,
) {
    if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(tail) {
        rust.push_str("match _tail { ");
        for (index, (&member, &layout)) in members.iter().zip(layouts).enumerate() {
            let value = prepend_cons(items, member, layout, shapes);
            let result = shapes.convert(&value, layout, result_ty);
            write!(rust, "Shape{id}::V{index}(_tail) => {{ {result} }}, ").unwrap();
        }
        rust.push('}');
    } else {
        rust.push_str(&prepend_cons(items, tail, result_ty, shapes));
    }
}

fn prepend_cons(items: &[TypedExpr], tail: Type, result: Type, shapes: &Shapes) -> String {
    if let Some(Shape::RecursiveList(leaf)) = shapes.get(result) {
        let list = recursive_list("&_tail", tail, *leaf, false, shapes);
        let mut text = format!("({list}).prepend([");
        for (index, item) in items.iter().enumerate() {
            let head = recursive_list(&format!("&_head{index}"), item.ty, *leaf, true, shapes);
            write!(text, "{head}, ").unwrap();
        }
        text.push_str("].into_iter())");
        return text;
    }
    if let Some(Shape::ImproperList { item, terminal }) = shapes.get(result) {
        let mut text = String::from("{ let _prefix = [");
        for (index, value) in items.iter().enumerate() {
            let converted = shapes.convert(&format!("_head{index}"), value.ty, *item);
            write!(text, "{converted}, ").unwrap();
        }
        text.push_str("]; ");
        let result = prepend_improper("_prefix", "_tail", tail, *item, *terminal, shapes);
        write!(text, "{result} }}").unwrap();
        return text;
    }
    if let Some(element) = shapes.list_element(result).flatten() {
        let mut result_text = String::from("{ let items = [");
        for (index, item) in items.iter().enumerate() {
            let field = shapes.convert(&format!("_head{index}"), item.ty, element);
            write!(result_text, "{field}, ").unwrap();
        }
        let list = list_prepend("_tail", tail, result, shapes);
        write!(result_text, "]; {list} }}").unwrap();
        return result_text;
    }
    items
        .iter()
        .enumerate()
        .rev()
        .fold("_tail".to_owned(), |tail, (index, _)| {
            format!("crate::ExnShared::new((_head{index}, {tail}))")
        })
}

fn prepend_improper(
    items: &str,
    tail: &str,
    source: Type,
    item: Type,
    terminal: Type,
    shapes: &Shapes,
) -> String {
    match shapes.get(source) {
        Some(Shape::ImproperList { item: old, .. }) => {
            let prefix = if shapes.same_repr(*old, item) {
                format!("_existing.prepend({items}.into_iter())")
            } else {
                let existing = shapes.convert("value.clone()", *old, item);
                format!(
                    "List::from_values({items}.into_iter().chain(_existing.iter().map(|value| {existing})).collect::<Vec<_>>().into_iter())"
                )
            };
            format!(
                "{{ let (_existing, _terminal) = crate::ExnShared::unwrap_or_clone({tail}); crate::ExnShared::new(({prefix}, _terminal)) }}"
            )
        }
        Some(Shape::ImproperCons { .. }) => {
            let (heads, original_terminal) = shapes.cons_prefix(source);
            let mut offset = String::new();
            let mut prefix = String::new();
            for head in heads {
                let value = shapes.convert(&format!("{tail}{offset}.0.clone()"), head, item);
                write!(prefix, "{value}, ").unwrap();
                offset.push_str(".1");
            }
            let terminal = shapes.convert(
                &format!("{tail}{offset}.clone()"),
                original_terminal,
                terminal,
            );
            format!(
                "{{ let mut _extended = {items}; _extended.extend([{prefix}]); crate::ExnShared::new((List::from_values(_extended.into_iter()), {terminal})) }}"
            )
        }
        _ => {
            let terminal = shapes.convert(tail, source, terminal);
            format!("crate::ExnShared::new((List::from_values({items}.into_iter()), {terminal}))")
        }
    }
}

fn append_tail(source: Type, layout: Type, result: Type, shapes: &Shapes) -> String {
    let appended = if let Some(Shape::ImproperList { item, terminal }) = shapes.get(layout) {
        prepend_improper("items", "_right", source, *item, *terminal, shapes)
    } else {
        list_prepend("_right", source, layout, shapes)
    };
    shapes.convert(&appended, layout, result)
}

/// An empty list with its type, which its use need not tell.
fn empty_list(ty: Type, representation: Representation<'_>) -> String {
    format!("<{}>::from_array([])", representation.rust_type(ty))
}

fn list_wrap(value: &str, source: Type, target: Type, shapes: &Shapes) -> String {
    if shapes.same_repr(source, target) {
        value.into()
    } else if source.is_atom() {
        format!(
            "if {value} == \"nil\" {{ List::from_array([]) }} else {{ List::from_array([{value}]) }}"
        )
    } else {
        format!("List::from_array([{value}])")
    }
}

fn list_sequence(
    operation: ListOperation,
    source: Type,
    element: Option<Type>,
    hit: Option<Type>,
    result: Type,
    representation: Representation<'_>,
    origin: Option<(&FunctionId, &Span)>,
) -> String {
    let shapes = representation.shapes;
    if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(source) {
        let mut selected = String::from("match _list { ");
        for (index, &member) in members.iter().enumerate() {
            let arm = list_sequence(
                operation,
                member,
                element,
                hit,
                result,
                representation,
                origin,
            );
            write!(selected, "Shape{id}::V{index}(_list) => {{ {arm} }}, ").unwrap();
        }
        selected.push('}');
        return selected;
    }

    let missing = || shapes.convert("\"error\"", Type::ATOM, result);
    let drop_exact = |count| {
        let function = builtin_function_info("Enum.drop_exact/2");
        let (owner, span) = origin.expect("exact drop has a source location");
        let error = located_error(
            format!(
                "RuntimeError::SourceFunctionClause({function}, Some({{ \
             let _missing = {count}u64 - _list.len() as u64; \
             ClauseReport(Box::new(move || NativeClauseReport {{ \
             arguments: Box::new([\"[]\".into(), _missing.to_string()]), \
             attempts: Box::new([ \
                 NativeClauseAttempt {{ text: \"defp drop_exact(+list+, -0-)\".into(), unexamined: false }}, \
                 NativeClauseAttempt {{ text: \"defp drop_exact(-[_ | tail]-, +amount+)\".into(), unexamined: false }}, \
             ]), total: 2 }})) }}))"
            ),
            owner,
            span,
            representation,
        );
        format!(
            "usize::try_from({count}u64).ok().and_then(|count| _list.drop_prefix(count)).ok_or_else(|| {error})?"
        )
    };
    let Some(source_element) = list_element(source, shapes) else {
        return match operation {
            ListOperation::Sum | ListOperation::Count => {
                if representation.bigint {
                    "Integer::Small(0)".into()
                } else {
                    "0i64".into()
                }
            }
            ListOperation::Reverse
            | ListOperation::Take
            | ListOperation::ToList
            | ListOperation::Sort
            | ListOperation::Uniq => match element {
                Some(ty) => format!("List::<{}>::from_array([])", representation.rust_type(ty)),
                None => "List::<()>::from_array([])".into(),
            },
            ListOperation::Fetch => missing(),
            ListOperation::DropExact(count) => {
                let item = element
                    .map_or_else(|| "()".into(), |element| representation.rust_type(element));
                format!(
                    "let _ = {}; List::<{item}>::from_array([])",
                    drop_exact(count)
                )
            }
            ListOperation::Min | ListOperation::Max => format!(
                "Err::<{}, _>(RuntimeError::EmptyEnumeration)?",
                representation.rust_type(result)
            ),
        };
    };
    let element = element.expect("list items have an output layout");
    let item = shapes.convert("item", source_element, element);
    let items = format!("_list.iter().cloned().map(|item| {item})");
    match operation {
        ListOperation::Reverse => format!("List::reversed({items})"),
        ListOperation::Count if representation.bigint => {
            "Integer::Small(_list.len() as i64)".into()
        }
        ListOperation::Count => "_list.len() as i64".into(),
        ListOperation::Sum => {
            let zero = if representation.bigint {
                "Integer::Small(0)"
            } else {
                "0i64"
            };
            format!(
                "let mut _sum = {zero}; for item in {items} {{ _sum = integer_binary(BinaryOp::Add, _sum, item)?; }} _sum"
            )
        }
        ListOperation::ToList if shapes.same_repr(source, result) => "_list.clone()".into(),
        ListOperation::ToList => {
            format!("List::from_values(({items}).collect::<Vec<_>>().into_iter())")
        }
        ListOperation::Sort => {
            let compare = match element {
                Type::Integer if representation.bigint => {
                    "match (_left, _right) { (Integer::Small(left), Integer::Small(right)) => left.cmp(right), _ => _left.as_big().cmp(&_right.as_big()) }"
                }
                Type::Binary => "_left.as_bytes().cmp(_right.as_bytes())",
                _ => "_left.cmp(_right)",
            };
            // Equal elements of these types cannot be told apart, so the
            // unstable sort (ipnsort) gives the same list as a stable one and
            // never panics, because the comparison is a total order. Machine
            // integers sort as plain i64 values.
            let sort = format!(
                "_sorted.sort_unstable_by(|_left, _right| {compare}); List::from_values(_sorted.into_iter())"
            );
            if element.is_integer() && representation.bigint {
                format!(
                    "let mut _sorted = ({items}).collect::<Vec<_>>(); let _small: Option<Vec<i64>> = _sorted.iter().map(|_value| match _value {{ Integer::Small(value) => Some(*value), _ => None }}).collect(); match _small {{ Some(mut _plain) => {{ _plain.sort_unstable(); List::from_values(_plain.into_iter().map(Integer::Small)) }} None => {{ {sort} }} }}"
                )
            } else {
                format!("let mut _sorted = ({items}).collect::<Vec<_>>(); {sort}")
            }
        }
        ListOperation::Uniq => {
            let kept = match element {
                Type::Integer if representation.bigint => {
                    "match &item { Integer::Small(value) => _seen_small.insert(*value), Integer::Big(_) => { let fresh = !_seen_big.iter().any(|seen: &Integer| seen.as_big() == item.as_big()); if fresh { _seen_big.push(item.clone()); } fresh } }".into()
                }
                Type::Integer => "_seen_small.insert(item)".into(),
                Type::Binary => "_seen.insert(item.clone())".into(),
                Type::Atom(_) => "_seen.insert(item)".into(),
                _ if matches!(shapes.get(element), Some(Shape::ActorPid)) => {
                    "_seen.insert((item.runtime, item.process))".into()
                }
                _ if matches!(shapes.get(element), Some(Shape::ActorReference)) => {
                    "_seen.insert(item.reference_identity())".into()
                }
                _ => format!("_seen.insert({})", map_keys::identity("&item", element, representation)),
            };
            let seen = match element {
                Type::Integer if representation.bigint => {
                    "let mut _seen_small = std::collections::HashSet::new(); let mut _seen_big: Vec<Integer> = Vec::new();"
                }
                Type::Integer => "let mut _seen_small = std::collections::HashSet::new();",
                _ => "let mut _seen = std::collections::HashSet::new();",
            };
            format!(
                "{seen} let mut _unique = Vec::new(); for item in {items} {{ if {kept} {{ _unique.push(item); }} }} List::from_values(_unique.into_iter())"
            )
        }
        ListOperation::Take => format!(
            "let _skip = if _negative {{ _list.len().saturating_sub(_offset) }} else {{ 0 }}; List::from_values(({items}).skip(_skip).take(_offset).collect::<Vec<_>>().into_iter())"
        ),
        ListOperation::DropExact(count)
            if shapes.same_repr(source_element, element)
                && (!source.is_binary_list() || result.is_binary_list()) =>
        {
            drop_exact(count)
        }
        ListOperation::DropExact(count) => format!(
            "let _list = {}; List::from_values(({items}).collect::<Vec<_>>().into_iter())",
            drop_exact(count)
        ),
        ListOperation::Fetch => {
            let hit = hit.expect("nonempty layout can produce a tuple");
            let found = shapes.convert("crate::ExnShared::new((\"ok\", item))", hit, result);
            let missing = missing();
            format!(
                "let _start = if _negative {{ _list.len().checked_sub(_offset) }} else {{ Some(_offset) }}; match _start.and_then(|start| ({items}).nth(start)) {{ Some(item) => {found}, None => {missing} }}"
            )
        }
        ListOperation::Min | ListOperation::Max => {
            let ordering = if operation == ListOperation::Min {
                Comparison::Less
            } else {
                Comparison::Greater
            };
            let compare = scalar_test(ordering, element, element, representation);
            format!(
                "({items}).reduce(|kept, candidate| {{ let (_left, _right) = (&candidate, &kept); if {compare} {{ candidate }} else {{ kept }} }}).ok_or(RuntimeError::EmptyEnumeration)?"
            )
        }
    }
}

fn string_match(operation: StringMatch, ty: Type, representation: Representation<'_>) -> String {
    let shapes = representation.shapes;
    if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(ty) {
        let mut test = String::from("match _patterns { ");
        for (index, member) in members.iter().enumerate() {
            let branch = string_match(operation, *member, representation);
            write!(test, "Shape{id}::V{index}(_patterns) => {branch}, ").unwrap();
        }
        test.push('}');
        return test;
    }
    let matches = |pattern: &str| {
        let bytes = if representation.owned_binary {
            format!("{pattern}.as_bytes()")
        } else {
            pattern.to_owned()
        };
        match operation {
            StringMatch::StartsWith => format!("_subject.starts_with({bytes})"),
            StringMatch::EndsWith => format!("_subject.ends_with({bytes})"),
            StringMatch::Contains => format!(
                "{{ let _needle: &[u8] = {bytes}; _needle.is_empty() || _subject.windows(_needle.len()).any(|part| part == _needle) }}"
            ),
        }
    };
    if ty.is_binary() {
        matches("_patterns")
    } else if list_element(ty, shapes).is_some() {
        format!("_patterns.iter().any(|candidate| {})", matches("candidate"))
    } else {
        "false".into()
    }
}

fn join_list(ty: Type, shapes: &Shapes) -> String {
    if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(ty) {
        let mut joined = String::from("match _items { ");
        for (index, member) in members.iter().enumerate() {
            let arm = join_list(*member, shapes);
            write!(joined, "Shape{id}::V{index}(_items) => {arm}, ").unwrap();
        }
        joined.push('}');
        joined
    } else if shapes.is_empty_list(ty) {
        "Binary::Literal(&[])".into()
    } else {
        "join_binaries(_items.iter(), &_separator)".into()
    }
}

fn regex_capture_result(run: &RegexRun, program: &str, subject: &str, bigint: bool) -> String {
    if matches!(run.capture, RegexCapture::None) {
        return "List::from_array([])".into();
    }
    let item = if run.indices {
        let offsets = "let (start, length) = capture.map_or((-1i64, 0i64), |range| (range.start as i64, range.len() as i64));";
        let pair = if bigint {
            "Integer::Small(start), Integer::Small(length)"
        } else {
            "start, length"
        };
        format!("{{ {offsets} crate::ExnShared::new(({pair})) }}")
    } else {
        format!(
            "capture.map_or(Binary::Literal(&[]), |range| {subject}.byte_slice(range.start, range.len()))"
        )
    };
    if matches!(run.capture, RegexCapture::NamedMap) {
        return format!(
            "crate::ExnShared::new({program}.named_entries(&_found)?.map(|(name, capture)| (Binary::Owned(name.into()), {item})).collect())"
        );
    }
    let ranges = regex_capture_ranges(&run.capture, program);
    format!("List::from_values({ranges}.map(|capture| {item}))")
}

fn regex_capture_ranges(capture: &RegexCapture, program: &str) -> String {
    match capture {
        RegexCapture::All => "_found.capture_ranges()".into(),
        RegexCapture::First => "_found.capture_ranges().take(1)".into(),
        RegexCapture::Groups => "_found.capture_ranges().skip(1)".into(),
        RegexCapture::None => "std::iter::empty::<Option<std::ops::Range<usize>>>()".into(),
        RegexCapture::AllNames => format!("{program}.named_ranges(&_found, None)?.into_iter()"),
        RegexCapture::Names(names) => {
            let names: Vec<_> = names.iter().map(|name| format!("&{name:?}")).collect();
            format!(
                "{program}.named_ranges(&_found, Some(&[{}]))?.into_iter()",
                names.join(", ")
            )
        }
        RegexCapture::NamedMap => unreachable!("map captures require capture names"),
    }
}

fn regex_options(options: &[RegexOption]) -> (u32, bool) {
    let mut flags = 0;
    let mut any_crlf = false;
    for option in options {
        // Compile mask from the pinned PCRE2 10.47 public header.
        flags |= match option {
            RegexOption::Caseless => 0x0000_0008,
            RegexOption::Dotall => 0x0000_0020,
            RegexOption::Dupnames => 0x0000_0040,
            RegexOption::Extended => 0x0000_0080,
            RegexOption::Export => 0,
            RegexOption::Firstline => 0x0000_0100,
            RegexOption::Multiline => 0x0000_0400,
            RegexOption::Ucp => 0x0002_0000,
            RegexOption::Ungreedy => 0x0004_0000,
            RegexOption::Unicode => 0x0008_0000,
            RegexOption::NewlineAnyCrlf => {
                any_crlf = true;
                0
            }
        };
    }
    (flags, any_crlf)
}

fn regex_display(options: &[RegexOption]) -> String {
    use RegexOption::*;

    let mut modifiers = Vec::new();
    let mut remaining = options;
    while !remaining.is_empty() {
        let (modifier, tail) = match remaining {
            [Dotall, NewlineAnyCrlf, tail @ ..] => ('s', tail),
            [Unicode, Ucp, tail @ ..] => ('u', tail),
            [Caseless, tail @ ..] => ('i', tail),
            [Extended, tail @ ..] => ('x', tail),
            [Firstline, tail @ ..] => ('f', tail),
            [Multiline, tail @ ..] => ('m', tail),
            [Ungreedy, tail @ ..] => ('U', tail),
            [Export, tail @ ..] => ('E', tail),
            _ => {
                let display = options
                    .iter()
                    .map(|option| match option.atom_name() {
                        Some(name) => format!(":{name}"),
                        None => "{:newline, :anycrlf}".to_owned(),
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                let list = format!("[{display}]");
                return format!("regex_runtime::RegexDisplay::CompileOptions({list:?})");
            }
        };
        modifiers.push(modifier);
        remaining = tail;
    }
    let modifiers: String = modifiers.into_iter().rev().collect();
    format!("regex_runtime::RegexDisplay::Sigil({modifiers:?})")
}

fn grapheme_outcome(
    operation: GraphemeOp,
    result: Type,
    bytes: &str,
    representation: Representation<'_>,
) -> String {
    let count = |value: &str| {
        let small = format!("{value} as i64");
        if representation.bigint {
            format!("Integer::Small({small})")
        } else {
            small
        }
    };
    match operation {
        GraphemeOp::Reverse => return "reverse_graphemes(&_text)?".into(),
        GraphemeOp::Codepoints => {
            return "List::from_values(split_codepoints(&_text).into_iter())".into();
        }
        GraphemeOp::Length => return count(&format!("checked_grapheme_length({bytes})?")),
        GraphemeOp::Split => {
            return "List::from_values(split_graphemes(&_text)?.into_iter())".into();
        }
        GraphemeOp::Next
        | GraphemeOp::NextSize
        | GraphemeOp::NextCodepoint
        | GraphemeOp::First
        | GraphemeOp::Last => {}
    }
    let content = representation
        .shapes
        .alternatives(&result)
        .iter()
        .copied()
        .find(|ty| !ty.is_atom())
        .expect("nonempty grapheme result type");
    let starting_width = format!("first_grapheme_length({bytes})?");
    let (width, found) = match operation {
        GraphemeOp::First => (starting_width, "_text.byte_slice(0, width)".into()),
        GraphemeOp::Last => (
            format!(
                "checked_graphemes({bytes}).try_fold(None, |_, part| part.map(|part| Some(part.len())))?"
            ),
            format!("_text.byte_slice({bytes}.len() - width, width)"),
        ),
        GraphemeOp::Next | GraphemeOp::NextSize | GraphemeOp::NextCodepoint => {
            let first = if operation == GraphemeOp::NextSize {
                count("width")
            } else {
                "_text.byte_slice(0, width)".into()
            };
            let tuple = format!(
                "crate::ExnShared::new(({first}, _text.byte_slice(width, {bytes}.len() - width)))"
            );
            let width = if operation == GraphemeOp::NextCodepoint {
                format!("first_codepoint_length({bytes})")
            } else {
                starting_width
            };
            (width, tuple)
        }
        GraphemeOp::Length | GraphemeOp::Split | GraphemeOp::Reverse | GraphemeOp::Codepoints => {
            unreachable!("handled string computation")
        }
    };
    let found = representation.shapes.convert(&found, content, result);
    let nil = representation.shapes.convert("\"nil\"", Type::ATOM, result);
    format!("match {width} {{ Some(width) => {found}, None => {nil} }}")
}

fn binary_bytes_operand(value: &str, ty: Type, representation: Representation<'_>) -> String {
    if !representation
        .shapes
        .alternatives(&ty)
        .iter()
        .any(|ty| ty.is_binary())
    {
        return "None".into();
    }
    let borrowed = representation.project_operand(value, ty, Type::Binary);
    if representation.owned_binary {
        format!("({borrowed}).map(|binary| binary.as_bytes())")
    } else {
        format!("({borrowed}).copied()")
    }
}

fn grapheme_range(
    operation: GraphemeRange,
    text_type: Type,
    index_type: Type,
    count_type: Option<Type>,
    result: Type,
    representation: Representation<'_>,
) -> String {
    let error = builtin_function_clause(operation.name());
    let coordinate = |value: &str| {
        let small = "let magnitude = usize::try_from(number.unsigned_abs()).unwrap_or(usize::MAX); (number < 0, magnitude)";
        if representation.bigint {
            format!(
                "match {value} {{ Integer::Small(number) => {{ {small} }}, Integer::Big(number) => (number.as_ref() < &IBig::from(0), usize::MAX) }}"
            )
        } else {
            format!("{{ let number = {value}; {small} }}")
        }
    };
    let text = representation.project_operand("_grapheme_text", text_type, Type::Binary);
    let index = representation.project_operand("_grapheme_index", index_type, Type::Integer);
    let mut result_code = String::new();
    if let Some(count) = count_type {
        let count = representation.project_operand("_grapheme_count", count, Type::Integer);
        let size = coordinate("_length");
        write!(result_code, "let _length = ({count}).ok_or({error})?; let (_negative, _count) = {size}; if _negative {{ return Err({error}); }} if _count == 0 {{ Binary::Literal(&[]) }} else {{ ").unwrap();
    }
    let position = coordinate("_start");
    let (width, clamp) = match operation {
        GraphemeRange::At => ("1", false),
        GraphemeRange::SplitAt => ("0", true),
        GraphemeRange::Slice => ("_count", true),
    };
    write!(result_code, "let _text = ({text}).ok_or({error})?; let _start = ({index}).ok_or({error})?; let _position = {position}; let _view = checked_grapheme_window(_text.as_bytes(), _position, {width}, {clamp})?; ").unwrap();
    match operation {
        GraphemeRange::At => {
            let shapes = representation.shapes;
            let hit = shapes.convert("_text.byte_slice(start, width)", Type::Binary, result);
            let nil = shapes.convert("\"nil\"", Type::ATOM, result);
            write!(
                result_code,
                "match _view {{ Some((start, width)) if width > 0 => {hit}, _ => {nil} }}"
            )
            .unwrap();
        }
        GraphemeRange::SplitAt => {
            result_code.push_str("let (start, _) = _view.expect(\"a split position is clamped\"); crate::ExnShared::new((_text.byte_slice(0, start), _text.byte_slice(start, _text.byte_length() - start)))");
        }
        GraphemeRange::Slice => {
            result_code.push_str("let (start, width) = _view.expect(\"a slice position is clamped\"); _text.byte_slice(start, width) }");
        }
    }
    result_code
}

fn emit_protected<'a>(
    body: &'a TypedExpr,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let result = representation.rust_type(body.ty);
    if body.suspends(representation.suspending) {
        write!(rust, "(async {{ Ok::<{result}, RuntimeError>(").unwrap();
        let start = rust.len();
        expression(body, indices, rust, line, mappings, representation);
        case::without_braces(body, rust, start);
        rust.push_str(") }).await");
        return;
    }
    write!(rust, "(|| -> Result<{result}, RuntimeError> {{ ").unwrap();
    // A body that always leaves the closure has no value.
    let leaves = body.diverges();
    if !leaves {
        rust.push_str("Ok(");
    }
    let start = rust.len();
    expression(body, indices, rust, line, mappings, representation);
    case::without_braces(body, rust, start);
    rust.push_str(if leaves { " })()" } else { ") })()" });
}

fn actor_sourced_delay(
    delay: &str,
    expression: &TypedExpr,
    representation: Representation<'_>,
) -> String {
    if let Some(span) = expression.actor_timeout_failure_span()
        && let Some(origin) = representation
            .actor_frames
            .get(&actor_frames::site(expression))
        && representation
            .actor_failures
            .is_some_and(|failures| failures.timeout_value.is_some())
    {
        let error = located_error("error".into(), origin, span, representation);
        return format!("{delay}.map_err(|error| {error})");
    }
    delay.to_owned()
}

fn actor_delay(value: &str, ty: Type, representation: Representation<'_>) -> String {
    let invalid = "Err(RuntimeError::InvalidTimeout)";
    let checked = |value| {
        format!(
            "u32::try_from({value}).map(|ms| Some(u64::from(ms))).map_err(|_| RuntimeError::InvalidTimeout)"
        )
    };
    match representation.shapes.repr(ty) {
        Repr::Integer if representation.bigint => format!(
            "match {value} {{ Integer::Small(ms) => {}, Integer::Big(_) => {invalid} }}",
            checked("ms")
        ),
        Repr::Integer => checked(value),
        Repr::Atom => format!("if {value} == \"infinity\" {{ Ok(None) }} else {{ {invalid} }}"),
        Repr::Shape(id) => {
            if let Some(Shape::Union(members)) = representation.shapes.get(ty) {
                let mut code = format!("match {value} {{ ");
                for (index, member) in members.iter().enumerate() {
                    let delay = actor_delay("_member", *member, representation);
                    write!(code, "Shape{id}::V{index}(_member) => {delay}, ").unwrap();
                }
                code.push('}');
                code
            } else {
                invalid.into()
            }
        }
        _ => invalid.into(),
    }
}

fn actor_post(
    value: &str,
    ty: Type,
    message: &str,
    priority: &str,
    invalid_destination: &str,
    shapes: &Shapes,
) -> String {
    match shapes.layout(ty) {
        (Repr::Atom, _) => format!(
            "_actor.post(_actor.whereis({value}).ok_or({invalid_destination})?, ActorMessage({message}))"
        ),
        (_, Some(Shape::ActorPid)) => format!("_actor.post({value}, ActorMessage({message}))"),
        (_, Some(Shape::ActorReference)) => {
            format!("_actor.post_alias({value}, ActorMessage({message}), {priority})")
        }
        (_, Some(Shape::BinaryPatternReference)) => "()".into(),
        (Repr::Shape(id), Some(Shape::Union(members))) => {
            let mut code = format!("match {value} {{ ");
            for (index, &member) in members.iter().enumerate() {
                let post = actor_post(
                    "_member",
                    member,
                    message,
                    priority,
                    invalid_destination,
                    shapes,
                );
                write!(code, "Shape{id}::V{index}(_member) => {post}, ").unwrap();
            }
            code.push('}');
            code
        }
        _ => format!("return Err({invalid_destination})"),
    }
}

#[derive(Clone, Copy)]
enum ActorOptions {
    Alias,
    Send,
}

fn actor_options(
    value: &str,
    ty: Type,
    operation: ActorOptions,
    representation: Representation<'_>,
) -> String {
    let shapes = representation.shapes;
    if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(ty) {
        let mut code = format!("match {value} {{ ");
        for (index, &member) in members.iter().enumerate() {
            let mode = actor_options("_member", member, operation, representation);
            write!(code, "Shape{id}::V{index}(_member) => {mode}, ").unwrap();
        }
        code.push('}');
        return code;
    }

    let (ordinal, default, choices) = match operation {
        ActorOptions::Alias => (
            "1st",
            "(actor_runtime::AliasMode::Explicit, false)",
            r#"Some("explicit_unalias") => settings.0 = actor_runtime::AliasMode::Explicit,
               Some("reply") => settings.0 = actor_runtime::AliasMode::Reply,
               Some("priority") => settings.1 = true,"#,
        ),
        ActorOptions::Send => (
            "3rd",
            "false",
            r#"Some("nosuspend" | "noconnect") => (),
               Some("priority") => settings = true,"#,
        ),
    };
    let failure = |details| {
        let details = format!("  * {ordinal} argument: {details}\n");
        format!("return Err(RuntimeError::BifArgument({details:?}))")
    };
    match shapes.list_element(ty) {
        Some(None) => default.into(),
        Some(Some(member)) => {
            let option = representation.project_operand(
                &owned("*_option", member, representation),
                member,
                Type::ATOM,
            );
            let invalid = failure("invalid option in list");
            format!(
                "{{ let mut settings = {default};
                    for _option in {value}.iter() {{
                        match {option} {{ {choices}
                            _ => {invalid},
                        }}
                    }}
                    settings
                }}"
            )
        }
        None => {
            if matches!(
                shapes.get(ty),
                Some(Shape::ImproperCons { .. } | Shape::ImproperList { .. })
            ) {
                failure("not a proper list")
            } else {
                failure("not a list")
            }
        }
    }
}

fn down_message(message: Type, representation: Representation<'_>) -> String {
    let value = down_message_value("\"DOWN\"", "pid", message, representation);
    format!("|reference, pid, reason| {value}")
}

fn down_message_value(
    tag: &str,
    object: &str,
    message: Type,
    representation: Representation<'_>,
) -> String {
    let reason = actor_message_reason(message, representation);
    let mail = representation.shapes.convert(
        &format!("crate::ExnShared::new(({tag}, reference, \"process\", {object}, {reason}))"),
        message,
        representation
            .actor_message
            .expect("monitor contributes the DOWN layout"),
    );
    format!("ActorMessage({mail})")
}

fn exit_message(message: Type, representation: Representation<'_>) -> String {
    let reason = actor_message_reason(message, representation);
    let mail = representation.shapes.convert(
        &format!("crate::ExnShared::new((\"EXIT\", sender, {reason}))"),
        message,
        representation
            .actor_message
            .expect("exit signal contributes the EXIT layout"),
    );
    format!("|sender, reason| ActorMessage({mail})")
}

fn actor_message_reason(message: Type, representation: Representation<'_>) -> String {
    let Some(Shape::Tuple(fields)) = representation.shapes.get(message) else {
        unreachable!("actor notifications use tuple layouts");
    };
    representation.shapes.convert(
        "reason.0",
        representation.actor_exit,
        *fields.last().expect("actor notification reason"),
    )
}

fn emit_actor_exit_reason(rust: &mut String, representation: Representation<'_>) {
    let ty = representation.actor_exit;
    let shapes = representation.shapes;
    let type_text = representation.rust_type(ty);
    let atom = shapes.convert("name", Type::ATOM, ty);
    let atom_name = if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(ty) {
        let index = members
            .iter()
            .position(|member| member.is_atom())
            .expect("actor exit reasons can be atoms");
        format!("if let Shape{id}::V{index}(name) = &self.0 {{ Some(*name) }} else {{ None }}")
    } else {
        "Some(self.0)".to_owned()
    };
    let text = case::value_text("&self.0", ty, representation);
    let shutdown = supervisor::is_shutdown("&self.0", ty, representation);
    writeln!(rust, "#[derive(Clone)]\nstruct ActorExitReason({type_text});\nimpl actor_runtime::ExitReason for ActorExitReason {{\n    fn atom(name: &'static str) -> Self {{ Self({atom}) }}\n    fn atom_name(&self) -> Option<&'static str> {{ {atom_name} }}\n    fn diagnostic(&self) -> String {{ self.atom_name().map(str::to_owned).unwrap_or_else(|| self.inspect()) }}\n}}\nimpl actor_runtime::ShutdownReason for ActorExitReason {{\n    fn is_shutdown(&self) -> bool {{ {shutdown} }}\n}}\nimpl ActorExitReason {{\n    fn inspect(&self) -> String {{ {text} }}\n}}\ntype ActorContext = actor_runtime::Actor<ActorMessage, ActorExitReason, ActorDictionary>;").unwrap();
    if let Some(failures) = representation.actor_failures {
        emit_actor_failures(rust, failures, representation);
    }
}

fn actor_exit_reason(error: &str, representation: Representation<'_>) -> String {
    if representation.actor_failures.is_some() {
        return format!("actor_failure_reason(&({error}))");
    }
    let source = representation.transfer_type;
    let destination = representation.actor_exit;
    let shapes = representation.shapes;
    let fallback = shapes.convert("\"error\"", Type::ATOM, destination);
    let destination_members = shapes.alternatives(&destination);
    let value = if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(source) {
        let mut code = String::from("match reason { ");
        for (index, member) in members.iter().enumerate() {
            let value = if shapes.contains_repr(destination_members, *member) {
                shapes.convert(
                    &owned("*_member", *member, representation),
                    *member,
                    destination,
                )
            } else {
                fallback.clone()
            };
            write!(code, "Shape{id}::V{index}(_member) => {value}, ").unwrap();
        }
        code.push('}');
        code
    } else if shapes.contains_repr(destination_members, source) {
        shapes.convert(
            &owned("*reason", source, representation),
            source,
            destination,
        )
    } else {
        fallback.clone()
    };
    format!(
        "ActorExitReason(match ({error}).source_error() {{ RuntimeError::Exited(TransferReason(reason)) => {value}, _ => {fallback} }})"
    )
}

/// The parts per second of a time unit held in `variable`, as an
/// `Option<i64>`: an atom's by name, or a positive integer's.
fn time_argument_lookup(variable: &str, ty: Type, shapes: &Shapes, unit: bool) -> String {
    match shapes.layout(ty) {
        (Repr::Atom, _) if unit => format!("exn_time_unit_atom({variable}).map(Integer::Small)"),
        (Repr::Integer, _) if unit => format!("exn_positive_time_unit({variable})"),
        (Repr::Integer, _) => format!("Some({variable})"),
        (Repr::Shape(id), Some(Shape::Union(members))) => {
            let mut result = format!("match {variable} {{ ");
            for (index, &member) in members.iter().enumerate() {
                let checked = time_argument_lookup("_member", member, shapes, unit);
                write!(result, "Shape{id}::V{index}(_member) => {checked}, ").unwrap();
            }
            result.push('}');
            result
        }
        _ => "None".into(),
    }
}

fn sourced_error(
    error: String,
    origin: Option<&FunctionId>,
    span: &Span,
    representation: Representation<'_>,
) -> String {
    match origin {
        Some(origin) if representation.locates_failures => {
            located_error(error, origin, span, representation)
        }
        _ => error,
    }
}

/// The error with its place, also for the report of a program that handles no
/// error.
fn reported_error(
    error: String,
    origin: Option<&FunctionId>,
    span: &Span,
    representation: Representation<'_>,
) -> String {
    match origin {
        Some(origin) => located_error(error, origin, span, representation),
        None => error,
    }
}

fn located_error(
    error: String,
    origin: &FunctionId,
    span: &Span,
    representation: Representation<'_>,
) -> String {
    let origin = source_frame(origin, span, representation);
    format!(
        "RuntimeError::Source(Box::new(SourceFailure {{ cause: {error}, origin: {origin}, partial: false, error_info: false, library: &[], origin_replaced: false, origin_arguments: None, builtin: None, callers: Vec::new() }}))"
    )
}

/// The place of an error whose built-in frame is missing, because its
/// arguments cannot be kept. A handler that reads its stack stops the program.
fn partial_error(
    error: &str,
    origin: &FunctionId,
    span: &Span,
    representation: Representation<'_>,
) -> String {
    let origin = source_frame(origin, span, representation);
    format!("({error}).placed({origin})")
}

fn source_frame(origin: &FunctionId, span: &Span, representation: Representation<'_>) -> String {
    let files = representation.compiled_frame_files;
    let file = files
        .get(origin)
        .or_else(|| files.get(&frame_file::enclosing_definition(origin)?))
        .filter(|(source, _)| *source == span.file.as_str())
        .map_or_else(
            || source_map::frontend_relative(&span.file, representation.frontend_directory),
            |(_, file)| Cow::Borrowed(*file),
        );
    format!(
        "SourceFrame {{ module: {:?}, function: {:?}, arity: {}, file: {:?}, line: {}, column: {} }}",
        origin.module, origin.name, origin.arity, file, span.line, span.column
    )
}

fn bif_error(
    expression: &TypedExpr,
    function: &str,
    variant: &str,
    arguments: Option<Type>,
    values: impl FnOnce(Type) -> String,
    representation: Representation<'_>,
) -> String {
    located_bif_error(
        expression,
        function,
        format!("RuntimeError::{variant}"),
        arguments,
        values,
        representation,
    )
}

fn located_bif_error(
    expression: &TypedExpr,
    function: &str,
    error: String,
    arguments: Option<Type>,
    values: impl FnOnce(Type) -> String,
    representation: Representation<'_>,
) -> String {
    located_bif_error_in(
        expression,
        ("erlang", function, "erl_erts_errors"),
        error,
        arguments,
        values,
        representation,
    )
}

/// The error of a built-in with its frame and arguments, where a handler
/// reads them. `names` are the variables that hold the operands.
fn located_builtin(
    expression: &TypedExpr,
    error: &str,
    names: &[&str],
    representation: Representation<'_>,
) -> Option<String> {
    let call = expression.kind.builtin_call()?;
    let shapes = representation.shapes;
    let origin = representation
        .actor_frames
        .get(&actor_frames::site(expression))?;
    let failures = representation.actor_failures;
    let Some(arguments) =
        failures.and_then(|failures| call.argument_list(&failures.argument_lists, shapes))
    else {
        return (representation.reports_places && !replaces_caller(expression, representation))
            .then(|| partial_error(error, origin, &expression.span, representation));
    };
    let values = |arguments| {
        let element = list_element(arguments, shapes).expect("BIF arguments have an element");
        let operands = call.operands.iter().zip(names);
        operands
            .map(|(operand, name)| {
                let value = owned(name, operand.ty, representation);
                shapes.convert(&value, operand.ty, element)
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    Some(located_bif_error_in(
        expression,
        (call.module, call.function, call.error_info()),
        error.into(),
        Some(arguments),
        values,
        representation,
    ))
}

/// The statements of a built-in, with the frame on each error they return.
/// They must not move the operands, which the frame holds as well.
fn located_body(
    expression: &TypedExpr,
    names: &[&str],
    body: String,
    representation: Representation<'_>,
) -> String {
    match located_builtin(expression, "error", names, representation) {
        Some(error) => {
            let result = representation.rust_type(expression.ty);
            format!(
                "(|| -> Result<{result}, RuntimeError> {{ Ok({{ {body} }}) }})().map_err(|error| {error})?"
            )
        }
        None => body,
    }
}

fn located_bif_error_in(
    expression: &TypedExpr,
    (module, function, error_info_module): (&str, &str, &str),
    error: String,
    arguments: Option<Type>,
    values: impl FnOnce(Type) -> String,
    representation: Representation<'_>,
) -> String {
    if let Some(arguments) = arguments
        && let Some(failures) = representation.actor_failures
        && failures
            .builtin_arguments
            .contains_key(&representation.shapes.repr(arguments))
        && let Some(origin) = representation
            .actor_frames
            .get(&actor_frames::site(expression))
    {
        let member = representation
            .exception_member(&arguments)
            .expect("actor BIF arguments retained");
        let frame = source_frame(origin, &expression.span, representation);
        let values = values(arguments);
        let replaces_caller = replaces_caller(expression, representation);
        // Only a call of the ets module binds the error to this name.
        let cause = if module == "ets" {
            "error.table_cause()"
        } else {
            "None"
        };
        format!(
            "RuntimeError::Source(Box::new(SourceFailure {{ origin: {frame}, partial: false, error_info: false, library: &[], origin_replaced: {replaces_caller}, origin_arguments: None, builtin: Some(BuiltinFrame {{ module: {module:?}, function: {function:?}, error_info_module: {error_info_module:?}, error_info_cause: {cause}, arguments: Box::new(MatchExceptionTerm::V{member}(List::from_array([{values}]))) }}), callers: Vec::new(), cause: {error} }}))"
        )
    } else if representation.reports_places
        && !replaces_caller(expression, representation)
        && let Some(origin) = representation
            .actor_frames
            .get(&actor_frames::site(expression))
    {
        partial_error(&error, origin, &expression.span, representation)
    } else {
        error
    }
}

/// Whether the call took the place of the function that it is in.
fn replaces_caller(expression: &TypedExpr, representation: Representation<'_>) -> bool {
    let site = actor_frames::site(expression);
    representation.replaced_callers.contains_key(&site)
}

/// The call that gives an error the place of this expression. Without the
/// frames of its library or built-in function, only reports and exit reasons
/// use the place.
fn placed(expression: &TypedExpr, representation: Representation<'_>) -> Option<String> {
    let origin = representation
        .actor_frames
        .get(&actor_frames::site(expression))?;
    let frame = source_frame(origin, &expression.span, representation);
    if let Some(library) = library_frames::slice(&expression.kind) {
        let replaced = replaces_caller(expression, representation);
        return Some(format!(".placed_library({library}, {frame}, {replaced})"));
    }
    representation
        .reports_places
        .then(|| format!(".placed({frame})"))
}

fn place_error(expression: &TypedExpr, representation: Representation<'_>) -> Option<String> {
    let placed = placed(expression, representation)?;
    Some(format!(".map_err(|error| error{placed})"))
}

/// Gives the errors of an open block from `start` on the place of the
/// expression. The operands come before `start`: they have their own places,
/// and may wait. The block ends with the text.
fn place_rest(
    rust: &mut String,
    start: usize,
    expression: &TypedExpr,
    representation: Representation<'_>,
) {
    let Some(place) = place_error(expression, representation) else {
        return;
    };
    let rest = rust.split_off(start);
    let body = rest
        .trim_end()
        .strip_suffix('}')
        .expect("the block ends here");
    let statements = body.trim_start_matches([';', ' ']);
    let result = representation.rust_type(expression.ty);
    write!(
        rust,
        "; (|| -> Result<{result}, RuntimeError> {{ Ok({{ {statements} }}) }})(){place}? }}"
    )
    .unwrap();
}

fn bad_argument_binary(value: &str, ty: Type, representation: Representation<'_>) -> String {
    let reason = match representation.exception_member(&ty) {
        Ok(member) => format!(
            r#"Some(Box::new(MatchExceptionTerm::V{member}(crate::ExnShared::new(("badarg", {value})))))"#
        ),
        Err(_) => "None".to_owned(),
    };
    format!("RuntimeError::BadArgumentValue(inspect_binary({value}.as_bytes()), {reason})")
}

fn enumerable_error_fields(representation: Representation<'_>) -> &'static str {
    if representation.owned_binary {
        r#"Binary::Literal(b""), "Elixir.Enumerable", *_atom"#
    } else {
        r#"b"" as &'static [u8], "Elixir.Enumerable", *_atom"#
    }
}

/// The pattern of the error of a library function, and its exception.
fn library_value(exception: LibraryException, error: &str) -> (&'static str, String) {
    let (pattern, message) = match exception {
        LibraryException::EmptyEnumeration => (
            "RuntimeError::EmptyEnumeration",
            "EMPTY_ENUMERATION_MESSAGE.into()".to_owned(),
        ),
        LibraryException::RegexCompile => (
            "RuntimeError::RegexCompile(..) | RuntimeError::RegexPattern(..)",
            format!("{error}.regex_compile_message()"),
        ),
        LibraryException::RegexLimit => (
            "RuntimeError::RegexLimit(..)",
            format!("{error}.system_limit_message()"),
        ),
    };
    let value = format!(r#"crate::ExnShared::new(("true", Binary::from_buffer({message})))"#);
    (pattern, value)
}

fn catch_error_reason(layout: &CatchErrorLayout, representation: Representation<'_>) -> String {
    let shapes = representation.shapes;
    let coerce_reason = |value: &str, ty| shapes.convert(value, ty, layout.reason);
    let atom = coerce_reason("reason", Type::ATOM);
    let mut reason = format!(
        "if let Some(reason) = _try_error.raw_atom_reason() {{ Some({atom}) }} else {{ match _try_error.source_error() {{ "
    );
    let mut matches = String::new();
    let mut arities = String::new();
    let mut booleans = String::new();
    let mut terms = String::new();
    let mut raised_structs = String::new();
    let mut map_keys = String::new();
    let mut map_lookups = String::new();
    let mut explicit_map_keys = String::new();
    for &(variant, source) in &layout.variants {
        match variant {
            RawErrorKind::Raised(kind) => {
                let runtime = match kind {
                    RaiseKind::Runtime => "Raised(bytes)",
                    RaiseKind::ExplicitRuntime => "ExplicitRuntime(bytes)",
                    // Library code raises the second.
                    RaiseKind::Argument => {
                        "ExplicitArgument(bytes) | RuntimeError::RaisedArgument(bytes)"
                    }
                };
                let payload = coerce_reason(
                    r#"crate::ExnShared::new(("true", Binary::from_buffer(bytes.clone())))"#,
                    source,
                );
                write!(reason, "RuntimeError::{runtime} => Some({payload}), ").unwrap();
            }
            RawErrorKind::Library(exception) => {
                let (pattern, value) = library_value(exception, "_try_error.source_error()");
                let payload = coerce_reason(&value, source);
                write!(reason, "{pattern} => Some({payload}), ").unwrap();
            }
            RawErrorKind::UnicodeConversion(mode) => {
                let (pattern, payload) = exception::unicode_conversion_payload(
                    mode,
                    source,
                    layout.reason,
                    representation,
                );
                write!(reason, "{pattern} => Some({payload}), ").unwrap();
            }
            RawErrorKind::EnumerableAtom => {
                let fields = enumerable_error_fields(representation);
                let payload = coerce_reason(
                    &format!(r#"crate::ExnShared::new(("true", {fields}))"#),
                    source,
                );
                write!(
                    reason,
                    "RuntimeError::EnumerableAtom(_atom) => Some({payload}), "
                )
                .unwrap();
            }
            RawErrorKind::RaisedStruct(term) => {
                let ty = representation.rust_type(term);
                let payload = coerce_reason("_value.clone()", source);
                write!(
                    raised_structs,
                    "if let Some(_value) = _raised.value.downcast_ref::<{ty}>() {{ Some({payload}) }} else "
                ).unwrap();
            }
            RawErrorKind::Match(exception, term) => {
                let member = representation
                    .exception_member(&term)
                    .expect("caught match term retained");
                let class = exception.class();
                let payload = coerce_reason(
                    &tagged_failure_payload(exception, "value", term, representation),
                    source,
                );
                if exception == MatchException::BadArity {
                    write!(
                        arities,
                        "Some(MatchExceptionTerm::V{member}(value)) => Some({payload}), "
                    )
                    .unwrap();
                } else if exception.has_map_context() {
                    let arms = if exception == MatchException::MapKey {
                        &mut map_keys
                    } else if exception == MatchException::ExplicitMapKey {
                        &mut explicit_map_keys
                    } else {
                        &mut map_lookups
                    };
                    write!(
                        arms,
                        "Some(MatchExceptionTerm::V{member}(value)) => Some({payload}), "
                    )
                    .unwrap();
                } else {
                    write!(
                        matches,
                        "({class:?}, MatchExceptionTerm::V{member}(value)) => Some({payload}), "
                    )
                    .unwrap();
                }
            }
            RawErrorKind::Term(term) => {
                let member = representation
                    .exception_member(&term)
                    .expect("caught error term retained");
                let payload = coerce_reason(&owned("*value", term, representation), source);
                write!(
                    terms,
                    "MatchExceptionTerm::V{member}(value) => Some({payload}), "
                )
                .unwrap();
            }
            RawErrorKind::BadBoolean(term) => {
                let member = representation
                    .exception_member(&term)
                    .expect("caught boolean term retained");
                let payload = coerce_reason(
                    &format!(
                        r#"crate::ExnShared::new(("badbool", *operator, {}))"#,
                        owned("*value", term, representation)
                    ),
                    source,
                );
                write!(
                    booleans,
                    "MatchExceptionTerm::V{member}(value) => Some({payload}), "
                )
                .unwrap();
            }
        }
    }
    if !matches.is_empty() {
        write!(reason, "RuntimeError::TypedMatchException {{ class, term, .. }} => match (*class, term.as_ref()) {{ {matches} _ => None, }}, ").unwrap();
    }
    if !arities.is_empty() {
        write!(reason, "RuntimeError::BadArity(failure) => match failure.term.as_deref() {{ {arities} _ => None, }}, ").unwrap();
    }
    if !booleans.is_empty() {
        write!(reason, "RuntimeError::TypedBadBoolean(operator, term) => match term.as_ref() {{ {booleans} _ => None, }}, ").unwrap();
    }
    if !terms.is_empty() {
        write!(
            reason,
            "RuntimeError::TypedErlang(term) | RuntimeError::BadArgumentValue(_, Some(term)) => match term.as_ref() {{ {terms} _ => None, }}, "
        )
        .unwrap();
    }
    // A raised struct is caught as the value it was raised with, taken back
    // as one of the layouts the protected body raises.
    if !raised_structs.is_empty() {
        write!(
            reason,
            "RuntimeError::Exception(_raised) => {{ {raised_structs} {{ None }} }}, RuntimeError::KeyStruct(_raised) => {{ {raised_structs} {{ None }} }}, "
        )
        .unwrap();
    }
    if !map_keys.is_empty() {
        write!(reason, "RuntimeError::MapKey {{ payload, .. }} => match payload.as_deref() {{ {map_keys} _ => None, }}, ").unwrap();
    }
    if !map_lookups.is_empty() {
        write!(reason, "RuntimeError::MapLookup {{ payload, explicit: false, .. }} => match payload.as_deref() {{ {map_lookups} _ => None, }}, ").unwrap();
    }
    if !explicit_map_keys.is_empty() {
        write!(reason, "RuntimeError::MapLookup {{ payload, explicit: true, .. }} => match payload.as_deref() {{ {explicit_map_keys} _ => None, }}, ").unwrap();
    }
    reason.push_str("_ => None, } }");
    reason
}

/// The Erlang term of a failure whose value has the type `ty`. The error of a
/// missing key keeps a tuple of the key and the map.
fn tagged_failure_payload(
    exception: MatchException,
    value: &str,
    ty: Type,
    representation: Representation<'_>,
) -> String {
    let tag = exception.erlang_tag();
    let field = |index: usize| {
        let Some(Shape::Tuple(fields)) = representation.shapes.get(ty) else {
            unreachable!("a key error keeps a tuple");
        };
        owned(&format!("{value}.{index}"), fields[index], representation)
    };
    match exception {
        MatchException::MapKey | MatchException::ExplicitMapKey => {
            format!(
                "crate::ExnShared::new(({tag:?}, {}, {}))",
                field(0),
                field(1)
            )
        }
        MatchException::MapLookup => {
            format!("crate::ExnShared::new(({tag:?}, {}))", field(0))
        }
        _ => {
            let value = owned(&format!("*{value}"), ty, representation);
            format!("crate::ExnShared::new(({tag:?}, {value}))")
        }
    }
}

fn builtin_function_clause(formatted: &str) -> String {
    let function = builtin_function_info(formatted);
    format!("RuntimeError::SourceFunctionClause({function}, None)")
}

fn builtin_function_info(formatted: &str) -> String {
    let (qualified, arity) = formatted.rsplit_once('/').expect("builtin signature arity");
    let (module, name) = qualified.split_once('.').expect("builtin signature name");
    let module = module
        .strip_prefix(':')
        .map_or_else(|| format!("Elixir.{module}"), str::to_owned);
    let name = name.trim_matches('"');
    format!(
        "&FunctionClauseInfo {{ module: {module:?}, name: {name:?}, arity: {arity}, formatted: {formatted:?} }}"
    )
}

fn emit_function_clause_messages(rust: &mut String, program: &Program) {
    let mut signatures = BTreeMap::new();
    for function in program.functions.values() {
        function.body.walk(&mut |expression| {
            if let ExprKind::Case {
                exhaustive: false,
                failure: crate::analysis::MatchFailure::Function(_, _, Some(mfa)),
                ..
            } = &expression.kind
            {
                signatures.insert(&mfa.id, &mfa.formatted);
            }
        });
    }
    rust.push_str("fn function_clause_message(module: &str, name: &str, arity: &str) -> String {\n    match (module, name, arity) {\n        (_, \"nil\", _) => \"no function clause matches\".into(),\n");
    for (id, formatted) in signatures {
        let message = format!("no function clause matching in {formatted}");
        writeln!(
            rust,
            "        ({:?}, {:?}, {:?}) => {message:?}.into(),",
            id.module,
            id.name,
            id.arity.to_string()
        )
        .unwrap();
    }
    rust.push_str(r#"        _ => format!("no function clause matching in {}.{}/{}", inspect_atom(module), atom_function_name(name), arity),
    }
}
"#);
}

fn emit_actor_failures(
    rust: &mut String,
    failures: &ActorFailures,
    representation: Representation<'_>,
) {
    let shapes = representation.shapes;

    let target = representation.actor_exit;
    let generic = actor_exit_reason(
        "error",
        Representation {
            actor_failures: None,
            ..representation
        },
    );
    let fallback = shapes.convert("\"error\"", Type::ATOM, target);
    // A library call that was the last call of the process, and of each function
    // before it, leaves no frame of the program.
    let empty = empty_list(failures.raised_stack, representation);
    let without_frames = |pattern: &str, value: &str, layout: &FailureLayout| {
        let payload = representation.rust_type(layout.payload);
        let reason = shapes.convert("reason", layout.reason, target);
        format!(
            "        {pattern} => {{ let exception: {payload} = {value}; let reason = crate::ExnShared::new((exception, {empty})); return ActorExitReason({reason}); }},\n"
        )
    };
    let mut unplaced = String::new();
    rust.push_str("fn actor_failure_reason(error: &RuntimeError) -> ActorExitReason {\n    if let RuntimeError::Source(failure) = error && !matches!(&failure.cause, RuntimeError::Exited(_)) { return ActorExitReason(match &failure.cause {\n");
    for (&kind, layout) in &failures.raised {
        let (variant, metadata) = match kind {
            RaiseKind::Runtime => ("Raised(bytes)", true),
            RaiseKind::ExplicitRuntime => ("ExplicitRuntime(bytes)", false),
            // Library code raises the second.
            RaiseKind::Argument => (
                "ExplicitArgument(bytes) | RuntimeError::RaisedArgument(bytes)",
                false,
            ),
        };
        let payload = representation.rust_type(layout.payload);
        let reason = shapes.convert("reason", layout.reason, target);
        let value = "crate::ExnShared::new((\"true\", Binary::from_buffer(bytes.clone())))";
        writeln!(rust, "        RuntimeError::{variant} => {{ let exception: {payload} = {value}; let reason = crate::ExnShared::new((exception, raised_stack(failure, {metadata}, None))); {reason} }},").unwrap();
        if kind == RaiseKind::Argument {
            unplaced.push_str(&without_frames(
                "RuntimeError::RaisedArgument(bytes)",
                value,
                layout,
            ));
        }
    }
    for (&exception, layout) in &failures.library {
        let (pattern, value) = library_value(exception, "failure.cause");
        let payload = representation.rust_type(layout.payload);
        let reason = shapes.convert("reason", layout.reason, target);
        writeln!(rust, "        {pattern} => {{ let exception: {payload} = {value}; let reason = crate::ExnShared::new((exception, raised_stack(failure, !failure.partial && failure.cause.has_exception_info(), None))); {reason} }},").unwrap();
        let (pattern, value) = library_value(exception, "error");
        unplaced.push_str(&without_frames(pattern, &value, layout));
    }
    if let Some(layout) = &failures.arithmetic {
        let reason = shapes.convert("reason", layout.reason, target);
        writeln!(rust, r#"        RuntimeError::ArithmeticCall(..) => {{ let reason = crate::ExnShared::new(("badarith", source_stack(failure, false, None))); {reason} }},"#).unwrap();
    }
    if let Some(layout) = failures.raised_arithmetic {
        let reason = shapes.convert("reason", layout, target);
        writeln!(rust, r#"        RuntimeError::Arithmetic => {{ let reason = crate::ExnShared::new(("badarith", source_stack(failure, false, None))); {reason} }},"#).unwrap();
    }
    if let Some(layout) = failures.cond_clause {
        let reason = shapes.convert("reason", layout, target);
        writeln!(rust, r#"        RuntimeError::CondClause => {{ let reason = crate::ExnShared::new(("cond_clause", source_stack(failure, false, None))); {reason} }},"#).unwrap();
    }
    if let Some(layout) = failures.timeout_value {
        let reason = shapes.convert("reason", layout, target);
        writeln!(rust, r#"        RuntimeError::InvalidTimeout => {{ let reason = crate::ExnShared::new(("timeout_value", source_stack(failure, false, None))); {reason} }},"#).unwrap();
    }
    if let Some(layout) = failures.badarg {
        let reason = shapes.convert("reason", layout, target);
        writeln!(rust, r#"        cause if cause.raw_atom_reason() == Some("badarg") => {{ let reason = crate::ExnShared::new(("badarg", source_stack(failure, false, None))); {reason} }},"#).unwrap();
    }
    if let Some(layout) = failures.erlang_atom {
        let reason = shapes.convert("reason", layout, target);
        let traced = if representation.traced_atom {
            " | RuntimeError::TracedAtom { reason, .. }"
        } else {
            ""
        };
        writeln!(rust, r#"        RuntimeError::ErlangAtom {{ reason, .. }}{traced} => {{ let reason = crate::ExnShared::new((*reason, source_stack(failure, false, None))); {reason} }},"#).unwrap();
    }
    if !failures.erlang.is_empty() {
        rust.push_str("        RuntimeError::TypedErlang(term) => match term.as_ref() {\n");
        for layout in failures.erlang.values() {
            let member = representation
                .exception_member(&layout.payload)
                .expect("actor Erlang error payload retained");
            let reason = shapes.convert("reason", layout.reason, target);
            let term = owned("*term", layout.payload, representation);
            writeln!(rust, "            MatchExceptionTerm::V{member}(term) => {{ let reason = crate::ExnShared::new(({term}, source_stack(failure, false, None))); {reason} }},").unwrap();
        }
        writeln!(rust, "            _ => {fallback},\n        }},").unwrap();
    }
    if let Some(layout) = &failures.function_clause {
        let reason = shapes.convert("reason", layout.reason, target);
        writeln!(rust, r#"        RuntimeError::TypedFunctionClause {{ .. }} => {{ let reason = crate::ExnShared::new(("function_clause", source_stack(failure, false, None))); {reason} }},"#).unwrap();
    }
    if !failures.matched.is_empty() {
        let mut arities = String::new();
        let mut map_keys = String::new();
        let mut map_lookups = String::new();
        let mut explicit_map_keys = String::new();
        rust.push_str("        RuntimeError::TypedMatchException { class, term, .. } => match (*class, term.as_ref()) {\n");
        for (&(exception, _), (ty, layout)) in &failures.matched {
            let member = representation
                .exception_member(ty)
                .expect("actor exception payload retained");
            let class = exception.class();
            let payload = representation.rust_type(layout.payload);
            let value = tagged_failure_payload(exception, "term", *ty, representation);
            let reason = shapes.convert("reason", layout.reason, target);
            let outcome = format!(
                "{{ let payload: {payload} = {value}; let reason = crate::ExnShared::new((payload, source_stack(failure, false, None))); {reason} }}"
            );
            if exception == MatchException::BadArity {
                writeln!(
                    arities,
                    "            Some(MatchExceptionTerm::V{member}(term)) => {outcome},"
                )
                .unwrap();
            } else if exception.has_map_context() {
                let arms = if exception == MatchException::MapKey {
                    &mut map_keys
                } else if exception == MatchException::ExplicitMapKey {
                    &mut explicit_map_keys
                } else {
                    &mut map_lookups
                };
                writeln!(
                    arms,
                    "            Some(MatchExceptionTerm::V{member}(term)) => {outcome},"
                )
                .unwrap();
            } else {
                writeln!(
                    rust,
                    "            ({class:?}, MatchExceptionTerm::V{member}(term)) => {outcome},"
                )
                .unwrap();
            }
        }
        writeln!(rust, "            _ => {fallback},\n        }},").unwrap();
        if !arities.is_empty() {
            writeln!(rust, "        RuntimeError::BadArity(error) => match error.term.as_deref() {{\n{arities}            _ => {fallback},\n        }},").unwrap();
        }
        if !map_keys.is_empty() {
            writeln!(rust, "        RuntimeError::MapKey {{ payload, .. }} => match payload.as_deref() {{\n{map_keys}            _ => {fallback},\n        }},").unwrap();
        }
        if !map_lookups.is_empty() {
            writeln!(rust, "        RuntimeError::MapLookup {{ payload, explicit: false, .. }} => match payload.as_deref() {{\n{map_lookups}            _ => {fallback},\n        }},").unwrap();
        }
        if !explicit_map_keys.is_empty() {
            writeln!(rust, "        RuntimeError::MapLookup {{ payload, explicit: true, .. }} => match payload.as_deref() {{\n{explicit_map_keys}            _ => {fallback},\n        }},").unwrap();
        }
    }
    if !failures.bad_boolean.is_empty() {
        rust.push_str(
            "        RuntimeError::TypedBadBoolean(operation, term) => match term.as_ref() {\n",
        );
        for (ty, layout) in failures.bad_boolean.values() {
            let member = representation
                .exception_member(ty)
                .expect("actor boolean error payload retained");
            let payload = representation.rust_type(layout.payload);
            let reason = shapes.convert("reason", layout.reason, target);
            let term = owned("*term", *ty, representation);
            writeln!(rust, "            MatchExceptionTerm::V{member}(term) => {{ let payload: {payload} = crate::ExnShared::new((\"badbool\", *operation, {term})); let reason = crate::ExnShared::new((payload, source_stack(failure, false, None))); {reason} }},").unwrap();
        }
        writeln!(rust, "            _ => {fallback},\n        }},").unwrap();
    }
    if !failures.exceptions.is_empty() {
        let reason = |ty: Type, layout: &FailureLayout| {
            let name = representation.rust_type(ty);
            let reason = shapes.convert("reason", layout.reason, target);
            format!(
                "if let Some(value) = value.downcast_ref::<{name}>() {{ let reason = crate::ExnShared::new((value.clone(), raised_stack(failure, error.error_info, None))); {reason} }} else "
            )
        };
        let arms: String = failures
            .exceptions
            .values()
            .map(|layout| reason(layout.payload, layout))
            .collect();
        writeln!(rust, "        RuntimeError::KeyStruct(error) => {{ let value: &dyn std::any::Any = error.value.as_ref(); {arms}{{ {fallback} }} }},").unwrap();
        writeln!(rust, "        RuntimeError::Exception(error) => {{ let value: &dyn std::any::Any = error.value.as_ref(); {arms}{{ {fallback} }} }},").unwrap();
    }
    if !failures.thrown.is_empty() {
        let source = representation.transfer_type;
        let thrown = |ty, value: &str| {
            failures.thrown.get(&shapes.repr(ty)).map_or(fallback.clone(), |layout| {
                let payload = representation.rust_type(layout.payload);
                let reason = shapes.convert("reason", layout.reason, target);
                format!("{{ let payload: {payload} = crate::ExnShared::new((\"nocatch\", ({value}).clone())); let reason = crate::ExnShared::new((payload, source_stack(failure, false, None))); {reason} }}")
            })
        };
        rust.push_str("        RuntimeError::Thrown(TransferReason(value)) => ");
        if let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(source) {
            rust.push_str("match value { ");
            for (index, &ty) in members.iter().enumerate() {
                rust.push_str(&layout::variant_arm(id, index, &thrown(ty, "*member")));
            }
            rust.push_str("},\n");
        } else {
            writeln!(rust, "{},", thrown(source, "*value")).unwrap();
        }
    }
    // Without places, any missing frame would look like this.
    let unplaced = if unplaced.is_empty() || !representation.reports_places {
        String::new()
    } else {
        format!("    match error {{\n{unplaced}        _ => {{}}\n    }}\n")
    };
    writeln!(
        rust,
        "        _ => {fallback},\n    }}); }}\n{unplaced}    {generic}\n}}"
    )
    .unwrap();
}

fn monitor_message_matches(value: &str, ty: Type, reference: Type, shapes: &Shapes) -> String {
    match shapes.get(ty) {
        Some(Shape::Tuple(fields)) if fields.len() == 5 => {
            let field = format!("&({value}).1");
            references::equivalent(&field, fields[1], "&_reference", reference, shapes)
        }
        Some(Shape::Union(members)) => {
            let Repr::Shape(id) = shapes.repr(ty) else {
                unreachable!()
            };
            let mut code = format!("match {value} {{ ");
            for (index, member) in members.iter().enumerate() {
                let predicate = monitor_message_matches("_member", *member, reference, shapes);
                write!(code, "Shape{id}::V{index}(_member) => {predicate}, ").unwrap();
            }
            code.push('}');
            code
        }
        _ => "false".into(),
    }
}

fn transfer_variant(kind: TransferKind) -> &'static str {
    match kind {
        TransferKind::Throw => "Thrown",
        TransferKind::Exit => "Exited",
    }
}

fn string_chars(value: &str, ty: Type, representation: Representation<'_>) -> String {
    match representation.shapes.layout(ty) {
        (Repr::Binary, _) => value.into(),
        (Repr::Atom, _) => {
            let bytes = format!("if {value} == \"nil\" {{ &[] }} else {{ {value}.as_bytes() }}");
            if representation.owned_binary {
                format!("Binary::Literal({bytes})")
            } else {
                bytes
            }
        }
        (Repr::Integer, _) => {
            let radix = if representation.bigint {
                "Integer::Small(10)"
            } else {
                "10i64"
            };
            format!("format_integer({value}, {radix})?")
        }
        (Repr::Float, _) => format!("format_float(f64::from_bits({value}.0))"),
        (Repr::Shape(id), Some(Shape::Union(members))) => {
            let mut arms = format!("match {value} {{ ");
            for (index, member) in members.iter().enumerate() {
                let formatted = string_chars("_item", *member, representation);
                write!(arms, "Shape{id}::V{index}(_item) => {formatted}, ").unwrap();
            }
            arms.push('}');
            arms
        }
        (Repr::BinaryList, _) | (_, Some(Shape::List(_) | Shape::ListPrefix { .. })) => {
            format!("chardata_to_binary(&{value}, ChardataMode::Binary)?")
        }
        _ => unreachable!("validated String.Chars layout"),
    }
}

fn exit_status(value: &str, ty: Type, representation: Representation<'_>) -> String {
    match representation.shapes.layout(ty) {
        (Repr::Atom, _) => {
            format!("matches!(*({value}), \"normal\" | \"shutdown\").then_some(Ok(0))")
        }
        (Repr::Shape(id), Some(Shape::Union(members))) => {
            let mut status = format!("match {value} {{ ");
            for (index, member) in members.iter().enumerate() {
                let expression = exit_status("_member", *member, representation);
                write!(status, "Shape{id}::V{index}(_member) => {expression}, ").unwrap();
            }
            status.push('}');
            status
        }
        (_, Some(Shape::Tuple(fields))) if fields.len() == 2 => {
            let tag = tuple_exit_status(&format!("&({value}).0"), fields[0], representation, true);
            let status =
                tuple_exit_status(&format!("&({value}).1"), fields[1], representation, false);
            format!("if {tag} {{ {status} }} else {{ None }}")
        }
        _ => "None".into(),
    }
}

fn tuple_exit_status(
    value: &str,
    ty: Type,
    representation: Representation<'_>,
    tag: bool,
) -> String {
    if let (Repr::Shape(id), Some(Shape::Union(members))) = representation.shapes.layout(ty) {
        let mut status = format!("match {value} {{ ");
        for (index, member) in members.iter().enumerate() {
            let expression = tuple_exit_status("_member", *member, representation, tag);
            write!(status, "Shape{id}::V{index}(_member) => {expression}, ").unwrap();
        }
        status.push('}');
        return status;
    }
    if tag {
        return if ty.is_atom() {
            format!("*({value}) == \"shutdown\"")
        } else {
            "false".into()
        };
    }
    match (ty, representation.bigint) {
        (Type::Integer, false) => format!(
            "Some(if *({value}) >= 0 {{ Ok(*({value}) as u8) }} else {{ Err(({value}).to_string()) }})"
        ),
        (Type::Integer, true) => format!(
            "Some(match {value} {{ Integer::Small(number) if *number >= 0 => Ok(*number as u8), Integer::Big(number) if number.as_ref() >= &IBig::from(0) => Ok(integer_magnitude(number.as_ref()).to_le_bytes()[0]), number => Err(number.to_string()), }})"
        ),
        _ => "Some(Ok(0))".into(),
    }
}

fn emit_match_exception_terms(rust: &mut String, representation: Representation<'_>) {
    rust.push_str("\nenum MatchExceptionTerm {\n");
    for (member, &ty) in representation.match_exception_terms.iter().enumerate() {
        writeln!(rust, "    V{member}({}),", representation.rust_type(ty)).unwrap();
    }
    // Without a term, the enum is empty and nothing is ever written.
    let formatter = if representation.match_exception_terms.is_empty() {
        "_"
    } else {
        "f"
    };
    write!(rust, "}}\n\nimpl std::fmt::Debug for MatchExceptionTerm {{\n    fn fmt(&self, {formatter}: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {{\n        match *self {{\n").unwrap();
    for (member, &ty) in representation.match_exception_terms.iter().enumerate() {
        let text = case::term_text("_term", ty, representation);
        writeln!(
            rust,
            "            Self::V{member}(ref _term) => f.write_str(&({text})),"
        )
        .unwrap();
    }
    rust.push_str("        }\n    }\n}\n");
}

fn match_exception_value(ty: Type, representation: Representation<'_>) -> String {
    let shapes = representation.shapes;
    let allowed = shapes.alternatives(&ty);
    let mut value = String::from("match _term.as_ref() { ");
    // An enum without variants still needs an arm behind a reference.
    let mut others = representation.match_exception_terms.is_empty();
    for (member, &source) in representation.match_exception_terms.iter().enumerate() {
        if shapes
            .alternatives(&source)
            .iter()
            .all(|ty| shapes.contains_repr(allowed, *ty))
        {
            let term = shapes.convert(&owned("*_term", source, representation), source, ty);
            write!(value, "MatchExceptionTerm::V{member}(_term) => {term}, ").unwrap();
        } else {
            others = true;
        }
    }
    if others {
        value.push_str("_ => return Err(_try_error), ");
    }
    value.push('}');
    value
}

fn inspect_scalar(name: &str, ty: Type, shapes: &Shapes) -> String {
    match shapes.repr(ty) {
        Repr::Atom => format!("inspect_atom_value({name})"),
        Repr::Integer => format!("Binary::from_buffer({name}.to_string().into_bytes())"),
        Repr::Float => format!("inspect_float(f64::from_bits({name}.0))"),
        Repr::Binary => {
            format!("Binary::from_buffer(inspect_binary({name}.as_bytes()).into_bytes())")
        }
        Repr::Bitstring => format!(
            "Binary::from_buffer({name}.bit_view().inspect_segments_with_limit(200).into_bytes())"
        ),
        Repr::Shape(id) => {
            let Some(Shape::Union(members)) = shapes.get(ty) else {
                unreachable!("analysis admits only typed scalars");
            };
            let mut result = format!("match {name} {{ ");
            for (index, &member) in members.iter().enumerate() {
                let printed = inspect_scalar("_member", member, shapes);
                write!(result, "Shape{id}::V{index}(_member) => {printed}, ").unwrap();
            }
            result.push('}');
            result
        }
        Repr::BinaryList => unreachable!("analysis admits only typed scalars"),
    }
}

fn caught_value(ty: Type, representation: Representation<'_>) -> String {
    let global = representation.transfer_type;
    let owned = |ty| {
        if needs_clone(ty, representation) {
            "_reason.clone()"
        } else {
            "*_reason"
        }
    };
    if representation.shapes.same_repr(ty, global) {
        return owned(ty).into();
    }
    let shapes = representation.shapes;
    let (Repr::Shape(id), Some(Shape::Union(members))) = shapes.layout(global) else {
        unreachable!("a catch reason is a subset of the transfer types");
    };
    let allowed = shapes.alternatives(&ty);
    let mut value = String::from("match _reason { ");
    for (index, &member) in members.iter().enumerate() {
        if shapes.contains_repr(allowed, member) {
            let result = shapes.convert(owned(member), member, ty);
            write!(value, "Shape{id}::V{index}(_reason) => {result}, ").unwrap();
        }
    }
    value.push_str("_ => return Err(_try_error), }");
    value
}

fn emit_rescue_result<'a>(
    body: &'a TypedExpr,
    target: Type,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    if body.diverges() {
        expression(body, indices, rust, line, mappings, representation);
        return;
    }
    write!(
        rust,
        "{{ let _handled: {} = ",
        representation.rust_type(body.ty)
    )
    .unwrap();
    expression(body, indices, rust, line, mappings, representation);
    let result = representation.shapes.convert("_handled", body.ty, target);
    write!(rust, "; {result} }}").unwrap();
}

fn optional_guard_place(binding: u32, representation: Representation<'_>) -> Option<String> {
    representation
        .optional_guard_bindings
        .is_some_and(|bindings| bindings.contains_key(&binding))
        .then(|| format!(
            "(*v{binding}.as_ref().ok_or(RuntimeError::ArgumentRange(\"guard binding is unavailable\"))?)"
        ))
}

fn borrow_expression<'a>(
    expr: &'a TypedExpr,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    let place = match &expr.kind {
        ExprKind::ActorMessage => "(*_actor_message)".to_owned(),
        ExprKind::Variable(binding) => {
            optional_guard_place(*binding, representation).unwrap_or_else(|| format!("v{binding}"))
        }
        ExprKind::CaseValue { subject, steps } => match_value(*subject, steps, representation),
        _ => {
            let bit_frame = matches!(
                expr.kind,
                ExprKind::ForItem {
                    bit_frame: true,
                    ..
                }
            );
            if bit_frame {
                rust.push_str("&(");
            } else {
                write!(
                    rust,
                    "&{{ let _value: {} = ",
                    representation.rust_type(expr.ty)
                )
                .unwrap();
            }
            let start = rust.len();
            expression(expr, indices, rust, line, mappings, representation);
            if !bit_frame {
                case::ungroup(rust, start);
            }
            rust.push_str(if bit_frame { ")" } else { "; _value }" });
            return;
        }
    };
    mappings.push(Mapping {
        generated_line: line,
        node: &expr.id,
        source: &expr.span,
    });
    write!(rust, "&({place})").unwrap();
}

fn match_value(subject: usize, steps: &[MatchStep], representation: Representation<'_>) -> String {
    // Field reads on a binary subject use the view bound for the whole case.
    let mut value = if matches!(
        steps.first(),
        Some(MatchStep::Bits { .. } | MatchStep::Slice { .. })
    ) && view::use_view(subject)
    {
        format!("_case_view{subject}")
    } else {
        format!("(*_case_subject{subject})")
    };
    for step in steps {
        match step {
            MatchStep::Field(index) => write!(value, ".{index}").unwrap(),
            MatchStep::TupleFields(id) => value = format!("_tuple{id}"),
            MatchStep::ListItem { prefix, index } => {
                value = format!("(*_list_items{prefix}[{index}])")
            }
            MatchStep::ListField { prefix, index } => {
                value = format!("_list_fields{prefix}[{index}]")
            }
            MatchStep::ListTail { prefix } => value = format!("_list_tail{prefix}"),
            MatchStep::MapValue(id) => value = format!("(*_map_value{id})"),
            MatchStep::OwnedMapValue(id) => value = format!("_map_value{id}"),
            MatchStep::StructModule(module) => value = format!("{module:?}"),
            MatchStep::Variant(id) => value = format!("(*_variant{id})"),
            MatchStep::Variants(id) => value = format!("_variants{id}"),
            MatchStep::Bits {
                start,
                end,
                order,
                signed,
                wide,
            } => {
                let integer = representation.bigint && !wide;
                let fused = match (start, end, order, wide) {
                    (
                        BitPosition::Constant(from),
                        BitPosition::Constant(to),
                        BitOrder::Big,
                        false,
                    ) if steps.len() == 1 && value == format!("_case_view{subject}") => {
                        let read = window::read(subject, *from, *to, *signed);
                        read.map(|cast| if integer { cast } else { format!("({cast})") })
                    }
                    _ => None,
                };
                let width = bit_width(*start, *end);
                let start = bit_position(*start);
                let little = little_endian(*order);
                let decode = if *wide { "wide_integer" } else { "integer" };
                value = fused.unwrap_or_else(|| {
                    let view = view::open(&value);
                    format!("{view}.{decode}({start}, {width}, {little}, {signed})")
                });
                if integer {
                    value = format!("Integer::Small({value})");
                }
            }
            MatchStep::Slice { start, end, ty } => {
                let width = bit_width(*start, *end);
                let start = bit_position(*start);
                let view = view::open(&value);
                value = match ty {
                    Type::Binary => format!("{view}.binary_slice({start}, {width})"),
                    Type::Bitstring => {
                        format!("{view}.bitstring_slice({start}, {width})")
                    }
                    Type::Shape(_) => {
                        let binary = representation.shapes.convert(
                            &format!("_view.binary_slice({start}, _width)"),
                            Type::Binary,
                            *ty,
                        );
                        let bitstring = representation.shapes.convert(
                            &format!("_view.bitstring_slice({start}, _width)"),
                            Type::Bitstring,
                            *ty,
                        );
                        let source = if view::is_open(&value) {
                            format!("let _view = {value};")
                        } else {
                            format!("let _source = &({value}); let _view = _source.bit_view();")
                        };
                        format!(
                            "{{ {source} let _width: usize = {width}; if _width.is_multiple_of(8) {{ {binary} }} else {{ {bitstring} }} }}"
                        )
                    }
                    _ => unreachable!("segment view has a bit sequence type"),
                };
            }
            MatchStep::Decoded { id, ty } => {
                value = match ty {
                    Type::Integer if representation.bigint => {
                        format!("Integer::Small(_decoded{id})")
                    }
                    Type::Integer => format!("_decoded{id}"),
                    Type::Float => format!("Float(_decoded{id})"),
                    _ => unreachable!("bit decoder result has a scalar type"),
                };
            }
        }
    }
    value
}

fn little_endian(order: BitOrder) -> &'static str {
    match order {
        BitOrder::Big => "false",
        BitOrder::Little => "true",
        BitOrder::Native => r#"cfg!(target_endian = "little")"#,
    }
}

fn finish_bit_writer(writer: &str, ty: Type, representation: Representation<'_>) -> String {
    let binary = format!("{writer}.into_binary()");
    let bitstring = format!("{writer}.into_bitstring()");
    match ty {
        Type::Binary => binary,
        Type::Bitstring => bitstring,
        Type::Shape(_) => {
            let binary = representation.shapes.convert(&binary, Type::Binary, ty);
            let bitstring = representation
                .shapes
                .convert(&bitstring, Type::Bitstring, ty);
            format!("if {writer}.bits.is_multiple_of(8) {{ {binary} }} else {{ {bitstring} }}")
        }
        _ => unreachable!("bit writer produces a bit sequence"),
    }
}

fn bit_position(position: BitPosition) -> String {
    match position {
        BitPosition::Constant(value) => value.to_string(),
        BitPosition::SegmentEnd(id) => format!("_bit_end{id}"),
    }
}

fn bit_width(start: BitPosition, end: BitPosition) -> String {
    match (start, end) {
        (BitPosition::Constant(start), BitPosition::Constant(end)) => (end - start).to_string(),
        _ => format!("{} - {}", bit_position(end), bit_position(start)),
    }
}

/// A value of its own from a place such as `_key` or `*_item`. Atoms and small
/// numbers are read, as `clone` does nothing for them.
fn owned(place: &str, ty: Type, representation: Representation<'_>) -> String {
    match (needs_clone(ty, representation), place.starts_with('*')) {
        (true, true) => format!("({place}).clone()"),
        (true, false) => format!("{place}.clone()"),
        (false, _) => place.into(),
    }
}

fn needs_clone(ty: Type, representation: Representation<'_>) -> bool {
    (representation.owned_binary && matches!(ty, Type::Binary | Type::BinaryList))
        || (representation.bigint && ty.is_integer())
        || matches!(ty, Type::Bitstring)
        || match representation.shapes.get(ty) {
            // Rust copies these: a unit value or two numbers.
            Some(Shape::Function { .. } | Shape::ActorPid | Shape::ActorReference) => false,
            Some(Shape::Closure { captures, .. }) => match captures.as_slice() {
                [] => false,
                // The environment is the captured value itself.
                [capture] if inline_closure(captures, representation.shapes) => {
                    needs_clone(*capture, representation)
                }
                _ => true,
            },
            Some(_) => true,
            None => false,
        }
}

/// Borrows a value that is about to be measured or read as bits. A binary
/// case subject is read through the view bound once for its case. A length
/// check only joins a view that the bit reads of the case already need.
fn borrow_bit_subject<'a>(
    expr: &'a TypedExpr,
    reads_bits: bool,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    match &expr.kind {
        ExprKind::CaseValue { subject, steps }
            if steps.is_empty()
                && if reads_bits {
                    view::use_view(*subject)
                } else {
                    view::view_in_use(*subject)
                } =>
        {
            mappings.push(Mapping {
                generated_line: line,
                node: &expr.id,
                source: &expr.span,
            });
            write!(rust, "_case_view{subject}").unwrap();
        }
        _ => borrow_expression(expr, indices, rust, line, mappings, representation),
    }
}

// The key error for a lookup or update that requires its key to be present.
fn missing_key_error(
    expr: &TypedExpr,
    key: &TypedExpr,
    representation: Representation<'_>,
) -> String {
    let error = if let Ok(member) = representation.exception_member(&key.ty) {
        let term = owned("_key", key.ty, representation);
        format!(
            "RuntimeError::TypedMatchException {{ class: \"KeyError\", description: None, term: Box::new(MatchExceptionTerm::V{member}({term})) }}"
        )
    } else {
        let inspected = case::value_text("&_key", key.ty, representation);
        format!("RuntimeError::Key({inspected})")
    };
    let origin = representation
        .actor_frames
        .get(&actor_frames::site(expr))
        .copied();
    reported_error(error, origin, &expr.span, representation)
}

/// The UndefinedFunctionError message, which says whether the missing
/// function's module is available. A module counts as available when a BEAM
/// node running the project could load it. Share that inventory with Code.
fn emit_undefined_function_message(rust: &mut String, program: &Program) {
    let exports = program.undefined_exports.as_deref().unwrap_or_default();
    writeln!(
        rust,
        "const SUGGESTED_EXPORTS: &[(&str, &str, usize)] = &{exports:?};"
    )
    .unwrap();
    rust.push_str(include_str!("runtime/module_hint.rs"));
    rust.push_str(
        r#"fn undefined_function_message(module: &str, function: &str, arity: &str, reason: &str) -> String {
    let formatted = format!("{}.{}/{arity}", inspect_atom(module), atom_function_name(function));
    let private = || format!("function {formatted} is undefined or private");
    let message = match reason {
        "nil" if function == "nil" || arity == "nil" => "undefined function".into(),
        "nil" if module == "nil" => format!("function {formatted} is undefined"),
        "undefined local" if module == "nil" => return format!("function {function}/{arity} is undefined (there is no such import)"),
        "nil" if module_available(module) => return private(),
        "function not exported" => return private(),
        "nil" | "module could not be loaded" => format!("function {formatted} is undefined (module {} is not available)", inspect_atom(module)),
        reason => format!("function {formatted} is undefined ({reason})"),
    };
    // Elixir suggests a missing alias for a single-segment Elixir module.
    match module.strip_prefix("Elixir.") {
        Some(rest) if !rest.contains('.') => message + ". Make sure the module name is correct and has been specified in full (or that an alias has been defined)",
        _ => message,
    }
}

"#,
    );
}
