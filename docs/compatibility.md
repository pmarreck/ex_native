# Compatibility and acceptance

The matrix tracks full requirements and gates. The [M0 report](m0.md) records the linux-amd64 bootstrap results. The [M1 report](m1.md) records compiler and application evidence for the hello-world subsets of G00, G01, and G07. The [M2 report](m2.md) records current G02 and G03 value and numeric evidence. Those gates have a broader version-1 corpus.

## Requirements

| ID | Status | Acceptance evidence |
| --- | --- | --- |
| R01 | verified | The pinned Elixir frontend captures expanded definitions for Rust lowering. G01 covers lexical resolution, macro hygiene, source locations, and the tagged exchange. |
| R02 | verified | Checked small arithmetic, overflow promotion, demotion, and separate Cargo graphs pass the M2 integer fixtures. G03 includes further numeric operations. |
| R03 | verified | The native target passes G07. The Tokio target runs typed actor applications and passes the G08 mailbox and source fixtures. |
| R04 | verified | G08–G10 cover selective receive, lifecycle signals, fault isolation, race outcomes, and supervisor startup, restart, and shutdown. |
| R05 | verified | G07 covers pruning for hello, native closures and protocol dispatch, and an actor application with selective receive. The expanded actor source leaves emitted Rust, the dependency graph, and executable bytes unchanged. |
| R06 | verified | G04–G05 cover the required patterns, guards, control flow, comprehensions, bit syntax, Unicode, and sigils for the documented static subset. |
| R07 | verified | G06 covers native loops, explicit tail transfers, typed dispatchers, and sustained actor transfers with bounded retained memory. |
| R08 | verified | Finite unions, typed dynamic-key maps, tuples, proper lists, and struct literals pass differential checks. Reached `@spec` contracts check arguments and returns for the admitted forms. |
| R09 | verified | Human compiler diagnostics show the original source line and underline the reported span. JSON diagnostics carry equivalent source coordinates and reachable call paths. G01 verifies compiler warnings, macro failures, and compile failures. Runtime traces cover the source exceptions documented under G09. |
| R10 | verified | The complete `./test` runs differential checks against pinned Elixir and executes the required Nix checks. Release mode rejects unverified, missing, duplicate, or malformed matrix rows. |
| R11 | verified | Linux amd64 builds run both native and Tokio-backed programs with only their executable mounted in an empty filesystem root. G08–G10 qualify the cooperative actor runtime on unmodified Tokio. |
| R12 | verified | The M1 hello-world graph, selected features, build trace, generated Rust, and deployment tests pass. |

## Gates

| ID | Status | Acceptance evidence |
| --- | --- | --- |
| G00 | verified | On linux-amd64, the locked `r79-2e7d42` source passed `./test`, the canonical compiler and hello builds, and `nix flake check`. A forced rebuild from the exact Git revision confirmed both outputs. `exn version --verbose` reported the build revision, Elixir 1.20.5, OTP 28.5.0.8, both protocol versions, and the pinned Rust target. See the [toolchain report](m0.md#pins-and-build-settings). |
| G01 | verified | M0 and M1 verify lexical resolution, custom macro expansion, hygienic bindings, default wrappers, and located compile failures. Two isolated compiler invocations produce identical version-1 frames. The independent decoder checks the exact integer, negative-zero bits, arbitrary binary bytes, source line, and separation from compile-time stdout. |
| G02 | verified | Differential checks cover the admitted M2 representations, finite unions, and typed dynamic-key maps. Contract and unresolved-dispatch controls verify diagnostic codes and source locations. |
| G03 | verified | Differential checks cover checked integer and float arithmetic, signed bitwise operations, scalar ordering, structural equality, exact numeric map keys, radix conversions, and error paths. The bounded and arbitrary-precision paths have independent Cargo graph checks. |
| G04 | verified | Native `case` and function clauses cover scalar and binary literals, tuples, list tails, maps, structs, aliases, repeated variables, pins, guards, and unmatched-clause errors. Tuple, list, map, and struct patterns project fields across multiple compatible runtime layouts. Tests cover list tails from literal and argv lists, pinned scalar keys, and the struct tag on plain map values. The `with` tests cover ordered evaluation, guarded generators, outer-scope `else` pins, failure values, `WithClauseError`, and `MatchError`. The suite checks guard narrowing, short-circuit behavior, nested bindings, and pipeline order. Native `for` covers list, range, and binary generators, filter bindings, stable reductions, exact uniqueness, custom collector callbacks, and tail delegation from custom enumerables to list and range reducers. The sections below describe verified closures and exception handling. A leading tuple tag narrows branch-specific layouts across calls, and the selected upstream Kernel cases verify rebinding and pinning. [Tuple fixture](../tests/m3/tuple-unions.ex) [Elixir comprehension tests](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/test/elixir/kernel/comprehension_test.exs) |
| G05 | verified | Integer segment patterns pass 544 differential combinations across widths 0–16, offsets 0–7, both byte orders, and both signedness modes. Runtime construction and matching cover integer, binary, bitstring, float, and UTF segments, with computed sizes, unaligned slices and tails, and source errors. Native binaries preserve arbitrary bytes. Tests cover typed chardata, grapheme operations, text and word sigils, the calendar sigils `~D`, `~T`, `~N`, and `~U`, and boolean matching with regex sigils. A custom macro-defined sigil passes the M1 fixture. Twenty-six upstream Regex cases qualify the admitted matching, capture, splitting, compilation, and replacement forms. [Elixir bit syntax](https://elixir.hexdocs.pm/1.20.5/Kernel.SpecialForms.html#%3C%3C%3E%3E/1) |
| G06 | verified | Native debug and release builds pass ten million transfers per call with a 256 KiB stack and a 32 MiB address-space limit. The emitted Rust uses a loop for self recursion, `become` across a compatible mutual cycle in two source modules, and a typed dispatcher for different argument layouts and runtime closure selection. An independent non-tail executable exhausts the restricted stack and succeeds on a larger stack. Debug and release actor builds pass ten million mailbox round trips with the stack limit and a 64 MiB address-space limit. At the initial qualification in `397fc88`, both actor profiles matched their zero-transfer runs at 14,373 bytes of peak requested allocation and 1,608 bytes remaining after shutdown. |
| G07 | verified | On linux-amd64, hello matches Elixir and runs in an empty filesystem root. An unused module with regex, grapheme, and word-splitting operations and an unused actor and wide-integer call leave generated Rust and executable bytes identical. Cargo builds only the application package with no active features. The stripped executable is 384,736 bytes, 12,448 above the matched Rust baseline and within the 93,072-byte budget. |
| G08 | verified | Source fixtures match Elixir for message-major selection, clause order, retained messages, guards, pins, timeout exits, and a parent-child handshake. Virtual-time tests cover arrivals during suspension and after a deadline. Root completion and failure cancel suspended children. |
| G09 | verified | Local references, PID liveness, name registration, monitors, links, and typed exit signals pass source fixtures. Source fixtures repeat registration, monitor cancellation, and unlink races 128 times in each runtime and verify normal and late monitor reasons, name cleanup, unlink-before-exit ordering, at-most-once exit delivery, and sibling progress. A fatal link notification reaches the linked process, while an unrelated sibling returns an unchanged nested map and list after the sender updates its copy. Host tests exercise unlink races and an unwinding Rust panic with explicit lifetime and per-actor isolation checks. Explicit raises and uncaught throws preserve named origins and supported non-tail caller frames. The captured anonymous raise fixture also matches the BEAM-generated frame name and captured arity. Monitors also match pinned Elixir for failed case clauses, assignments, and try-else clauses, including the original term and source frame. Division and remainder by zero preserve the raw `:badarith` reason, the Erlang operation frame with its operands, and the next Elixir source frame. Anonymous closures retain their BEAM names when bytecode inspection or verified compiler replay identifies a unique origin. Ordinary named frames use their compile-time filenames. Frame cases without a proven origin and other source exceptions use the documented fallbacks. |
| G10 | verified | Literal supervisor child specs cover all three restart strategies and policies, ordered transitions, startup rollback, restart intensity and expiry, nested escalation, cooperative shutdown, timed kill, and immediate kill. A request-and-reply service verifies monitored failure, a fresh replacement, and progress in the unaffected child. |
| G11 | planned | The `r392-235b7b` candidate passed offline static and GNU builds on Linux AMD64, static builds in a hardware-virtualized Linux ARM64 guest, builds with Apple Command Line Tools on macOS ARM64, native builds on Windows AMD64, and the host-assisted WASI workflow. The Windows ARM64 CLI, cross-built applications, and pinned hosted Rust tools run in ARM64 Wine. Experimental ARM64 OTP also ran pinned Elixir and captured source in Wine. The release SDK and native Windows ARM64 verification remain open. [Release checklist](release-checklist.md) [Dependency licenses](dependencies.md) [Portable tooling decision](decisions/0005-portable-tooling.md) |

## Upstream test coverage

The checks run selected pinned Kernel cases and the pinned Bitwise, Range, Map, Integer, Regex, List, String, Kernel.Sigils, Kernel.With, Kernel.Comprehension, and Inspect atom, number, bitstring, tuple, list, and map modules in ExUnit, plus the Regex and external Erlang function inspection cases. Elixir 1.20.5 passes 402 tests and 560 doctests. Native builds execute 234 selected cases, with ten Bitwise, two Range, eight Map, sixteen Kernel, twelve Integer, twenty-six Regex, twelve List, thirty String, eight sigil, twelve `with`, forty-one comprehension, and fifty-seven Inspect cases. The extractor preserves the assertions and substitutes a native `main/0` for the test runner. The `with` and Map helpers and five Kernel cases use fixed defaults in place of process-dictionary reads. [Bitwise tests](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/test/elixir/bitwise_test.exs) · [Range tests](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/test/elixir/range_test.exs) · [Kernel tests](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/test/elixir/kernel_test.exs) · [Integer tests](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/test/elixir/integer_test.exs) · [Regex tests](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/test/elixir/regex_test.exs) · [List tests](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/test/elixir/list_test.exs) · [String tests](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/test/elixir/string_test.exs) · [Sigil tests](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/test/elixir/kernel/sigils_test.exs) · [With tests](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/test/elixir/kernel/with_test.exs) · [Inspect tests](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/test/elixir/inspect_test.exs) · [Map tests](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/test/elixir/map_test.exs)

`Integer.ceil_div/2` rounds signed quotients toward positive infinity and preserves the arithmetic errors for zero or noninteger operands. The tests exercise arbitrary-precision division and promotion at the signed 64-bit boundary. `Integer.to_string/1,2` evaluates its arguments before checking their layouts and reports both invalid operands when necessary. The String suite adds the pinned duplication and Unicode whitespace trimming cases.

The upstream floor division test found that a float caused the compiler to reject the expression before the caller could rescue it. `Integer.floor_div/2` now evaluates both operands before raising `ArithmeticError` for noninteger values. The differential fixture also checks a parameter whose inferred layout can hold an integer or a float. [Floor division fixture](../tests/upstream/floor-div.ex)

`Integer.parse/1,2` parses a signed digit prefix and returns the remaining bytes as a view. The upstream case and a differential fixture cover custom bases, malformed input, integers wider than 64 bits, eager argument evaluation, and validation of the base before the input type. Invalid bases use Elixir's scalar inspection in the error message. [Integer parsing and floor division fixture](../tests/upstream/floor-div.ex)

The list endpoint adapters evaluate explicit defaults before selecting a value or raising `FunctionClauseError`. `List.first!/1` and `List.last!/1` raise `ArgumentError` on an empty list, and a rescue can bind and inspect the exception message. `List.flatten/2` flattens the first list and appends the second as a suffix, preserving nested values in that suffix. `List.wrap/1` preserves proper lists, including recursive list layouts. It returns an empty list for `nil` and wraps other values once. The upstream improper-list case and an added fixture cover finite typed cons prefixes with atom or integer tails, including a runtime choice between proper and improper lists. Native code preserves head and tail evaluation, patterns, exact and loose equality, `hd/1`, `tl/1`, `List.first/1,2`, and default inspection. `is_list/1` accepts these values and `length/1` raises on them. [List evaluation fixture](../tests/upstream/list-effects.ex)

Variable-length improper lists use a shared typed list prefix and a separate terminal. Direct recursion that prepends to its own result stabilizes when the terminal has one scalar layout. The differential cases cover six prefix lengths between zero and 256, fixed and variable cons equality, `hd`, `tl`, `List.first`, `List.improper?`, `List.wrap`, inspection, `length` errors, and multi-item cons patterns. The `++` operator accepts a proper left list and a typed right term, including scalar, proper, and fixed or variable improper suffixes. Both operands evaluate once in source order, and an empty left list returns the right term. [List fixture](../tests/upstream/list-effects.ex)

Interpolated `~w(...)a` works with literals and local bindings whose possible text values can be inferred from the branch results and interpolation parts. The compiler builds the atom lists ahead of time and evaluates the original expression once at runtime. The fixtures cover the order of words and effects, duplicate atoms, Unicode whitespace, the 255-codepoint atom limit, and invalid UTF-8. Text read directly from argv receives a located diagnostic. [Sigil fixture](../tests/upstream/sigils.ex)

`Kernel.inspect/1` renders typed scalar values and unions of their layouts. The pinned frontend supplies the spelling of source atom literals, including quoted atoms, operators, and aliases. Large integers use the decimal representation. Integral floats from 1 through the last representable value below 10¹⁶ use a decimal suffix. Other floats use the pinned OTP shortest representation, including negative zero. The fixture checks malformed binary bytes, partial-byte bits with the default item limit, and one evaluation of the input. Default inspection also supports typed tuples and proper lists, including recursive list layouts and keyword lists. The nested differential fixture compares the shared 200-item limit, the 4,096-character charlist limit, escape sequences, atom keys, and mixed-layout list elements. Structs that use default inspection preserve declaration order and the Elixir spelling of field keys, including exceptions that carry a typed term or message. The frontend uses pinned protocol dispatch to identify those structs. For a top-level struct, the compiler can call a reached `Inspect.inspect/2` implementation and a named helper when their binary document construction is proven nonraising. The fixture checks default limits and width, eager evaluation of the inspected value, and a located error for an implementation that would need `Inspect.Error` formatting. Default inspection supports empty maps and single-entry plain map literals. The literal option `custom_options: [sort_maps: true]` renders plain maps in Elixir term order for atoms, integers, binaries, fixed tuples, and unions formed from these layouts, including nested values within the supported layouts. The differential checks cover tuple arity and fields, mixed key layouts, runtime keyword eligibility, alias keys, signed large integer keys, invalid UTF-8 key bytes, and the shared item budget. Finite, numerically distinct literal float keys also support explicit sorted inspection. The proof is retained through typed bindings and nesting and discarded when a map is updated. A possible signed-zero tie or a mixed integer and float key layout retains a diagnostic because the pinned sort can use entry values to decide ties. Maps with unqualified traversal order or a possible struct tag, document algebra, and other options remain open. [Scalar inspection fixture](../tests/upstream/inspect-scalars.ex)

Default inspection preserves nested literal one-key maps, including maps returned from helpers. Their order is independent of map enumeration. The pinned comparison verifies a tuple containing two nested maps with a runtime UTF-8 value. [Inspection fixture](../tests/upstream/inspect-scalars.ex)


`Kernel.inspect/2` accepts literal `limit` and `printable_limit` bounds, including `:infinity`. The former counts structural fields and binary segments. The latter counts printable characters. Tests cover truncated, empty, malformed, nested, and improper values, and check the original tuple, list, and bitstring assertions. `Kernel.inspect/2` with `pretty: true` and `IO.inspect/1,2` format typed containers at the requested width. The native renderer matches flexible and strict breaks, indentation, and byte widths, including nested groups and bitstrings. The fixture verifies that it prints once and returns the original value. [Inspection options fixture](../tests/upstream/inspect-options.ex) · [Width fixture](../tests/upstream/inspect-width.ex)

Default inspection preserves pinned flat-map order for literals passed directly to inspection with up to 32 entries and supported atom, integer, binary, and fixed tuple keys when at most one key can be a top-level atom. Atoms inside tuple keys use exact term order. Pinned OTP can enumerate two top-level atom keys in either order depending on VM atom interning, so use explicit `sort_maps: true` for stable atom-key presentation. The differential fixture loads the same source after two opposite interning orders and retains the larger-map and possible struct-tag diagnostics. [Default flat-map fixture](../tests/upstream/inspect-default-flat-maps.ex)

`IO.puts/2` accepts literal `:stdio` and `:stderr` devices. The tests compare the two channels for Unicode chardata, atoms, arbitrary-precision integers, and floats. Integer parsing accepts a typed union containing a binary and reports Elixir's argument errors for other values, after evaluating a supplied radix. [Standard I/O fixture](../tests/upstream/stdio.ex)

The `base`, `binaries`, and `charlists` inspection options follow the pinned Elixir modes. Tests cover signed and arbitrary-precision integers in nondecimal bases, bit segments, forced string escaping, Unicode charlists, and proper and improper list truncation. [Inspection styles fixture](../tests/upstream/inspect-styles.ex)

The comprehension selections cover nested generators, guarded and pinned patterns, filters, binary frames with computed widths, and list, binary, and map collectors. Three tested reducers use `Map.update/4`, whose expanded definition comes from the pinned Elixir BEAM metadata and compiles into the application. The map fixture checks argument order, eager defaults, and invocation of the updater only for a present key, including a stored `nil`. The guarded filter fixture reaches `Atom.to_string/1`. Its adapter preserves atom spellings, including `nil` and module atoms, and matches Elixir's argument message for a binary operand. [Comprehension tests](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/test/elixir/kernel/comprehension_test.exs) · [Map update fixture](../tests/upstream/map-library.ex)

The pinned `Map.new/1` definition compiles for typed lists of pairs and statically known plain maps. The list adapter preserves the last value for duplicate keys. `is_map_key/2` handles both maps and structs and narrows a guarded variable to those layouts. An ordinary call on another value raises `BadMapError` and preserves the typed term in a bound rescue. [Map guard fixture](../tests/upstream/map-key-guard.ex)

A structural `case` branch narrows an existing subject variable for the branch body. The pinned `Map.update/4` implementation uses this narrowing for a typed map-or-binary input. Its ordinary failure path preserves the argument evaluation and raises a bound `BadMapError` with the original term. [Map update error fixture](../tests/upstream/map-error.ex)

`Map.get/2,3` lowers the pinned source definition when its input can be a struct or a non-map. A typed plain map uses the native lookup adapter. The tests compare present and absent keys, the struct tag, a binary key, eager default evaluation, and a bound `BadMapError`. The small maze renderer built to identical bytes before and after adding the fallback. [Map.get fixture](../tests/upstream/map-get.ex)

Dot field reads handle finite mixtures of typed maps and structs and evaluate the receiver once. A missing key retains the key and original map in a bound `KeyError`, a raw catch, and an actor monitor notification with the source line. An invalid receiver preserves the original term in `BadMapError`. The fixture also checks guard fallthrough, empty maps, and map-update syntax, whose raw `:badkey` payload carries only the key. The exception messages match on the tested terms. Pretty layout and key suggestions remain open. [Dot field fixture](../tests/m3/map-dot.ex)

A non-atom input to `Atom.to_string/1` preserves both its normalized `ArgumentError` and the raw `:badarg` reason. The fixture checks both catch and rescue, one evaluation of the input, Unicode atoms, and cleanup. [Atom conversion fixture](../tests/upstream/atom-binary.ex)

Literal `syntax_colors` options apply to atoms, booleans, nil, numbers, strings, bitstring delimiters, charlists, lists, tuples, maps, default structs, and Regex sigils. The compiler reads the ANSI sequences from pinned Elixir. Native formatting uses the same width calculations before inserting color fragments, including when a reset has a custom value. Tests exercise literal options bound to local variables and preserve the selected upstream assertions for colored atoms, numbers, tuples, lists, and regexes. [Color fixture](../tests/upstream/inspect-colors.ex)

Native inspection of tuples, lists, maps, and default structs can call a custom `Inspect.inspect/2` for a nested value. The compiler verifies that the implementation and any reached helpers construct the supported document without raising. The renderer preserves the returned bytes, counts the custom document toward width, and skips values beyond the container limit. Nested implementations receive the supported literal options and the remaining item limit at their position. The fixtures compare invalid UTF-8, colored map delimiters, several configurations of the same nested type, and `IO.inspect/2` evaluation order. [Nested protocol fixture](../tests/upstream/inspect-nested-protocol.ex)

Custom inspectors can return binary text or lists of binary fragments, including nested lists and cons cells built by `Inspect.Algebra.concat/2`. The renderer counts raw binary bytes toward the enclosing width. A nested result must be proven to retain its item because pinned Elixir omits an item when its document is `[]`. [Flat document fixture](../tests/upstream/inspect-algebra-flat.ex)

Custom inspectors also support normal `Inspect.Algebra.group/1` documents assembled with `concat/2` from those fragments and strict `break/0,1` nodes. Finite-width rendering supports a top-level group and direct tuple fields of the same grouped layout alongside atoms, integers, and floats. Groups use the current column and the enclosing indentation when breaking. Unbounded width also admits grouped documents in other supported containers. Inner groups and other finite-width container contexts receive located diagnostics. [Grouped document fixture](../tests/upstream/inspect-algebra-group.ex)

`Inspect.Algebra.nest/2,3` supports nonnegative literal indentation within one supported normal group. Explicit nesting modes can be the literals `:always` and `:break`. Both add to the enclosing level when a strict break renders as a newline. Flat separators retain their original bytes. A zero level returns the original document. Dynamic levels or modes and cursor or reset nesting receive diagnostics. [Nested document fixture](../tests/upstream/inspect-algebra-nest.ex)

Top-level custom implementations that produce a nonraising binary document receive the original values of supported literal options in `Inspect.Opts`. The pinned comparisons exercise defaults, options bound to a local variable, duplicate keys, `:infinity`, display modes, and the raw color and custom keyword lists. They also verify that `IO.inspect/2` evaluates and returns the original term. [Protocol options fixture](../tests/upstream/inspect-protocol-options.ex)

Typed ranges use the pinned `Inspect.Range` form. Tests cover ascending, descending, empty, explicitly stepped, nested, and arbitrary-precision ranges, including nondecimal output.

Typed Date values with a proven literal `Calendar.ISO` calendar render as `~D[yyyy-mm-dd]` for years from −9999 through 9999 and `Date.new!(year, month, day)` outside that range. This includes dates expanded from `~D` and dates passed through typed helpers. The renderer preserves signed padding and treats the date as one uncolored document within the enclosing width and item limit. Custom calendars and noninteger Date fields retain a layout diagnostic. [ISO Date fixture](../tests/upstream/inspect-iso-date.ex)

Typed Time values with a proven literal `Calendar.ISO` calendar and valid literal components render in the pinned `~T[hh:mm:ss]` form. Fractional seconds retain all declared digits, including trailing zeros, and truncate at the declared precision. Values remain inspectable through typed helpers and inside containers. Other Time layouts retain a diagnostic. [ISO Time fixture](../tests/upstream/inspect-iso-time.ex)

Typed `NaiveDateTime` values combine the Date signed padding and Time fractional precision for `~N[...]`. Years outside −9999 through 9999 use `NaiveDateTime.new!(...)` text with the original microsecond tuple. The layout requires a proven literal `Calendar.ISO` calendar, integer date fields, and valid literal time components. This includes values returned from typed helpers and nested in containers. [ISO NaiveDateTime fixture](../tests/upstream/inspect-iso-naive-datetime.ex)

Typed UTC `DateTime` values use `~U[...Z]` for years −9999 through 9999 and `#DateTime<...Z>` for other years. They use the same signed padding and fractional precision as `NaiveDateTime`. The compiler requires a literal `Calendar.ISO` calendar and `"Etc/UTC"` time zone, two literal zero offsets, a binary zone abbreviation, integer date fields, and valid literal time components. [UTC DateTime fixture](../tests/upstream/inspect-iso-utc-datetime.ex)

Typed ISO `DateTime` values in other literal zones render as `#DateTime<...±hh:mm abbreviation zone>`. The compiler requires both literal offsets to be whole minutes and their sum to fit a signed 64-bit integer. The signed sum determines the offset text, and the binary abbreviation and zone are emitted as written. [Offset DateTime fixture](../tests/upstream/inspect-iso-offset-datetime.ex)

Typed `Version` structs with integer version components, a proper list of integer or binary prerelease identifiers, and an atom or binary build value render in declaration order. Empty prerelease lists and `nil` build values are omitted before applying the enclosing width and item limit. [Version inspection fixture](../tests/upstream/inspect-version.ex)

Typed Regex inspection uses the regex source and options fields and works inside typed containers. It preserves modifier order and escapes delimiters, interpolation markers, malformed bytes, and invisible Unicode characters. Options without a sigil equivalent render as a `Regex.compile!/2` expression with the enclosing inspection settings. A metadata-only Regex fixture builds without PCRE2. [Regex inspection fixture](../tests/upstream/regex-effects.ex)

External function captures use their pinned Elixir display form, including Erlang modules and quoted function names. Tests cover a runtime choice among captures and inspection inside a typed container. [External capture fixture](../tests/upstream/inspect-captures.ex)

`IO.inspect/1` writes the default inspected document and returns the supplied value. Input effects run once. The same typed layout and protocol checks apply as for `Kernel.inspect/1`. The keyword fixture checks that `Access.get/2,3`, bracket access, and `Keyword.get/2,3` get the first matching atom key from a typed proper list of pairs. The list, key, and default are evaluated in argument order, including when the key is present. [Keyword and inspection fixture](../tests/snippets/do-block.ex)

## OTP math

The compiler lowers the 26 public math operations and constants from pinned OTP. `:math.pi/0` and `:math.tau/0` embed exact binary64 constants. Reached calculations use the same libm 0.2.16 software paths in both Linux linkage profiles. Applications that reach only the constants omit libm. Argument expressions run before numeric conversion, integer conversion follows OTP's rounding path, and invalid types and arithmetic results raise the corresponding Elixir exception. The `:math.acosh/1` adapter rejects inputs below one before entering the library.

The qualification compares result bits on Linux amd64 with musl and glibc, emulated Linux arm64, and WASI. A pinned MPFR test regenerates 348 reference result categories and binary64 values. The checks require the candidate results to stay within two ULPs of the finite references and preserve the sign and error category. A separate pinned BEAM comparison covers public exports, signed zero, integer conversion, and error messages. [Math test corpus](../tests/m2/math/values.tsv) · [MPFR corpus](../tests/m2/math/accuracy-vectors.tsv)

Stock OTP calls the platform math library, so its final rounding can vary by libc. ExNative's portability contract requires exact bits across its outputs and checks the numerical accuracy of those outputs against an independent oracle. [Runnable libc comparison](../examples/math-libc.md) · [Pinned OTP math implementation](https://github.com/erlang/otp/blob/OTP-28.5.0.8/erts/emulator/beam/erl_math.c)

## WebAssembly application output

`exn build SOURCE --native --platform wasm32-wasip1` produces a WASI
Preview 1 command. The cross-application check compares arguments, Unicode
stdout, binary matching, PCRE2 regular expressions, OTP Ryu float output,
and portable `:math` against pinned Elixir. It runs the generated module
with pinned Wasmtime. The relocated Linux amd64 SDK check builds a second
WASI module with networking and the Nix store absent, then runs it with
Wasmtime. The Rust target uses the Preview 1 APIs for the command's inputs
and outputs. [Rust target contract](https://doc.rust-lang.org/rustc/platform-support/wasm32-wasip1.html)

The public build target covers native-mode applications with the debug and
release profiles. It diagnoses actor mode, native C FFI, and the host-only
allocator profiles. The application target runs the compiled Elixir program.
The separate `compiler-wasi` command analyzes and emits Rust from a frame
created by the pinned Elixir frontend. The host expands the source and links
and launches applications. [WASI compiler interface](decisions/0005-portable-tooling.md#wasi-compiler-backend)

The `r387-2ac91d` WASI backend and relocated Linux AMD64 SDK captured,
generated, linked, and ran a Unicode macro application in an isolated
namespace without Nix store or external network access. The WASI compiler's
output matched the native compiler's generated project, and the linked
application matched pinned Elixir. The test used Wasmtime 50.0.1 as the
host runtime. [Offline WASI workflow](decisions/0005-portable-tooling.md#wasi-compiler-backend)

## Windows application output

The Linux amd64 Nix development compiler builds Windows console applications
with `exn build SOURCE --native --platform mswin-amd64` or
`--platform mswin-arm64`. Debug and release builds produce a `.exe` by
default. The outputs use Windows system DLLs and can be copied out of the
Nix store. ARM64 debug builds keep unoptimized code and strip the PE debug
sections that would embed MinGW build paths.

`exn check` accepts the same platforms. The Windows targets diagnose actor
mode, C FFI, PCRE2, OTP Ryu, and the `--small`, `--fast`, and `--dynamic`
profiles. The development CLI checks both PE machine headers and Nix
store independence. Pinned Wine runs the amd64 fixture. A separate
AArch64 Linux guest runs the ARM64 fixture under pinned Wine. Both compare
flag handling, Unicode arguments, stdout, and binary matching with Elixir.
The Windows AMD64 SDK also expands macros and builds offline using Windows
Elixir, Cargo, Rust, and GNU ld under pinned Wine. Its actor checks cover
worker precedence, passive TCP socket ownership, and Winsock's passive UDP
receive behavior. The `r387-2ac91d` SDK built and ran native and actor
programs on Windows 10 AMD64 with Nix unavailable. The Windows ARM64
compiler and pinned ARM64 Rust tools run in an AArch64 Wine guest. A pinned
ARM64 OTP frontend and full application builds on Windows ARM64 remain
open. [Windows SDK qualification](windows-sdk.md) [Windows compiler qualification](windows-compiler-host.md)

## Native executable size

The optional `--small` profile uses a shared standard library built from the pinned Rust sources with `panic = "immediate-abort"` and without Cargo's default standard-library features. The `r383-a024c2` profiles use stripped static musl executables on Linux AMD64.

| Executable | `--release` bytes | `--small` bytes | `--fast` bytes |
| --- | ---: | ---: | ---: |
| Generated hello | 393,568 | 60,992 | Unmeasured |
| Binary codec | 476,288 | 127,296 | 714,032 |

Eight inputs per codec profile matched Elixir in a filesystem root containing only the executable. Both hello profiles also ran in that environment. The host test checks an ordinary Elixir arithmetic error under `--small`. Cargo build events distinguish application dependencies from the shared standard library build. A separate single-`write` C hello control measured 13,976 bytes with static musl and 14,344 bytes with dynamic glibc on the pinned Nix toolchains. [Rust panic strategies](https://doc.rust-lang.org/nightly/reference/panic.html)

## Native tail-transfer timing

The `tests/m4/cycles.ex` fixture performs four sequences of ten million transfers and verifies its four output lines against pinned Elixir. On linux-amd64 with both native executables pinned to the same logical CPU, Hyperfine 1.20.0 measured a median of 284 ms before integer fast-path inlining and 154 ms after it, using nine runs and three warmups. The original Rust was identical at `e8d7caf` and `137b406`.

A separate seven-run comparison with two warmups measured 291 ms for the original native executable and 312 ms for precompiled Elixir with one scheduler. Their zero-transfer medians were 1.3 ms and 252 ms. These measurements include process startup and show that sustained native integer-transfer throughput still needs work on this fixture.

Borrowing match subjects and comparison operands reduced the median from 147 ms at `312de47` to 112 ms on the same fixture. Each executable ran on one logical CPU for eleven runs after three warmups with Hyperfine 1.20.0. Precompiled Elixir 1.20.5 with one scheduler took 303 ms, including startup. The zero-transfer medians were 0.39 ms for both native builds and 248 ms for Elixir. The difference between the respective zero-work and full runs still points to faster sustained transfers on Elixir. All three produced identical output for the full workload.

Two closures selected at runtime pass ten million transfers through a typed dispatcher with owned binary captures. The compiler infers the return layout through the forwarding closures. A separate loop constructs and replaces a binary larger than 64 bytes on each of two million transfers. Both fixtures match the Elixir output under the 256 KiB stack and 32 MiB address-space bounds for native executions.

One source function alternates between an atom and a tuple for ten million and ten million plus one tail transfers. The typed dispatcher keeps both compiled argument layouts and returns the final state. The fixture matches Elixir under the same resource bounds. Non-tail recursion also matches Elixir across these layouts and across mutually recursive functions with different result layouts. A mixed cycle keeps a loop for its tail calls and uses ordinary calls where the source has pending work.

When a recursive call uses a provisional result layout, the compiler checks it against the completed function and analyzes its consumers again if the layout changed. Quicksort exercises this with a base clause that returns an empty list and a recursive clause that returns a list of integers. The differential test checks empty input, duplicates, and integers beyond 64 bits.

An empty-list base clause supplies a provisional return layout even when the recursive clause appears first. The original matrix transpose and distance-one edit generator exercise this with nested list construction. The tests compare empty, regular, and ragged matrices, including arbitrary-precision entries. They also compare the generated edit patterns and their matches on ASCII and Unicode inputs.

A dispatcher can return a finite union when its members infer different return layouts. The compiler verifies that each tail callee's alternatives fit its caller. The entry function projects the shared result back to its inferred layout. The fixture compares atom and integer results over one million transfers in debug and release builds under the bounded stack and address-space test. [Tail fixture](../tests/m4/cycles.ex)

## Pattern errors

The differential tests compare the Elixir exception message for an unmatched `with` else clause, a failed assignment, and a `case` failure that contains nested tuples, lists, binaries, charlists, maps, and structs. Diagnostics render struct fields in declaration order and use a deterministic order for map keys. Uncaught native `case`, `try` else, and explicit assignment failures include the failing source line and the lines of named callers with pending work. The assignment fixture compares multiline assignments in a block and in `with` against Elixir. A failing assignment in `try after` reports the assignment line, where BEAM reports the start of the `try` in the cleanup fixture. [Source frame fixture](../tests/m3/source-frames.ex) [Cleanup fixture](../tests/m3/cleanup.ex)

A bound `FunctionClauseError` from a named source function exposes the original module, function, and arity. The default normalized fields and `Exception.message/1` match pinned Elixir, including quoted function names. The fixture also checks a `List.duplicate/2` error. [Function clause rescue fixture](../tests/m3/function-clause.ex)

An uncaught named function clause error in a native program reports the argument values, source frames, and attempted clauses. It reuses the native pattern and guard checks on the error path. The report shows outcomes for individual operands of compound guards, including operands skipped during ordinary evaluation. It shows a question mark when a result is unavailable. The M3 check compares scalar and tuple patterns, repeated variables, guard outcomes, and the ten-clause display limit with pinned Elixir loading a compiled BEAM file. For a singleton proper-list pattern followed by a variable of the same layout, the report takes the repeated binding from the list head if that pattern matches and from the second argument otherwise. [Named function fixture](../tests/m3/functions.ex)

Native catch clauses can match `:throw`, `:exit`, and supported `:error` reasons, or bind the kind along with the reason. The error fixtures cover explicitly raised runtime and argument exceptions, arithmetic and clause atoms, and typed case and assignment failures. They also check rescue precedence, an unmatched guarded catch, and cleanup order. [Catch fixture](../tests/m3/raw-catch.ex)

Typed maps accept fixed-layout tuple keys with scalar leaves. A native map can hold several such key layouts at once. The tests exercise nested keys containing `1` and `1.0`, a pinned key chosen at runtime, a pin inside a tuple key pattern, and reconstruction through `for into: %{}`. Tuple fields with union layouts and other composite key forms remain open.

Partial-byte bitstrings can be keys, including fields of fixed-layout tuple keys. Tests compare an unaligned view with a literal, distinguish an eight-bit binary from longer keys sharing the same prefix, and replace an entry through an equivalent unaligned key. Literal bit syntax in a map pattern computes the key using Elixir's construction rules, including truncation to the given width.

`is_map_key/2` guards use exact typed key lookup. Tests cover matching and missing bitstring keys and preserve the argument order of both `Kernel.is_map_key/2` and `:erlang.is_map_key/2` in ordinary expressions.

`Map.put/3` and `:maps.put/3` insert or replace entries in typed maps. They evaluate arguments in their original source order and preserve the previous map. The tests widen both key and value layouts, retain separate entries for `1` and `1.0`, and match the resulting map with a pinned tuple key.

`Map.fetch/2` and `:maps.find/2` preserve the distinction between `{:ok, nil}` and `:error`. The tests match the successful result in `with` and verify the argument evaluation order for each API.

Single-key updates with `%{map | key => value}` evaluate the map, key, and value in source order, preserve the original map, and raise `KeyError` when the exact key is missing. Typed maps also support bracket lookup and `Access.get/2,3`. Differential tests cover the maze's tuple keys, eager evaluation of a lookup default, and a missing float key with an integer of the same value present.

A pattern alias keeps the layouts that can satisfy its structural pattern. Tests select between two struct types by their module tags and by required field names, then read a field from the alias in each clause.

The pinned-prefix fixture adapts cases from Elixir's binary tests. An inferred-size pinned substring and a pinned `<>` pattern both match a prefix supplied at runtime, including the empty prefix and views that start one bit into their backing storage. Pinned non-byte-aligned bitstrings match their exact bit width and leave the tail intact. Tests exercise an empty tail, a differing prefix of the same length, and a prefix longer than the subject. [Elixir binary tests](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/test/elixir/kernel/binary_test.exs#L262-L294)

Ordered comparisons (`<`, `<=`, `>`, `>=`, in expressions and guards) also compare tuples, proper lists, and unions of them with numbers, atoms, and bitstrings, in Erlang's term order: by class first (number, atom, tuple, list, bitstring), then numbers by value, so `{1, 2}` and `{1.0, 2}` are equal in order, tuples by size and then element by element, and lists element by element with a proper prefix first. `:lists.sort/1` therefore sorts keyword lists and other lists of tuples natively. Comparing two maps, functions, or processes is rejected at compile time for now. `tests/stdlib/native/term_order.ex` compares 19 pairs under all four operators, a guard, and sorts of tuples, lists, and mixed classes with BEAM.

Ordered comparisons read binary and bitstring contents from left to right. When one is a prefix of the other, the shorter value sorts first. The differential fixture checks 144 pairs against Elixir and an independent bit-by-bit reference. It covers aligned and unaligned views, partial bytes, and use in ordered guards.

The [binary codec example](../examples/binary-codec.ex) encodes a version, flags, payload length, and checksum. The payload begins one bit into a byte. Tests compare a fixed byte vector, arbitrary payload bytes, corrupted and truncated frames, and the 65,535-byte payload limit. Run `exn run examples/binary-codec.ex --entry ExNativeBinaryCodec.main/0 --native -- roundtrip café` to try the round trip.

## Cleanup

Native `try/after` runs cleanup after a successful body and after a runtime error. A try `else` clause matches only a successful body result and sees the enclosing scope. Ordered `rescue` clauses can match an exception class, a list of classes, or any supported source exception. They handle errors from the protected body. The tests cover output order, an unmatched `else` that raises `TryClauseError` outside the rescue clauses, and a cleanup error that takes precedence over the body outcome. Explicit `RuntimeError` raises preserve literal and dynamic UTF-8 messages. A `rescue error in RuntimeError` clause binds a typed exception struct with the original message. The tests match its message and compare it to an Elixir struct built from the same input. A bound `ArithmeticError` exposes the original arithmetic message and matches the constructible exception struct after division by zero. Native diagnostics display invalid UTF-8 messages as byte segments. Bindings for other exception classes and other explicit raises remain open. [Elixir `RuntimeError`](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/lib/exception.ex#L965-L987)

Native `throw/1` and `exit/1` carry typed reasons. Each catch matches the possible layouts for its kind inferred from the protected body and its reachable calls. A clause can match a thrown reason alone or explicitly match `:throw` or `:exit`. Ordered clauses support guards and preserve the original reason when none match. Tests cover atoms, UTF-8 and arbitrary-byte binaries, partial-byte bitstrings, nested tuple patterns, and interaction with `rescue`, `else`, and `after`. At the native command boundary, `:normal` and `:shutdown` end quietly. A shutdown tuple supplies the low eight bits of its nonnegative integer status on Linux and ends quietly with status zero for other payloads. A negative integer status exits with status one and reports the original value in an `ArgumentError` diagnostic on stderr. Pinned Elixir also exits with status one and identifies the rejected argument to `:erlang.halt/1`. The tests cover both small and arbitrary-precision negative integers. Other tested reasons print an exit message and return status one. Complete formatting of remaining uncaught reasons remains open. [Elixir `try`](https://elixir.hexdocs.pm/1.20.5/Kernel.SpecialForms.html#try/1) and [Elixir command status](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/lib/kernel/cli.ex#L127-L152)

`ArgumentError.exception/1` creates a typed struct from a binary, an empty keyword list, or a single `:message` keyword with a binary value. The differential checks exercise struct matching, message evaluation order, an unbound class rescue, and the uncaught `ArgumentError` banner.

A bound rescue without a class list can infer `RuntimeError` and
`ArgumentError` from explicit raises in the protected expression and its
resolved calls. Comparisons cover a preceding rescue, a separate throw
catch, cleanup, and normal returns. An earlier unbound catch-all makes later
handler bindings unreachable. An operation whose possible exception
classes cannot be inferred receives a located diagnostic.
[Inferred rescue fixture](../tests/m3/bound-catch-all.ex)

Integer-typed `div/2` and `rem/2` also infer `ArithmeticError` for a bound rescue without a class list. Tests cover normalized messages, raw `:badarith` catches, and exact returns in both integer representations. [Division rescue fixture](../tests/m3/bound-rescue-division.ex)

A bound rescue without a class list can infer `CaseClauseError` and `MatchError` from typed nonexhaustive cases and assignments. The bound exception retains the original term. [Structural rescue fixture](../tests/m3/bound-rescue-structural.ex)

A single clause can bind exceptions from a list of classes supported by the individual rescue bindings. The body sees the corresponding exception struct and message. A preceding handler keeps priority for any class that also appears in a later list. The fixtures check ordered rescue and catch clauses, cleanup, and propagation of an unrelated error. They also compare a single clause handling `CondClauseError`, `MatchError`, `CaseClauseError`, and `KeyError`, including the terms and key in the exception structs. [Bound rescue list fixture](../tests/m3/bound-rescue-list.ex)

A bound `WithClauseError` retains the term that missed the `else` clauses. The analyzer infers its layouts from the protected body and resolved calls. The native tests handle atom and tuple terms, match the exception struct, and compare the message with Elixir. `Exception.message/1` also reads the binary message of typed `RuntimeError`, `ArithmeticError`, and `ArgumentError` structs. General term pretty printing and additional bound exception classes remain open.

An uncaught native `WithClauseError` reports the anonymous helper when the frontend can identify its source location and identity in pinned BEAM bytecode. The fixture compares a direct failure and a failure that retains both the enclosing function and its non-tail caller. [With failure fixture](../tests/m3/with.ex)

The `%_{}`, `%module{}`, and pinned module patterns require an atom-valued `:__struct__` field. Tests cover a declared struct, a map carrying a custom atom tag, a non-atom tag, and a missing tag. `Kernel.struct/1` constructs defaults for a literal module with a compiler-generated constructor captured from source or installed BEAM metadata. This also preserves the behavior of `struct/1` on definitions with enforced keys. The runtime module-selection and field-update forms remain open.

Rescue bindings for source `CaseClauseError`, `MatchError`, and `TryClauseError` preserve the original typed `term`, along with the existing `WithClauseError` binding. The differential fixtures exercise a binary and tuple returned by a reached helper, preserve single evaluation, and verify cleanup order when an inner `try` has no matching `else`. The message fixture checks the exception text for these short terms. [Rescue and cleanup fixtures](../tests/m3/cleanup.ex)

## Nested assignments

Assignments in eager operands and `case` subjects use the binding versions assigned by the Elixir compiler. Tests cover reads of the previous binding in a sibling operand, visibility after the expression, a pin in the following `case` clause, and the effect order before a nested match fails. In `with`, bindings created inside the right side of `<-` stay there. Ordinary assignment and effect steps make their bindings available to later steps and the success body. Tests exercise both rules and the outer binding visible in `else`. Assignments in comprehension filters and bodies also preserve these binding versions. Tests cover nested filter assignments, a reduction using a filter binding, and a failed filter assignment. [Filter binding fixture](../tests/m6/filters.ex)

Bitstring construction preserves the binding versions for segment values and size expressions. A sibling segment can read the previous value of a variable that was rebound in another segment. Later expressions see the new value after construction, while a local size-expression binding stays within its expression. The native writer validates and packs the segments after evaluating their operands. Pinned comparisons cover a late operand that raises before an invalid-size error can occur. [Bit construction binding fixture](../tests/m5/bit-bindings.ex)

A `cond` condition can bind variables used by its body, including variables captured by a closure. Earlier clauses short-circuit before later bindings run, and a failed condition leaves the following clause's source bindings intact. A one-million-call tail loop with a condition binding passes with a 256 KiB stack. [Conditional fixture](../tests/m3/conditionals.ex)

List construction with `[head | tail]` shares a persistent tail when all new elements fit its native layout. When a prefix changes the element layout or the tail is an argv view, native code walks the tail once to build a list in the inferred layout. Tests cover choosing between tail layouts at runtime, sharing where the layout agrees, and evaluating the prefix before the tail.

Native `hd/1` and `tl/1` read typed nonempty lists and argv. The tests select between list layouts and a nonlist value at runtime, compare the argument error for an empty list, and verify guard fallthrough. A bitstring construction also computes its segment width through `hd/1`.

Recursive calls can infer a finite map result from a later base clause containing local tuple bindings, literal lists, and a literal map. A checked map return contract can also seed a recursive call when it specifies native key and value types. The differential fixture verifies both paths with runtime depth, typed lookups, and a tuple containing a returned map. A recursive map stored in one field of a result tuple can use a nominal layout when the other fields resolve independently. [Recursive map fixture](../tests/m3/recursive-maps.ex)

## Guard narrowing

The compiler combines type restrictions from both sides of a guard conjunction and keeps the alternatives from a guard disjunction or repeated `when` clauses. The fixtures cover two independently narrowed tuple fields and guard sequences that accept either bytes or partial-byte bitstrings.

`Kernel.binary_part/3` and `:erlang.binary_part/2` support integer bounds and inputs that can be proved or selected from a finite union to be binaries. A negative length selects bytes preceding the position. The result shares the underlying storage, including for an unaligned binary. A nonbinary input or out-of-range bounds fail a guard or raise `ArgumentError` in an ordinary expression. The tests cover argument evaluation order, nested bit-pattern matching, pinned OTP error text, and a `defguardp` used in a disjunction that accepts an unaligned binary prefix or an atom. [OTP binary-part error formatting](https://github.com/erlang/otp/blob/OTP-28.5.0.8/lib/kernel/src/erl_erts_errors.erl#L209-L234)

`bit_size/1` and `byte_size/1` accept inputs selected from a finite union containing bitstrings. In a guard or a computed pattern width, a nonbitstring fails the match. Ordinary calls report the pinned `ArgumentError`. Tests cover zero width, bounds beyond the input, a width computed from a pinned bitstring, and rounding a three-bit value up to one byte.

A bound rescue can read the argument error from either size operation with
`Exception.message/1`, including the final newline from pinned Elixir.
[Bitstring size message fixture](../tests/m3/bit-size-message.ex)

Guard comparisons using either size call narrow the successful branch to
bitstring layouts when the call is required. Negation preserves an invalid
operand's failure, and short-circuit disjunction can skip the call. The
fixture tests both operand orders with a binary, a partial bitstring, and a
map. [Bitstring size guard fixture](../tests/m3/bit-size-guard.ex)

A case narrows a typed subject and its root aliases for guards that test the subject's layout. Once an earlier pattern and guard cover a layout, later clauses work with the remaining layouts. Predicates that may depend on the value leave that layout available to later clauses. Tests cover integer, atom, and binary branches, bound aliases, a negated predicate, and an overlapping integer condition. [Guard coverage fixture](../tests/m3/guard-coverage.ex)

Comparisons against `tuple_size/1` narrow fixed tuple layouts. An incompatible
layout fails when the size call is evaluated. Negation preserves that
failure, and short-circuit guards can skip the size call. Outside a guard,
an incompatible layout raises `ArgumentError`. The tests cover both operand
orders and a guard whose surviving branch inspects the tuple. [Tuple arity fixture](../tests/m3/tuple-guards.ex) [Invalid guard fixture](../tests/m3/tuple-guard-invalid.ex)

`map_size/1` supports typed maps and structs, counting the struct tag as one
entry. Guard comparisons narrow mixed layouts and preserve short-circuit
behavior. Outside a guard, `BadMapError` carries the original non-map term.
Monitored actors retain the Erlang operation frame, its argument, and the
source frames when the operand is sendable. [Guard and rescue fixture](../tests/m3/map-size.ex)
[Actor fixture](../tests/m9/map-size.ex)

Comparisons with `length/1` narrow a subject and its aliases to proper list
layouts when the guard requires the length. The fixture covers a linked
list, an argv view, empty lists, an improper list, and a tuple accepted by a
short-circuit disjunction. [List length guard fixture](../tests/m3/length-guard.ex)

`is_map_key/2` narrows a typed subject and its aliases to maps when the
guard requires the check. Negation still fails when the input is a nonmap.
A preceding true operand can short-circuit the check. The differential
fixture uses both argument orders and verifies map enumeration through
the narrowed bindings. [Map key guard fixture](../tests/m3/map-key-guard.ex)

## Function captures

A named capture can be stored, returned, and passed to a function. The tests cover a local private function, a captured `IO.puts/1` adapter, and a tail call through a capture. Anonymous functions retain the values of their lexical captures, including captures used in pins. Fixtures exercise nested closures, multiple clauses and guards, capture shorthand, and exact and loose equality of captured values. A call can choose among several typed targets at runtime if each accepts the supplied arity. It evaluates the receiver before the arguments and evaluates each argument once. A source function can have distinct native bodies for different reachable argument layouts, including separately typed recursive loops.

`:erlang.fun_info/2` with literal `:arity` reports the Elixir argument count for a supported function value. Tests cover captures, closures with lexical state, and a runtime choice between arities. Reading arity leaves an otherwise unreachable function body out of the executable.

`apply/2` invokes reachable captures and closures using typed proper lists. The runtime picks the layout of the actual callable and checks the argument count before invoking it. The fixture compares empty and reversed argument lists, captured state, choices of arity and list layout, and `BadArityError` for a named capture. A direct invocation can also dispatch a union containing a function and another value. It raises `BadFunctionError` if the nonfunction value is selected. [Application fixture](../tests/m3/apply.ex)

Calls to typed external captures evaluate the receiver and arguments once before testing arity. A wrong arity preserves the capture and original arguments in a bound rescue, a raw `{:badarity, {function, args}}` catch, and an actor monitor reason with the source frame. The native `Exception.message/1` path uses the pinned `BadArityError.message/1` implementation and its private helper. The tests exercise both direct calls and `apply/2`. [Arity fixture](../tests/m3/direct-arity.ex)

## Grapheme segmentation

The native grapheme operations use Unicode 16.0 data from `unicode-segmentation` 1.12.0. Elixir 1.20.5 delegates segmentation to `:unicode_util.gc/1`, and the pinned OTP 28 oracle reports Unicode 16.0 for that module. Tests cover `String.length/1`, `graphemes/1`, `first/1`, `last/1`, `next_grapheme/1`, and `next_grapheme_size/1`. Each malformed byte forms its own grapheme. Slice results share the original bytes, including views into unaligned input. The next-grapheme operations grow the scan window only while the first cluster might continue. Programs that reach these adapters link the segmentation package, including programs that also require arbitrary-precision integers. [Elixir implementation](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/lib/string.ex#L2020-L2158) and [unicode-segmentation version history](https://github.com/unicode-rs/unicode-segmentation/blob/master/README.md)

The [grapheme clipping example](../examples/grapheme-clip.ex) walks the requested prefix with `String.next_grapheme_size/1` and returns a binary slice. The differential tests cover combining marks, emoji sequences and flags, a CRLF cluster, malformed bytes, and limits from negative values to arbitrary-precision integers. Run `exn run examples/grapheme-clip.ex --entry ExNativeGraphemeClip.main/0 --native -- 2 'é👩‍🔬Z'` to clip the sample text to two graphemes.

`String.at/2`, `String.split_at/2`, and `String.slice/3` also return views into the input. Their negative positions follow the respective Elixir rules for indexing and clamping. The native String tests include malformed UTF-8 and graphemes formed by combining marks. A differential fixture checks arbitrary-precision positions and lengths, negative lengths, and eager argument evaluation for a zero-length slice. [Grapheme positioning fixture](../tests/upstream/grapheme-range.ex)

`String.reverse/1` reverses the graphemes within each valid UTF-8 run and preserves malformed bytes between runs, matching pinned Elixir. `String.codepoints/1` and `String.next_codepoint/1` share the input bytes in their results and return malformed bytes individually. The code-point-only build omits grapheme segmentation tables. The upstream cases and a differential fixture cover combining marks, regional indicators, CRLF, surrogates, and truncated UTF-8. [UTF-8 traversal fixture](../tests/upstream/grapheme-range.ex)

Native `String.split/1` implements the byte-level whitespace split used by interpolated `~w` string lists. Tests exercise all 22 breakable whitespace codepoints, the three nonbreaking spaces, malformed bytes, empty output, and unaligned binary views. The split shares the input bytes and omits the grapheme package. [Elixir `String.Break`](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/unicode/unicode.ex#L467-L553)

Native `String.trim/1`, `trim_leading/1`, and `trim_trailing/1` share the byte matcher and include nonbreaking spaces. The tests compare leading and trailing behavior independently, malformed and incomplete encodings, all-whitespace input, and unaligned views. The result is a binary slice. [Elixir `String.Break` trim functions](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/unicode/unicode.ex#L494-L547)

The two-argument variants strip repeated exact byte patterns from the requested edges. They preserve unmodified binaries and share the source storage for slices. Tests cover overlapping patterns, malformed UTF-8, an unaligned view, and the `ArgumentError` message for an empty pattern.

Interpolated `~w` with the `c` modifier uses native `:lists.map/2` with the captured `String.to_charlist/1` function. The list adapter accepts statically known unary callables and typed proper lists or argv. Tests cover an empty list, a closure with captured binary state, and the order of evaluating the callback, its input list, and each element. Runtime conversion to arbitrary new atoms remains open. [Elixir word sigil expansion](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/lib/kernel.ex#L6552-L6586)

The pinned sigil cases exercise raw and interpolated string and charlist forms, heredocs, delimiter handling, and newlines. Their lowering uses exact `:lists.member/2` for proper lists and `List.to_charlist/1` for typed chardata. The chardata adapter permits a code point to span adjacent binary segments and reports the failing segment when a continuation is malformed or interrupted by an integer. The built-in sigil fixture also checks literal and interpolated word forms, interpolated `~r`, raw `~R`, and ISO calendar values for `~D`, `~T`, `~N`, and `~U`. [Built-in sigil fixture](../tests/upstream/sigils.ex)

## Regular expressions

The frontend extracts source bytes and options from literal `~r` and `~R` values. A native program compiles those bytes using a static PCRE2 10.47 library, the version reported by the pinned OTP oracle. Tests cover `Regex.match?/2`, `String.match?/2`, and `=~`, with backreferences, lookahead, Unicode properties, caseless matching, the CRLF newline option, NUL bytes, and invalid UTF-8. The tests also check that binary substring matching omits PCRE2 and that the regex executable has no shared library dependencies. [Elixir modifier translation](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/lib/regex.ex#L975-L999) and [PCRE2 API](https://www.pcre.org/current/doc/html/pcre2api.html)

`Regex.run/2` returns `nil` or the first match and its captures. Capture results use views of the subject bytes, including views of unaligned binaries. A missing group before a matched group produces an empty binary. Groups after the last match are omitted. The tests cover those cases, empty matches, embedded NUL bytes, and invalid UTF-8. [Elixir `Regex.run`](https://elixir.hexdocs.pm/1.20.5/Regex.html#run/3) and [PCRE2 capture offsets](https://www.pcre.org/current/doc/html/pcre2api.html)

`Regex.run/3` accepts a literal keyword list selecting binary or byte-index results and the `:all`, `:first`, `:all_but_first`, `:none`, and `:all_names` capture modes. A literal list of atom or binary names selects groups in the supplied order. `:all_names` uses alphabetical order. Native named selection requires distinct group names. The offset can be computed at runtime. The first duplicate key takes effect, and evaluation still runs each offset expression in source order. The tests distinguish a missing group from a zero-width match and compare the error messages for offsets outside the option range, outside the subject, and inside a UTF-8 character. [Elixir `Regex.run`](https://elixir.hexdocs.pm/1.20.5/Regex.html#run/3) and [OTP option parsing](https://github.com/erlang/otp/blob/OTP-28.5/erts/emulator/beam/erl_bif_re.c#L358-L367)

`Regex.named_captures/2` and `/3` return a typed map or `nil` for patterns with distinct group names. Values can be binary views or byte-index and length pairs. A match with no named groups returns an empty map. Tests cover unmatched groups and offsets into the subject. [Elixir `Regex.named_captures`](https://elixir.hexdocs.pm/1.20.5/Regex.html#named_captures/3)

`Regex.compile!/1` and `/2` compile runtime binary patterns with default options, a literal string of supported modifiers, or a literal list of supported Erlang options. Interpolation in `~r` uses this path. A rescue can bind `Regex.CompileError` and read its binary message. The pinned test asserts the position text using a regex. String and regex interpolation accept binaries, atoms, integers, floats, chardata lists, and typed structs with a reachable source `String.Chars` implementation. Tests select among these layouts at runtime, cover empty text for `nil`, Unicode atoms and charlists, arbitrary-precision decimal formatting, and verify that the custom implementation runs once per interpolation. A missing implementation gives a located protocol diagnostic. The regex tests also cover the compiled struct's source and options, exported equality, NUL bytes, and the pinned PCRE2 error text and byte position for invalid patterns. Runtime modifier strings, dynamic and additional Erlang options, and invalid modifier handling remain open. [Elixir `String.Chars`](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/lib/string/chars.ex#L27-L63) and [Elixir compilation](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/lib/regex.ex#L206-L237)

`Regex.replace/3` accepts a binary replacement with numbered captures and escaped backslashes. The tests compare the original RPN comment cleanup, empty matches, CRLF and Unicode offsets, missing captures, and malformed replacement diagnostics with pinned Elixir. Template errors are reported only if a match exists. [Elixir replacement semantics](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/lib/regex.ex#L809-L973)

`Regex.replace/3,4` also accepts a synchronous typed callback that returns a binary. Its first argument is the whole match and the remaining arguments receive captured binaries, padded with empty binaries when needed. Literal `global: false` options apply to templates and callbacks. The matcher reports match and depth limits as `SystemLimitError` before calling any replacement. Tests verify that a later failed match leaves callback effects unexecuted and that `global: false` stops after the first match. [Replacement fixture](../tests/m5/regex-replace.ex)

`Regex.scan/2,3` returns capture rows for every match and uses the same typed capture selection and byte offsets as `Regex.run/3`. Tests distinguish an empty scan from empty rows, cover missing and named groups, and verify Unicode byte offsets and offset errors.

The native regex scan reuses match storage and validates a UTF-8 subject once on ordinary character boundaries. For two native release builds running on one logical CPU, replacing every `é` in a 16 KiB subject fell from 95.36 ms to 3.60 ms after removing repeated validation. The 64 KiB case fell from 887.49 ms to 8.00 ms. Each median uses five interleaved measurements after two warm-up runs per build, includes process startup and output, and checks the full result.

Native `Float.to_string/1`, `:erlang.float_to_binary/2` with `[:short]`, and float interpolation link the shortest decimal formatter from the pinned OTP source. The differential corpus decodes unaligned 64-bit fields and compares the exact spelling for positive and negative zero, subnormals, finite extremes, and 2,048 seeded bit patterns. It also checks that NaN and infinity fail the float pattern and that regex interpolation preserves the float text. The hello-world fixture omits the formatter. [OTP shortest float conversion](https://github.com/erlang/otp/blob/OTP-28.5.0.8/erts/emulator/ryu/d2s.c)

`IO.puts/1` writes formatted floats from a stack buffer. The same corpus checks direct output and a runtime choice between integer and float layouts.

`Float.parse/1` returns the parsed float and a slice for the remaining bytes, or `:error` for an invalid prefix. Differential tests cover signed zero, incomplete exponents, underflow, overflow, non-UTF-8 remainders, and 256 seeded decimal prefixes. `round/1` rounds ties away from zero and promotes results that exceed a signed 64-bit integer. `elem/2` on a union with a tuple member reports the Elixir argument error when the runtime value belongs to a non-tuple member.

`Regex.compile/1` and `/2` accept the same supported options and return `{:ok, regex}` or `{:error, {reason, byte_position}}` for pattern syntax errors. An invalid literal modifier string returns `{:error, {:invalid_option, suffix}}`, where the suffix starts at the first unknown modifier. A tuple pattern such as `{:ok, regex}` narrows the compiler's tagged layouts to the success value, including across a function return. The reason is a charlist. The tests match both forms, check an offset after a non-ASCII character, and use the compiled regex directly through an alias in the success pattern. [Elixir `Regex.compile`](https://elixir.hexdocs.pm/1.20.5/Regex.html#compile/2)

## Custom collectors

For a statically typed struct, `for ... into:` can call a reachable `Collectable.into/1` implementation and invoke its returned function. A runtime choice of compatible setup tuples preserves the selected initial accumulator and callback through traversal, finalization, and failure. The native accumulator can move among a finite set of inferred layouts across `{:cont, item}` calls. Tests cover a transition from an atom to a tuple to a binary, initialization before generator effects, exact uniqueness, and finalization of empty input. The halt callback receives the initial accumulator even after a layout change. An error in the halt callback replaces the protected error. A finalization error propagates directly. An accumulator that nests its previous state can exceed the inference limit and receives a located `EXN-LIMIT` diagnostic. [Collector choice fixture](../tests/m6/collector-choice.ex) · [Elixir compiler implementation](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/src/elixir_erl_for.erl#L156-L190)

The destination can also select among several typed custom collector structs at runtime. Each alternative must resolve its own supported `Collectable.into/1`. The compiler evaluates the destination once, then runs the selected setup before the generator. The differential fixture pairs integer and binary accumulators with different callbacks and result layouts. It checks empty input, exact uniqueness, failures during setup and traversal, and the selected finalization and halt callbacks. [Collector destination fixture](../tests/m6/collector-union.ex)

## Custom enumerable delegation

`Enum.reduce/3` can call a reachable custom `Enumerable.reduce/3` directly when its state, reducer, and result fit native layouts. The implementation receives `{:cont, initial}` and a reducer that wraps each user callback result in `{:cont, next}`. It controls traversal and returns the tuple from which `Enum.reduce/3` extracts the accumulator. The fixtures cover source-defined traversal, an empty list, early completion, a raising callback, and specialization when a source module shares the name of the built-in range implementation. [Custom reducer fixture](../tests/m6/source-enumerable-reduce.ex) · [Range fixture](../tests/m6/source-enumerable-range-shadow.ex)

A list-producing comprehension can use the same source-defined reducer with a single variable generator and a typed proper-list result. Each callback prepends the body result to the accumulator. The compiler reverses the list after reduction. Tests cover lexical captures, interleaved source and body effects, empty input, early completion, and a raising body. [Custom reducer fixture](../tests/m6/source-enumerable-reduce.ex) · [Pinned comprehension lowering](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/src/elixir_erl_for.erl#L132-L142)

A custom `Enumerable.reduce/3` may delegate through reached named three-argument functions when each forwards the accumulator and reducer unchanged. The source proof follows both remote and private calls to the native list or range implementation. The fixture checks runtime selection between direct and helper delegation, one execution of each setup effect, and the original helper names in reachability paths.

The final helper can call `Enumerable.reduce/3` when the forwarded source is a statically known proper list, integer range, or a union of those layouts. The fixture compares list and descending range traversal, empty input, and cleanup after a raising reducer. [Protocol delegation fixture](../tests/m6/protocol-delegate.ex) [Pinned Elixir protocol](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/lib/enum.ex)

A reachable struct `Enumerable.reduce/3` implementation can tail-delegate to `Enumerable.List.reduce/3` or `Enumerable.Range.reduce/3`. Multiple clauses and `case` or `cond` branches may select the source when they pass the reduction state and callback through unchanged. Each branch checks that its value fits the selected reducer. Native execution runs the selected source effects once before traversal. Tests cover guarded clauses, source effects, filters, empty input, range traversal, use with a custom collector, and the original protocol function name on a failed clause match. The compiler reports a protocol diagnostic when a delegate reads the reduction state or callback before forwarding them. A mixed list and range delegate can select either source at runtime. The native iterator preserves order and cleanup for `for`, `Enum.map/2`, and `Enum.reduce/3`. The fixture checks an incompatible branch, empty lists, descending ranges, and cleanup after a reducer error. Arbitrary state transitions remain open. [Mixed delegation fixture](../tests/m6/mixed-enumerable.ex)

Custom list and range delegates may assign the delegated result, run effects that are independent of that result, and return it unchanged. The compiler evaluates the source and captures once, then runs those effects after successful traversal. Differential cases cover an empty source, skipped items, a raising body, a named helper, `Enum.reduce/3`, and nested `Enum.flat_map/2`. A delegated reduction inside `try after` runs cleanup after successful traversal, source acquisition failures, and reducer failures. A failure before entering the `try` leaves its cleanup unevaluated. A cleanup failure takes precedence over a body failure. The custom collector fixtures verify the order of cleanup, halt with the initial accumulator, and successful completion. [Enumerable fixture](../tests/m6/collectable.ex)

Different clauses can select different cleanup callbacks. The same delegate can combine plain branches, branches with `try after`, and branches with success-only completion. Each branch retains its source and callback. Tests cover failures during source acquisition and traversal, along with empty sources, `for`, `Enum.map/2`, and `Enum.reduce/3`. [Branch cleanup fixture](../tests/m6/enumerable-branches.ex) · [Mixed completion fixture](../tests/m6/enumerable-mixed-cleanup.ex)

Directly nested `try after` blocks in a reached custom delegate run their cleanup from the innermost scope outward. Pinned comparisons cover `for` and `Enum.map/2` on success, a failing source expression, a failing reducer callback, and two raising cleanup blocks. The outermost cleanup error wins in the tested nested case. [Nested cleanup fixture](../tests/m6/nested-cleanup.ex)

Named delegates can acquire a source inside their own cleanup scope while the calling delegate keeps its cleanup active. Tests cover a plain branch, successful traversal, setup failure before entering an inner scope, source and callback failures, and errors from several cleanups. The fixture also verifies that an inner helper can observe the completed reduction result before outer cleanup runs. Alternate branches with incompatible nested completion layouts remain open. [Scoped delegation fixture](../tests/m6/scoped-enumerable.ex)

`Enum.map/2` uses the same native traversal for typed proper lists, argv, integer ranges, plain maps, and supported custom enumerables. The source expression runs before the callback expression, and traversal invokes the callback once per item. Tests cover a closure with effects, empty input, a captured function, and the effects of a custom `Enumerable` implementation.

`Enum.each/2` runs the callback once per item, discards its values without constructing a result list, and returns `:ok`. Differential tests cover callback creation on empty input, a descending range, and argument order. `Enum.join/1` joins typed binary lists with the default empty separator, including lists produced by `Enum.map/2`.

`Enum.filter/2` uses the same sources and keeps elements whose callback result is truthy. Tests cover `nil` and zero, callback creation on empty input, descending ranges, maps, argv, and custom enumerable delegation. `Enum.reverse/1`, `Enum.take/2`, and `Enum.fetch/2` support typed proper lists and argv. `Enum.min/1` supports scalar elements on those sources, including mixed numeric ties and `Enum.EmptyError` on empty input. List tests cover negative and arbitrary-precision bounds, out-of-range fetches, and `List.duplicate/2` with zero and negative counts.

`Enum.take/2` also supports ranges and custom enumerables that delegate to list or range reduction with a literal nonnegative count fitting in a signed 64-bit integer. Zero evaluates the source argument and skips enumeration. A positive count stops traversal at the bound, and a supported completion observer receives the Elixir reduction tag, reversed items, and remaining count. Differential cases cover exhaustion, a billion-element range taken by one item, and the order of completion and cleanup errors. [Take fixture](../tests/m6/enumerable-take.ex)

Negative literal counts fitting in a signed 64-bit integer support typed custom enumerables whose `Enumerable.slice/1` declares `{:ok, size, callback}` with a single known nonnegative literal size and a consistent callback arity of one or three. The source and slice evaluate once. A three-argument callback receives the clamped start, suffix length, and a step of one. A one-argument callback receives the original enumerable and returns a typed proper list. The suffix can share linked list nodes or an argv buffer when the result layout permits. A zero size evaluates the descriptor and skips its callback. The tests cover argv tails, mixed list layouts, and the short-list error with its arguments and failed clauses. Deprecated two-argument callbacks and the reduction fallback remain outside this subset. [Slice fixture](../tests/m6/enumerable-slice.ex) [Pinned Elixir slicing implementation](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/lib/enum.ex#L4479-L4527)

A three-argument callback also supports a descriptor size computed directly by `length/1` on a typed proper list. The descriptor evaluates once. The callback receives the clamped suffix bounds for that runtime length and is skipped when the list is empty. The tests include an argv tail, the minimum signed count, and failures during source evaluation, descriptor setup, and callback execution. [Runtime size fixture](../tests/m6/enumerable-runtime-slice.ex)

`Enum.find_index/2` and `Enum.split_with/2` support a known proper list layout or argv. `find_index` stops at the first truthy result. `split_with` visits each item once and preserves order in both result lists. Tests cover the order of source and callback effects, empty input, and zero as a truthy callback result. The quicksort fixture exercises partitioning and ordinary recursion together.

Comprehensions and callback-based enumeration can traverse proper lists whose layout varies at runtime. The loop reads elements from the selected list directly. A differential fixture chooses among an empty list, a linked list of integers, and an argv view. It verifies iteration order, an integer guard, mapping, short-circuit indexing, and partitioning. The quicksort and collection-division fixtures use `Enum.each/2` to print the resulting lists.

When `Enum.join/1` immediately consumes `Enum.map/2` with binary results, the generated traversal appends each mapped value to a byte buffer. This preserves source and callback evaluation order, including empty inputs and mapper errors. Ordinary `Enum.map/2` collects into a temporary vector and materializes a linked list whose tails can share storage.

`Enum.join/1,2` also accepts typed proper lists with `String.Chars` elements. The tests cover binary values, `nil`, atoms, arbitrary-precision integers, floats, Unicode charlists, and a native struct implementation of `String.Chars`. With nonbinary mapper results, `Enum.map/2 |> Enum.join/1` finishes mapping before string conversion. `Enum.map_join/3` converts each mapped value before invoking the mapper for the next item, with eager evaluation of its enumerable, separator, and callback arguments. The differential cases also exercise empty input.

`String.split/2,3` accepts a single binary delimiter and literal `parts` and `trim` options. Nonempty delimiters split by byte position. An empty delimiter splits at grapheme boundaries, including the leading and trailing empty pieces when requested. The tests cover repeated delimiters, invalid UTF-8, Unicode clusters, and early termination at the part limit. A known nonempty delimiter omits the grapheme dependency.

`Regex.split/2,3` and the corresponding `String.split` calls accept compiled patterns. The native splitter preserves argument order and supports literal `:on` and `:include_captures` along with `:parts` and `:trim`. `Regex.source/1`, `Regex.opts/1`, and `Regex.names/1` expose the stored pattern, options, and sorted capture names. `Regex.escape/1` escapes the pinned metacharacter bytes without linking PCRE2 and preserves other bytes, including invalid UTF-8. The tests compare retained empty pieces, zero-width matches, Unicode and CRLF offsets, and the remaining bytes at the part limit. Regex splitting shares the native match loop used by replacement and returns slices of the original input.

`String.starts_with?/2`, `String.ends_with?/2`, and `String.contains?/2` accept a binary or typed proper list of binaries, including runtime unions of those layouts. The original upstream cases check empty patterns and pattern lists, matches at both ends, and Unicode text. `String.replace_prefix/3` replaces one matching prefix and can return a slice when deleting it. The native matches and replacement compare bytes, including NUL and invalid UTF-8. Tests verify mixed prefix layouts, empty prefixes, matches within a grapheme, and argument evaluation order.

`Map.new/2` runs a callback over a typed enumerable and builds the map directly from its key-value pairs. The tests verify callback effects in source order, replacement of duplicate keys, distinct integer and float keys, and empty input. The original XML attribute extraction uses `Regex.scan/3` and `Map.new/2` together.

`Stream.iterate/2` works with `Enum.take/2` and `Enum.fetch/2` for a finite set of inferred state layouts. Each enumeration starts from the stored seed. Taking zero values and fetching index zero leave the step callback untouched, and fetching a later index retains only the current state. The tests verify step effects, repeated enumeration, layout changes, and errors from a callback encountered during negative traversal. The original streaming Fibonacci fixture compares indexes through 1,000 with pinned Elixir.

`Stream.resource/3` works with the same consumers for typed proper-list batches and `:halt` results. `Enum.take/2` skips startup for zero items. Once started, the resource cleans up the latest state on completion and early termination, and it uses the preceding state if the step callback raises. Tests cover cleanup errors, negative and out-of-range indexes, and empty batches. The original Halton sequence matches Elixir for bases 2, 3, 7, and an arbitrary-precision base.

`Enum.reduce/3` supports the same sources with a known two-argument callback. The source, seed, and callback expressions run in that order before traversal. Tests exercise a callback that matches partial-byte bitstrings and moves its accumulator among atom, tuple, and bitstring layouts, including empty input and a custom enumerable.

A delegate used by `Enum.reduce/3` or a leading `for reduce:` generator can read its raw `{:done, accumulator}` result in effects before returning it unchanged. The projected callback receives the actual final accumulator after list or range traversal. Tests cover accumulator layout changes, empty input, a filter, an unchanged plain branch, and a reducer error that bypasses completion. Other consumers still need their own reduction-result lowering. [Enumerable result fixture](../tests/m6/enumerable-result.ex)

`Enum.reduce/3` can also use a delegate that binds the delegated result and returns a transformed tuple. The completion receives the actual `{:done, accumulator}`. `Enum.reduce/3` projects the returned tuple's second element, which may have a different layout from the loop accumulator. A plain branch can return its original accumulator. Cleanup encloses traversal and transformation and retains error precedence. The projected reducer drives `:cont` to `:done`. Native halt and suspension requests, continuation execution, and transformed results in other consumers remain open. [Transformation fixture](../tests/m6/enumerable-transform.ex)

## Comprehension generators and reductions

Binary generators can take their full frame width from a pinned runtime integer. The tests cover unaligned sources, widths in bits and bytes, incomplete final frames, and negative or arbitrary-precision widths. A fixed zero-width generator receives a compile-time diagnostic. A computed zero-width frame raises `ArgumentError` in native execution because traversal cannot advance.

A map can supply `{key, value}` pairs when the compiler can rule out an atom `:__struct__` tag. The tests cover filtering into another map, reduction, empty input, `1` and `1.0` as separate keys, and a non-atom value under `:__struct__`. Map iteration order is unspecified, as in Elixir and Erlang. Native maps iterate in whatever order is fastest, which can differ from BEAM and between runs, and nothing sorts entries to imitate BEAM. The tests compare map contents and order-independent reduction results. [Elixir maps](https://elixir.hexdocs.pm/1.20.5/Map.html)

The [event index example](../examples/event-index.ex) parses binary prefixes with `with`, skips malformed integer records, and builds a mixed-key map with `for into: %{}`. Tests distinguish integer `1` from float `1.0` and confirm that equivalent spellings of an arbitrary-precision integer coalesce. Run `exn run examples/event-index.ex --entry ExNativeEventIndex.main/0 --native -- int:1 real:one text:label` for the three key types.

`for ... reduce:` evaluates its outer generator expression before the initial accumulator. A custom enumerable starts its reduction after both are available. The differential tests cover these effects for list, binary, and delegated generators. An accumulator can change among a finite set of inferred layouts. The fixtures transition from an atom to a binary to a tuple and preserve the original atom for empty input. Repeatedly nesting the previous accumulator can exceed the compiler's inference limit and produces a located `EXN-LIMIT` diagnostic. [Elixir comprehension lowering](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/src/elixir_erl_for.erl#L217-L274)

Native `Stream.unfold/2` defers each callback until enumeration. `Enum.take/2` and `Enum.fetch/2` accept numeric bounds and indices, including negative values for finite streams. Enumeration stops at `nil` or when a forward consumer has enough values. A malformed callback result raises `CaseClauseError`. Tests cover changing state and element layouts, exact evaluation order, and the original Fibonacci sequence through 100 values. The sibling example is runnable as an Elixir script at `5f9a5e3`. [Unfold fixture](../tests/snippets/stream.ex)

`is_function/2` compares the runtime arity of admitted functions, closures, and stream functions. Invalid arities produce the pinned argument errors during ordinary calls and fail the guard when used as a guard. Tests compare captures, stream wrappers, very large arities, and nonfunction values.

## Real-world snippet regressions

The [snippet fixtures](../tests/snippets/workloads.ex) retain the original modules at `d1542782a574` and add entry points for differential tests. Population count covers every byte and inputs that truncate to a byte, including negative and arbitrary-precision integers. Byte reversal covers UTF-8 and arbitrary bytes. The greeter uses default arguments and joins proper binary lists, empty lists, and argv. Both the recursive and enumerative Fibonacci functions match an independent integer reference. [Source repository](https://github.com/pmarreck/elixir-snippets/tree/d1542782a5742d1e1c31eb0d142abd3e37f23de9) and [fixture license](../tests/snippets/LICENSE)

The `repeat` macro uses `Range.new/2` when its bound comes from argv. The native range preserves the inferred direction and emits the pinned Elixir deprecation warning once on descending ranges. The fixture compares stdout exactly and checks the shared warning message. Elixir also prints a stack trace with the warning.

The original [maze renderer](../tests/snippets/maze.ex) runs natively with a supplied wall map. It exercises tuple-key lookup inside nested range traversals, proper-list concatenation with `++`, recursive flattening with `List.flatten/1`, and byte repetition with `String.duplicate/2`. Native output matches Elixir for three board sizes.

The maze renderer benchmark uses the original `Maze.get/3` to render 500 boards with alternating wall maps, a height of 20, and widths from 20 through 22. The native optimization keeps machine-sized ranges in fixed-width arithmetic even in programs with arbitrary-precision integers and borrows tuple keys for exact map lookups. The range tests exercise the transitions at both signed 64-bit limits.

| CPU affinity | Native startup | Elixir startup | Native render before | Native render after | Elixir render |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1 logical CPU | 2.06 ms | 255.85 ms | 141.72 ms | 118.10 ms | 36.58 ms |
| 12 logical CPUs | 1.60 ms | 244.02 ms | 141.34 ms | 117.70 ms | 36.48 ms |

The startup medians use zero boards and include process launch and exit. The renderer medians start at the ready line after 20 warm-up boards and end at the checksum line. Each series uses nine samples after three discarded runs, with one Elixir scheduler per available logical CPU. The native baseline is `r124-a407fb`. Both native builds use `--release`, and the Elixir modules are precompiled on the pinned runtime.

Fusing the two inner `Enum.map/2 |> Enum.join/1` calls reduced the one-CPU release median from 131.35 ms at `r125-3e1620` to 80.57 ms. Precompiled Elixir took 38.52 ms in the same interleaved run. Nine measured samples followed two discarded runs per binary, each with 20 boards of in-process warm-up. All timed runs produced checksum `4223414`.

Borrowing from OTP's private binary append, native bit construction can reuse the backing vector of a uniquely held buffer. Shared binaries and slices supply their bytes through the normal bit writer. Binary collectors hand off their completed vectors without copying the payload. In a separate interleaved run on one logical CPU, the release median for 500 boards fell from 71.92 ms at `r126-aa3aa6` to 60.21 ms with the same checksum. Precompiled Elixir took 36.00 ms.

For lookups with atom and integer tuple keys, the compiler scans tables whose allocated capacity is at most three entries and hashes the key for larger tables. In a separate comparison with buffer reuse enabled in both builds, this cut the 500-board release median from 61.41 ms to 50.03 ms on one CPU. Precompiled Elixir took 36.46 ms.

The compact profile also selects dlmalloc for a reached fused `Enum.map/2 |> Enum.join/1`. On the original renderer, the allocator reduced the warmed 500-board median from 49.61 ms to 21.72 ms. Precompiled Elixir took 37.03 ms. Median zero-board launch and exit took 1.65 ms before the change, 1.51 ms with dlmalloc, and 254.35 ms with Elixir. The stripped executable grew from 122,880 to 125,392 bytes. The interleaved runs used one logical CPU, two discarded samples, nine measured samples, and checksum `4223414`. On a separate 20-board syscall trace, the previous compact build made 500 `mmap` and 498 `munmap` calls. With dlmalloc it made one `mmap` call and zero `munmap` calls.

With the published `r245-9ed8f6` compiler, a later interleaved run measured 25.01 ms for the 125,744-byte small executable, 45.94 ms for precompiled Elixir, and 59.54 ms for the small `r240-6f9062` baseline. It used the same 500 boards, warm-up, sample count, CPU affinity, and checksum. The `r245` executable had no Nix store references.

The [original maze generator](../tests/snippets/maze-generation.ex) also compiles with an explicit integer seed triplet. Its native grid matches pinned Elixir for five board dimensions and seeds, including negative and arbitrary-precision seeds. The check independently verifies the boundary, cell connectivity, and the expected number of passages in the spanning tree. The native target supports legacy `:random.seed/1` and `:random.uniform/1`, discarded `:rand.seed/2` results for `:exs64` and `:exsss` with integer triplets, and list `Enum.shuffle/1`. The random fixture checks both shuffle sequences, seed replacement, and boundary errors against Elixir and checks that unseeded shuffles preserve the input elements.

The published `r252-f8bb84` small renderer was 125,904 bytes with no Nix store references. In nine paired samples after two discarded pairs on one logical CPU, its warmed median was 21.55 ms for 500 boards and pinned Elixir's was 35.54 ms. Both produced checksum `4223414`. A separate zero-board measurement that included process startup and exit had medians of 2.61 ms for the native executable and 458.57 ms for Elixir loading the source.

The separate full generator benchmark varies the width from 20 through 22, fixes the height at 20, and advances the seed on every board. The native release executable and precompiled Elixir both produced checksum `4129450` for 500 boards. Hyperfine 1.20.0 measured seven runs after two warmups on one logical CPU with one Elixir scheduler. Medians included process launch and exit. The zero-board median was 2.30 ms native and 262.70 ms Elixir. The 500-board median was 10.29 s native and 0.93 s Elixir. An instrumented copy-on-write build counted 628,560 wall-map copies containing 308,280,410 total entries.

The compiler uses a shared hash trie when a reachable function updates a map. An update copies the nodes along the affected hash path and reuses unaffected branches. The map fixtures verify that previous snapshots retain their values and that unequal keys with identical hashes remain distinct. Read-only map programs keep the existing hash table. Small literal shuffles also decorate elements on the stack before sorting, preserving the pinned random sequence and leaving the original lists immutable.

| Original maze generator | Copy-on-write table | Shared hash trie and shuffle | Elixir |
| --- | ---: | ---: | ---: |
| Zero boards | 0.661 ms | 0.513 ms | 257.384 ms |
| 500 boards | 11,170.746 ms | 1,217.399 ms | 950.674 ms |
| Stripped native bytes | 520,808 | 514,952 | |

The one-CPU medians use seven measured runs after two warmups in alternating order. Both native executables are size-optimized release builds and the Elixir module is precompiled. The timer includes process launch and exit. Every one-CPU 500-board run checked the same checksum. On 12 logical CPUs, Hyperfine medians from five runs after one warmup were 9.469 s for the old build, 1.179 s for the new build, and 0.936 s for Elixir. The zero-board medians were 0.787 ms, 0.558 ms, and 246.719 ms. Map traversal depends on the hash path and the shuffle uses four elements on this workload, so the changes target copying and allocation.

The `--fast` profile statically links mimalloc 3.5.3 for Rust allocations. It uses the same application optimization settings as `--release`. On the 20-board allocation probe, `strace` counted 2,281 mappings and 2,278 unmaps in the release build, and five mappings and zero unmaps in the fast build.

| Profile | Bytes | Startup, 1 CPU / 12 CPUs | Warmed 500 boards, 1 CPU / 12 CPUs |
| --- | ---: | ---: | ---: |
| `--release` | 514,088 | 0.732 / 0.955 ms | 1,255.948 / 1,251.275 ms |
| `--small` | 159,112 | 0.510 / 0.754 ms | 1,232.475 / 1,218.801 ms |
| `--fast` | 751,728 | 29.615 / 25.428 ms | 438.843 / 432.902 ms |
| Elixir | | 282.965 / 288.947 ms | 706.081 / 698.084 ms |

Each median uses seven measured samples after two warmups in alternating order. The startup run generates zero boards and includes process exit. The warmed run prints the checksum for 20 boards before the timer starts and the checksum for the next 500 boards when it ends. The fast startup samples ranged from about 7 to 73 ms in this series. All three native executables were stripped, linked against musl, and had empty Nix store reference lists.

The small profile uses dlmalloc 0.2.14 for native applications with reachable map updates or fused mapping and joining. Trivial programs keep their existing allocator. In a separate interleaved comparison, the change added 2,376 bytes to the maze generator. Each native executable produced the exact Elixir checksums and had no Nix store references.

| Profile | Bytes | Startup, 1 CPU / 12 CPUs | Warmed 500 boards, 1 CPU / 12 CPUs |
| --- | ---: | ---: | ---: |
| Previous `--small` | 159,112 | 0.624 / 0.774 ms | 1,144.163 / 1,146.656 ms |
| Current `--small` | 161,488 | 0.477 / 0.778 ms | 666.242 / 664.623 ms |
| Elixir | | 262.521 / 249.074 ms | 676.922 / 665.103 ms |

This comparison used seven measured samples per affinity mask, with the same zero-board startup and 20-board warm-up procedures. Small-profile steady-state results were close to pinned Elixir at both affinities.

Build a fast generator with `exn build tests/snippets/maze-generation.ex --entry NativeMazeGeneration.benchmark/0 --native --fast --out maze-benchmark`. Run `./maze-benchmark 500 20` to print a warmup checksum followed by the 500-board checksum.

The `NativeSnippetWorkloads.population_benchmark/0` entry point at `r119-94cd31` sums the original snippet's counts for integers from one through the supplied limit. The native release executable and precompiled Elixir 1.20.5 both printed `7999937` for two million inputs. Hyperfine 1.20.0 measured eleven runs after three warmups on one logical CPU, with one scheduler for Elixir. Build and compilation times are outside these process-runtime measurements.

| Input count | Native median | Elixir median |
| --- | ---: | ---: |
| 0 | 0.38 ms | 244 ms |
| 2,000,000 | 1,679 ms | 327 ms |

The two-million-input run took about 5.1 times as long in native code. The difference between the zero-work and full-run medians is approximately 1,679 ms for native and 83 ms for Elixir.

The current compiler recognizes an exhaustive two-clause fold that sums unsigned one-bit fields into an integer accumulator. The native loop counts whole machine words and reads only the edge fragments of unaligned views. A single eight-bit integer construction selects an immutable byte without allocating. The exact tests cover empty input, unaligned bytes, partial-bit widths, large positive and negative seeds, and a signed one-bit fold that retains its source behavior. [Bit population fixture](../tests/m5/population.ex)

The `population_warmed/0` entry prints the results of 250,000 warmup counts and two million measured counts. All profiles printed `999922` and `7999937`. Each median uses seven measured processes and two warmups in rotating order on one logical CPU of an AMD Ryzen Threadripper 3990X. The precompiled Elixir 1.20.5 run uses one scheduler. Timed work starts at the first checksum and ends at the second. Total time includes startup, warmup, measured work, and process exit. Native outputs are stripped, statically linked against musl, and have empty Nix reference lists.

| Build | Bytes | Timed work | Total |
| --- | ---: | ---: | ---: |
| Baseline `r223-647a28`, release | 449,664 | 1,567 ms | 1,764 ms |
| Bulk fold, release | 445,792 | 533 ms | 603 ms |
| Bulk fold and one-byte literals, release | 444,992 | 23.0 ms | 28.8 ms |
| Bulk fold and one-byte literals, small | 96,352 | 22.3 ms | 29.2 ms |
| Elixir 1.20.5 | | 81.5 ms | 363 ms |

Build the small profile with `bin/exn build tests/snippets/workloads.ex --entry NativeSnippetWorkloads.population_warmed/0 --native --small --out population-warmed`. Run `./population-warmed 250000 2000000` to reproduce the two checksums.

### Additional snippet survey

The functional FizzBuzz example from sibling commit `ca0fe36` runs natively using its recursive `curry/3` and `apply/2`. It also exercises `Range.new/3` with a runtime endpoint and binary concatenation across a union. The fixtures compare FizzBuzz output through 300, an empty range, range-step errors, and a nonbinary concatenation error against Elixir. [Functional FizzBuzz fixture](../tests/snippets/functional-fizzbuzz.ex)

The original RLE encoder and decoder from sibling commit `b2f43ca` run natively. The compiler preserves the types at the front of a list while retaining its shared storage. In the encoder, the updated run tuple at the head can never match the following integer. Ruling out that branch prevents the compiler from inferring another nested tuple on each recursive call. Tests compare exact encoded runs and decoded values against Elixir and an independent grouping oracle, including 5,000 identical values and a seeded mixed input. [RLE fixture](../tests/snippets/rle.ex)

Pinned Elixir 1.20.5 parses all 57 tracked Elixir files after the repairs at `10cad0f` and `732b255` in the snippet repository. All 57 files parse without warnings at sibling commit `1477f34`. The repairs also cover a UUID guard that previously failed during module compilation and replace the old chunk and partition APIs in two benchmarks and examples. Bounded probes extract the original module declarations where a script includes top-level benchmarks, CLI I/O, or ExUnit tests.

The [additional fixtures](../tests/snippets/additional.ex) compare the original FizzBuzz, both factorial versions, the fixed-point combinator, Damerau-Levenshtein distance, ID3v1 binary parsing, ordered-list check, power-of-two check, and `returning` macro against Elixir and independent expected outputs. ID3 tests place the tag after audio prefixes of different byte lengths and use the pinned size from sibling commit `e9a7e69`. The parser check calls `parse_binary/1` directly. The restored Caesar rotation and UUID validator also run natively. The Caesar fixture supplies input through argv and calls the binary transformation directly. The integer-power fixture calls the original `Math.Integer.algorithmic_pow/2` with zero, signed, and arbitrary-precision inputs.

The original `Collection.divide/2` matches Elixir for runtime bucket counts and input values. The test compares every bucket boundary and value, including empty buckets, duplicate values, and arbitrary-precision integers.

The original printable-binary codec matches Elixir's encoded text and round-trips all 256 byte values. Its invalid-character errors exercise `Kernel.inspect/1` on binary values. The binary inspection tests cover escaped characters, invalid UTF-8, Unicode, and both default output limits. Integer bit segments accept a typed union containing integers and report the segment error when given another value. The tests also check error precedence when the segment size is invalid.

The original Sparkline uses regex splitting, `Float.parse/1`, `Enum.min/1`, `Enum.max/1`, and `round/1`. The fixture compares printed sparklines for integer, fractional, signed, and exponent input. It also checks the error when every value is equal and the numeric representation retained for equal extrema.

The regex exercise from sibling commit `8d6e1ed` runs natively. The compiler retains each literal atom-key field's layout while storing the map in the existing homogeneous table. A pattern can therefore recover the proper list at `:stack` even when `:debug` is an atom. The fixture compares the original scanner's result and debug output, including Unicode character sets, missing delimiters, and malformed sets. [Regex exercise fixture](../tests/snippets/regex-exercise.ex)

The original suffix matcher, Halton sequence, and cookie-header matcher are exercised from sibling commit `5f9a5e3`. The fixture compares UTF-8 suffix matching and truncation, exact rational fractions from `Stream.resource/3`, and clause priority when cookie headers repeat. An independent digit-reversal oracle checks the Halton fractions, including a base wider than 64 bits. [Additional snippet fixtures](../tests/snippets/more-samples.ex)

The original side-by-side cluster checker from sibling commit `5f9a5e3` runs with `Enum.dedup/1` over typed proper lists. Tests compare all four original examples, runtime binary arguments, and exact adjacent equality for mixed integers, floats, atoms, and tuples. Repeated values in separated runs are retained. [Side-by-side fixture](../tests/snippets/side-by-side.ex)

The original `MyersDiff.apply/2` from sibling commit `5f9a5e3` consumes typed skip, insertion, and deletion tuples. Literal lists and recursive prepends retain the tuple tags needed to narrow the command arguments. Tests compare ASCII and UTF-8 scripts, empty input, and failures when the script or the input runs out. Native `String.myers_difference/2` generates the scripts over Unicode graphemes using the independently implemented algorithm shared with `List.myers_difference/2,3`. The upstream test and 1,445 oracle comparisons cover repeated insertions, equal paths, extended graphemes, and malformed UTF-8. The snippet fixture checks exact ASCII and Unicode round trips and verifies clean original-code provenance. [Myers apply fixture](../tests/snippets/myers-diff-apply.ex)

Three more modules from sibling commit `5f9a5e3` run natively. The do-block demonstration checks eager evaluation and keyword access. `Upto100.go/0` prints all eleven arithmetic expressions in source traversal order, checked against a separate exhaustive search. `StreamingFizzBuzz` uses the original `Stream.resource/3` with finite `Enum.take/2`, comparing empty, positive, and negative starts with Elixir and independently calculated labels. [Do-block fixture](../tests/snippets/do-block.ex) · [Arithmetic search fixture](../tests/snippets/upto100.ex) · [Stream fixture](../tests/snippets/streaming-fizzbuzz.ex)

The original deep-value search from sibling commit `5f9a5e3` runs natively with `Enum.flat_map/2` over typed maps. The differential fixture checks a nested match, a top-level match, and an absent value. The adapter traverses each mapper result before invoking the mapper again. The tests cover mapper effects, empty lists, one-level flattening that retains nested lists, and integer ranges. [Deep-value fixture](../tests/snippets/find-deep-values.ex)

The original XML parser from sibling commit `5f9a5e3` runs natively. Its result has a typed cyclic map layout, while each actual parsed tree is finite. The compiler uses the contents function's base clause to determine the remaining input field, then checks the map layout when the recursive element body finishes. The differential fixtures cover the seven original cases, Unicode attribute values, malformed input, 64 levels of nesting, and 32 siblings. They also compare an uncaught error that prints a recursively typed parsed value. The native recursion rule applies to a single-clause function returning a tuple with one recursively typed map field. Recursive ETF output currently receives a compiler diagnostic. [XML parser fixture](../tests/snippets/xml-parser.ex)

`IO.iodata_to_binary/1` compiles for a binary or a typed proper list containing only binaries. The native path joins raw bytes and preserves malformed UTF-8. The fixture verifies embedded NUL, malformed bytes, an empty list, and omission of regex or recursive-map support from the standalone byte program. Nested and integer iodata layouts remain open.

The original `Mandelbrot.set/0` from sibling commit `5f9a5e3` produces the same 22-by-60 ASCII image in Elixir and native code. The fixture also checks each pixel against a separate implementation of the iteration. The original `Parallel.pmap/2` runs with `--actor`, spawning linked children and selectively receiving each result in input order. Tests compare the ordered results with Elixir and independently calculated squares for up to 256 children. [Mandelbrot fixture](../tests/snippets/mandelbrot.ex) · [Parallel map fixture](../tests/snippets/parallel.ex)

The original `StreamingPi.stream/0` from sibling commit `5f9a5e3` runs natively with its arbitrary-precision state and inspection options. The fixture compares every logged state and the output with Elixir for zero, six, and 52 digits. The final digits are also checked against a fixed sequence. The original command-line body also runs as a native entry point. The tests compare stderr, logged states, the final decimal line, and the error for missing arguments. [Streaming Pi fixture](../tests/snippets/streaming-pi.ex)

The original `IterativeGamblingSimulator` runs natively. `:rand.uniform/0` uses the same native generator state as `Enum.shuffle/1`. The fixture compares the exact float bits before and after a shuffle for both supported seed algorithms, checks the unseeded range, and compares guaranteed loss, guaranteed win, and the original default configuration using a fixed seed. [Gambling fixture](../tests/snippets/gambling.ex)

Native `String.upcase/1,2` and `String.downcase/1,2` use casing data derived from the pinned Elixir implementation. Default, ASCII, Greek, and Turkic literal modes preserve malformed bytes. The Greek mode accounts for case-ignorable characters around a final sigma. ASCII-only programs omit the Unicode data. Ten upstream cases and differential fixtures cover case expansions, contextual Greek mappings, dotted and dotless I, and malformed bytes. The seven original comprehension cases match Elixir, including uppercasing names, binary generators, collecting into a binary, and a pinned tuple pattern. The optional echo example uses the still-open `IO.stream/2` adapter. [String case fixture](../tests/upstream/string-case.ex) · [Comprehension fixture](../tests/snippets/for-syntax.ex)

The original numbers-to-words implementation, including its integer-power dependency, compiles with a recursive list layout for nested groups of binary words. The differential fixture compares negative and zero inputs, large groups up to decillions, and the source error beyond its range. It exercises exact and loose nested equality, list length, and flattening with a suffix that retains nested values. The nested-list layout covers direct self recursion that returns a proper list with scalar leaves. [Numbers-to-words fixture](../tests/snippets/numbers-to-words.ex)

The original Sparkline specification example from sibling commit `c159765` matches its two stored expected results and a third runtime input. The compiler follows the source function returning the specification map and infers the exact layout of its `:draw` field. Lookup still evaluates its explicit default. Tests cover a heterogeneous map, missing fields, and a runtime key that can overwrite a literal entry. The closure-pin excerpt from `fn_match.exs` also matches Elixir. [Sparkline specification fixture](../tests/snippets/sparkline-idea.ex) · [Closure pin fixture](../tests/snippets/closure-pin.ex)

The table records the remaining source boundaries from the 57-file survey.

| Snippets | Reached feature outside current native coverage |
| --- | --- |
| `ets_omg_mutable.exs`, `maze_generator_using_process_dict.exs`, `pooled_concurrency_demo.exs` | ETS, the process dictionary, and distributed nodes |
| `example of using ExCrypto.exs`, `how to hash some data.exs`, `how to update a changeset value on the fly.exs`, `scraper.exs` | External crypto, Ecto, and scraping libraries or OTP services |
| `single_file_app_logger.exs`, `json_parser_pattern_matching.exs` | Logger and application environment state. The JSON parser also evaluates generated Elixir source with `Code.eval_string/1`. |
| `png_parser.ex`, `spawns.exs` | OTP zlib streams and the `:timer.tc/1` benchmark wrapper |
| `example of "for" syntax.exs`, `fn_match.exs`, `rpn_forth_thing.exs` | Optional line streaming, BEAM function metadata, and the complete interpreter dictionary. The comprehension, closure-pin, and regex cleanup excerpts have differential coverage. |


## M7 reachability and pruning

The [M7 check](../tests/m7/check.sh) builds the same filtering entry with and without an extra module that defines a second `Enumerable` implementation, an unused recursive function, and a pipeline that reaches regex, grapheme segmentation, and arbitrary-precision integers. The two builds produce identical emitted Rust, Cargo manifests and lockfiles, and executable bytes. The expanded build still matches Elixir output and reports the original closure and enumerable paths. Selecting the extra pipeline as the entry makes its enumerable path and all three dependencies appear in the reachability report.

Generated Rust includes typed layouts referenced by retained functions and their transitive storage dependencies. The compiler follows layout names from the emitted code through the declarations. It preserves generated line locations after assembling the declarations. The seeded maze fixture checks that every declared layout is referenced, and the specialization fixture verifies that the entry's source map still resolves to the generated function.

The same check exercises an accumulator that starts as an integer and then becomes a tuple. The compiler follows calls in the final typed program from the entry and drops abandoned function specializations before recursion lowering and code generation. The check verifies that only the surviving specialization is emitted, that its source function remains reachable, and that the executable matches Elixir.

For the `r147-d08b38` sources on linux-amd64, the stripped, statically linked musl builds of three sample programs matched precompiled Elixir 1.20.5. The byte counts describe executable files. Each timing includes launching the process, running the example with its default input, and exiting.

| Example | Release bytes | Small bytes | Release, 1 / 12 CPUs (ms) | Small, 1 / 12 CPUs (ms) | Elixir, 1 / 12 CPUs (ms) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Binary codec | 465,024 | 116,160 | 0.450 / 0.628 | 0.427 / 0.543 | 252.251 / 244.693 |
| Grapheme clip | 452,544 | 106,304 | 0.451 / 0.495 | 0.416 / 0.467 | 262.576 / 258.479 |
| Event index | 461,536 | 107,232 | 0.464 / 0.627 | 0.434 / 0.505 | 252.410 / 240.980 |

Hyperfine 1.20.0 measured 15 runs after three warmups for each command, with Linux CPU affinity and the corresponding number of Elixir schedulers. The Rust nightly 2026-11-15 builds use size optimization, full LTO, rust-lld, and symbol stripping. The small profile uses a rebuilt standard library and immediate aborts on Rust panics. For the codec, the `.text` section was 356,790 bytes in release and 84,159 bytes in small. The launch measurements include only a few operations per sample. Sustained processing measurements for individual workloads are listed with their fixtures.

## M8 actor runtime

`exn run examples/binary-codec.ex --entry ExNativeBinaryCodec.main/0 --actor --release` runs the entry on a Tokio 1.48 runtime. An entry using the existing synchronous language subset completes with its ordinary output and exit status. The actor package includes Tokio and its runtime features in the build, and the native package keeps its separate dependency graph. The public CLI check covers argument forwarding, source errors, and normal root return.

`self/0`, `is_pid/1`, PID equality, `spawn/1` with resolved zero-arity functions, `spawn/3` with a literal module, function, and argument list, and `send/2` to a local PID work in actor builds. Each PID identifies its runtime and process. The actor runtime owns weak references to the mailboxes, and sends return their original value. Source fixtures pass PIDs and shared binaries as typed terms. The tests exercise a parent and child exchanging messages through the runtime and check that normal root exit and failure release suspended children.

Each inbox has one receiver. Closing an inbox releases its queued messages. Receives leave unmatched messages in order. A zero timeout scans the queue present at entry. A finite deadline applies to the enqueue time, and incoming nonmatches leave that deadline intact. Virtual-time cases exercise both sides of the deadline after suspension and confirm that an infinite receive resumes from its scan cursor. [Mailbox tests](../tests/m8/mailbox.rs)

Selective receive visits messages in arrival order and tests clauses in source order. After a match, the generated code removes the message and evaluates the selected body with its typed bindings. The compiler derives the message layout from the reachable local sends, including sends found after an earlier function was analyzed. A receive whose result is needed to infer every send site can still fail to lower. The compiler evaluates the timeout expression once and supports zero, finite millisecond, and infinite waits. A queued match can succeed before an invalid timeout reports `:timeout_value`. The tests cover this edge, retained messages, guards, pins, and a parent-child request and reply. [Actor differential tests](../tests/m8/check.sh)

Suspending functions propagate through calls, protected regions, resource callbacks, and custom collectors. The timeout fixture verifies ten million self or mutual tail transfers with zero timeouts. The mailbox transfer fixture sends an owned list of binaries between the root and a worker. Both builds check a checksum and an `after` cleanup marker over ten million request and reply cycles with a 256 KiB stack and a 64 MiB address-space limit. A counting allocator observes allocations across Tokio threads. The gate compares peak live bytes and bytes remaining after shutdown against the zero-transfer run in each build profile. [Transfer check](../tests/m8/transfers.sh)

Run the actor lifecycle example with `exn run examples/actor-lifecycle.ex --entry ExNativeActorLifecycle.main/0 --actor --release`. The root waits for the worker to become ready, sends a request, prints its reply, and waits for the worker to acknowledge shutdown. [Actor lifecycle example](../examples/actor-lifecycle.ex)

`make_ref/0` allocates a unique local reference. References work in equality checks, message fields, pins, and `is_reference/1`. `Process.alive?/1` looks up the identity in the local process table. The tests cover a live worker and a stale PID from a previous runtime. [Reference fixture](../tests/m9/references.ex)

`Process.register/2`, `Process.whereis/1`, and `Process.unregister/1` manage local process names. The actor table resolves a named send to a PID before posting. A process releases its name when it exits. The tests compare replies and errors with Elixir, including reserved and duplicate names, and exercise simultaneous claims for one name. [Registry fixture](../tests/m9/registry.ex)

`Process.monitor/1` and `:erlang.monitor(:process, pid)` watch local PIDs and deliver typed `{:DOWN, ref, :process, pid, reason}` messages. `Process.demonitor/1,2` accepts literal option lists with `:info` and `:flush`. The source fixture compares the removal of the first matching five-element tuple and the preservation of unrelated messages with Elixir. [Monitor fixture](../tests/m9/monitors.ex)

`spawn_monitor/1` and `spawn_monitor/3` install monitoring before the child can run. They return the child PID and reference together. The tests include an immediately returning callback and a monitored module function with a typed exit argument. [Monitor fixture](../tests/m9/monitors.ex)

Local `Process.spawn/2,4` accepts link and monitor options, including monitor tags, priority notifications, and aliases. The compiler resolves the spawned closure or module function ahead of time. The runtime installs links and monitors before starting the child. Scheduler and heap options outside the actor runtime's supported scope produce an explicit diagnostic. The differential covers both runtime preferences at one, two, and four workers. [Spawn options fixture](../tests/stdlib/native/spawn_options.ex)

`spawn_link/1,3` installs a bidirectional link before the child can run. Repeated `Process.link/1` calls keep one link, and either process can remove it with `Process.unlink/1`. `Process.flag(:trap_exit, boolean)` returns the process's previous setting. `Process.exit/2` sends a typed reason to a local PID. Trapped signals arrive as typed `{:EXIT, pid, reason}` messages and use ordinary selective receive. Only the atoms `:normal` and `:kill` receive their special treatment. The compiler derives the layouts of delivered exit reasons from reachable `exit/1` and `Process.exit/2` calls. [Signal fixture](../tests/m9/signals.ex) · [Typed reason fixture](../tests/m9/reasons.ex)

Typed local ETS tables are available in actor builds. The current adapters cover named and unnamed tables, owner cleanup, access rights, set and bag variants, key operations, and a subset of match specifications. Ordered sets use numeric key equivalence and term order. Select projections need a native result layout inferred from the compiled program. The Registry startup and general match-spec surface remain open. [ETS fixture](../tests/stdlib/native/ets_tables.ex)

`Process.info/2` and `:erlang.process_info/2` support single-item queries for registered names, trap-exit flags, links, monitoring processes, and message queue length. `Process.list/0` and `Process.registered/0` report the live processes and names in the local actor runtime. Tests check names and membership before and after process exit, duplicate monitors, and queue length after alias delivery. [Process fixture](../tests/stdlib/native/process_info.ex)

An explicit `RuntimeError` or `ArgumentError` in a spawned function delivers the exception struct and its source trace. An uncaught throw with a sendable payload delivers `{{:nocatch, payload}, frames}`. The trace retains up to eight frames, matching the default Elixir limit, and coalesces consecutive occurrences of the same call site. Tail positions leave the caller out. The fixture compares monitor and trapped link notifications with Elixir, including the module, function, arity, file, line, and exception metadata. It also checks sibling progress plus rescue, catch, and cleanup in the parent. [Actor failure fixture](../tests/m9/failures.ex)

A named source function whose clauses all fail reports `{:function_clause, frames}` when its original arguments are sendable. The first frame holds the typed argument list and the function's source location. Later frames retain numeric arities. The monitor fixture checks a direct failure, propagation through a non-tail caller, and successful literal and guarded clauses. [Function-clause fixture](../tests/m9/function-clause.ex)

An invalid receive timeout can deliver `{:timeout_value, frames}` when the source location is known for a direct named receive. For a single literal atom arm with a non-tail `IO.puts/1` followed by an atom return, the compiler recognizes the pinned OTP instruction sequence and uses its call line. The monitor tests cover that frame, a non-tail caller, and a queued message that matches before the timeout is validated. Other call-containing receive arms retain the generic actor reason unless the frame location can be verified. [Receive timeout fixture](../tests/m9/receive-timeout.ex)

An actor that calls `length/1` on an improper list or a non-list value can deliver `{:badarg, frames}` with the original sendable argument in the `:erlang.length/1` frame. The monitor check compares successful proper lists, both invalid inputs, BIF error metadata, and the direct and non-tail source frames with pinned Elixir. [List length fixture](../tests/m9/list-length.ex)

An actor that calls `tuple_size/1` with a sendable non-tuple argument delivers `{:badarg, frames}`. The first frame holds the original argument and OTP error metadata for `:erlang.tuple_size/1`. The differential tests cover binary and atom arguments, direct and non-tail callers, and valid tuple sizes of zero and two. [Tuple size fixture](../tests/m9/tuple-size.ex)

An actor that calls `elem/2` on a sendable typed union preserves the one-based index and original non-tuple argument in its `:erlang.element/2` frame. Direct and non-tail monitor fixtures compare binary and atom failures with pinned Elixir. The compiler still reports an out-of-bounds literal index for a known short tuple. [Tuple element fixture](../tests/m9/tuple-element.ex)

A runtime integer index in `elem/2` selects from the fields of a finite fixed-tuple layout. The tuple expression and index evaluate once in source order. Out-of-bounds and non-tuple errors preserve the pinned argument messages and raw `:badarg` reason. Actor monitors retain the original sendable operand and the full one-based index, including arbitrary-precision values. [Runtime index fixture](../tests/m9/runtime-tuple-element.ex)

An actor that calls `Atom.to_string/1` with a sendable non-atom delivers `{:badarg, frames}`. The first frame retains the original value and OTP error metadata for `:erlang.atom_to_binary/1`. The fixture compares successful Unicode conversion, binary and tuple failures, and direct and non-tail callers with pinned Elixir. [Atom conversion fixture](../tests/m9/atom-binary.ex)

`bit_size/1` and `byte_size/1` preserve the original non-bitstring alternative from a sendable typed union in the monitor's Erlang BIF frame. The tests also compare both results for a UTF-8 binary and a three-bit value, which measures three bits or one byte. [Bitstring size fixture](../tests/m9/bit-size.ex)

With integer bounds and a known binary or a finite sendable union that includes a binary, monitored failures in `binary_part/3` and `:erlang.binary_part/2` deliver `{:badarg, frames}`. The Erlang BIF frame retains the original arguments and OTP error metadata, including nonbinary alternatives, the bounds tuple for the two-argument form, and bounds beyond the native integer width. Pinned OTP reports a negative position or excessive length in the two-argument form as an out-of-range second argument. A position past the binary's end yields the generic `ArgumentError` message. For both forms, a nonbinary input with a negative position reports both errors in argument order. The tests also compare forward and backward slices and direct and non-tail callers. [Three-argument fixture](../tests/m9/binary-part.ex) · [Two-argument fixture](../tests/m9/binary-part-pair.ex) · [Union fixture](../tests/m9/binary-part-union.ex)

Two closures defined on the same line can retain distinct BEAM frame names when the pinned bytecode matches their different nested local calls. The differential fixture checks both generated names and arities when the same exception message propagates through either non-tail caller. [Local call frame fixture](../tests/m9/local-call-frames.ex)

Same-line closures with identical bodies retain separate names when a one-argument function returns them from distinct literal atom or integer arms of a `case` that compiles to a selection table. The frontend matches each source arm to a bytecode selection of the same value and type and checks that the branch returns its own closure. The differential fixtures cover both returned names with the same failure message. [Atom branch fixture](../tests/m9/branch-closure.ex) · [Integer branch fixture](../tests/m9/integer-branch-closure.ex)

The frontend also recognizes the pinned two-arm test chain for one atom and one integer. The fixture uses `:"23"` and `23` in both source orders and verifies that each value retains its own closure name even when OTP emits the atom test first. [Mixed branch fixture](../tests/m9/mixed-branch-closure.ex)

Two literal binary arms can retain distinct closure names when the bytecode selects a 16-bit prefix and verifies the full literal suffix and length. For remaining ambiguities, the frontend can mark expanded source sites and recover their pinned Core function IDs. It compares the replay's executable chunks with the original bytecode and requires a unique surviving function-table target of the correct arity. The tests include shared-prefix cases, reversed order, and a captured macro whose expanded branches share the invocation line. Unproved sites retain their fallback names. [Binary branch fixture](../tests/m9/binary-branch-closure.ex)

Macro-expanded `with` forms on the same line can retain distinct helper names in monitor reasons. The frontend verifies a unique correspondence between single unguarded `else` clauses and pinned BEAM helpers that test a literal atom or one captured pin and return a literal atom. When two clauses have the same recognized signature, the monitor falls back to `:error`. [With helper frame fixture](../tests/m9/with-frame-identity.ex)

| Event | Receiver traps exits | Receiver does not trap exits |
| --- | --- | --- |
| Death of an actively linked process with reason `:normal` | Queues `:normal` | Continues |
| Death of an actively linked process with any other reason | Queues the original reason, including `:kill` | Terminates with the original reason |
| Explicit `Process.exit(pid, :normal)` from another process | Queues `:normal` | Continues |
| Explicit `Process.exit(self(), :normal)` | Queues `:normal` | Terminates with `:normal` |
| Explicit `Process.exit(pid, :kill)` | Terminates with `:killed` | Terminates with `:killed` |
| Explicit exit with another reason | Queues the original reason | Terminates with the original reason |
| Attempt to link an absent PID | Queues `:noproc` | Raises an `ErlangError` with reason `:noproc` |
| Unlink wins the registry race against peer exit | Continues without a signal from that link | Continues without a signal from that link |

The registry lock orders link changes, process exit, and signal posting. If peer exit wins the race and converts the signal to a message, unlinking leaves that message queued. A fatal signal wakes a suspended actor and takes effect at the next poll of its task. A task that keeps running without yielding can defer termination. A monitor receives one terminal notification after the process releases its name. Supported source exceptions and throws preserve their typed reasons as described above. Other runtime failures use the coarse `:error` reason. [Erlang process reference](https://www.erlang.org/doc/system/ref_man_processes.html#receiving-exit-signals) · [Elixir process tests](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/test/elixir/process_test.exs#L122-L147)

An unwinding Rust panic in an actor stops that actor with reason `:exnative_panic`. The runtime logs its PID and conceals the panic payload. The release check exercises a panic after suspension, panics while dropping the future and its result, and a panicking custom payload. It verifies terminal monitor messages and progress in an unaffected sibling with one and two workers. When the root exits, the runtime requests cooperative shutdown so that suspended actors clean up under the panic boundary. Cleanup panics are logged by PID and retain the pending exit reason. After one second the runtime requests Tokio cancellation of the remaining tasks. Standard and `--fast` actor builds use panic unwinding. The `--small` profile aborts on Rust panics. [Release panic isolation test](../tests/m8/release-panic.rs)

A native memory fault can terminate the whole executable in every profile. The Linux release check starts a sibling, then a monitored actor reads a `PROT_NONE` page through C FFI. With one and two workers, an independent parent verifies termination by `SIGSEGV` through `waitpid`. The output ends before any monitor notification or sibling recovery. The probe disables dumpability before the access. [Protected-page actor test](../tests/m8/fault.ex) · [Signal check](../tests/m8/expect-segv.c)

The host check builds the public actor lifecycle example with `exn build` and verifies the executable has no Nix store references. It mounts only that executable in an empty filesystem root and matches the request, reply, and shutdown output from pinned Elixir. The worker configuration check observes Linux thread counts at each precedence level and verifies that a run-only override reuses the same application binary and preserves arguments after `--`. [Host deployment check](../tests/m1/host.sh)

A strict boolean failure retains its original typed term and operator. Rescue binds `%BadBooleanError{term: term, operator: operator}` with Elixir's field order for default inspection. Actors report `{{:badbool, operator, term}, stack}` to monitors when the error term is sendable. The differential fixture compares both operators, successful boolean operands, the original tuple with a UTF-8 value, and the named failure frame. [Strict boolean fixture](../tests/m9/bad-boolean.ex)

Ordinary named actor frames use the filename recorded by the compiler. The monitor test loads one compiled BEAM and native artifact from two working directories. It checks a relative filename for a source inside the build directory and an absolute filename for a source outside it. [Actor monitor checks](../tests/m9/check.sh)

A missing key in `%{map | key => value}` retains the original typed key. A rescue binds `%KeyError{key: key, term: nil, message: nil}` and `Exception.message/1` produces the pinned message. Monitors receive `{{:badkey, key}, frames}` with the map-update source frame. The tests cover binary and tuple keys and successful updates. [Map-key error fixture](../tests/m9/map-key.ex)

Calling a non-function alternative of a typed value retains the original term. Rescue binds `%BadFunctionError{term: term}`, raw catches receive `{:badfun, term}`, and actor monitors receive that reason with the source stack when the term is sendable. The fixture compares cleanup, the error message, a non-tail caller, and the valid call. [Bad function fixture](../tests/m9/bad-function.ex)

A non-map argument to `Kernel.is_map_key/2`, `Map.has_key?/2`, or `:erlang.is_map_key/2` delivers `{{:badmap, term}, frames}` when the key and invalid term are sendable. The first frame contains the original arguments in Erlang order and the pinned OTP error metadata. The following frames record the source call and any non-tail callers. The fixture matches the full shape with a tuple key and a tuple containing UTF-8 text. [Bad map argument fixture](../tests/m9/map-key-argument.ex)

The pinned `Map.update/4` failure also preserves its original argument list in the first actor stack frame. The test matches the invalid map term, key, default, and external capture in that frame, then compares its source file and line with pinned Elixir. [Map update frame fixture](../tests/m9/map-update-frames.ex)

A `cond` whose conditions are all falsy raises `CondClauseError`. Native rescues bind the empty exception struct and actor monitors receive `{:cond_clause, frames}`. The origin is the final condition's source line. The fixture also checks a non-tail caller frame and successful clauses. [Cond clause fixture](../tests/m9/cond-clause.ex)

Two anonymous functions with the same line and arity can be distinguished when their bodies raise different literal messages and the pinned bytecode has the matching terminal sequence. The source and bytecode must each identify one function for the message at that location. The differential fixture checks both monitored reasons and names. For direct functions, the frontend can also distinguish closures that capture different parameters. It follows register moves and closure construction in straight-line pinned bytecode. The test uses both distinct and identical argument values. When a source function directly returns a tuple of anonymous functions, the frontend can read each position from the pinned bytecode registers used to construct the returned tuple. Three closures with identical source bodies and captures retain distinct names in monitor notifications. Same-line bodies without unique evidence still need additional origin information. [Failure fixture](../tests/m9/failures.ex)

Straight-line assignments and aliases preserve the identities of anonymous
functions returned in a tuple. The frontend pairs each source variable with
its lifted function and matches the tuple positions against the pinned BEAM
registers. The monitor probe returns three same-line closures in a different
order from their assignments. It compares each function name and line with
pinned Elixir for both ASCII and UTF-8 arguments. [Tuple closure fixture](../tests/m9/tuple-frames.ex)

## Supervisor trees

`Supervisor.start_link/2` supports literal child specification maps with atom IDs and reached public start functions. Start arguments are evaluated once in the caller and reused to create each fresh child. The adapter accepts `:one_for_one`, `:one_for_all`, and `:rest_for_one`, with literal `:max_restarts` and `:max_seconds` options. A child can use `:permanent`, `:transient`, or `:temporary` restart policy and a shutdown timeout, `:infinity`, or `:brutal_kill`. Duplicate IDs are diagnosed before startup. A start function that returns `{:error, reason}` triggers reverse-order rollback during startup. [Supervision fixture](../tests/m10/strategies.ex)

The runtime counts each restart attempt before starting the affected group. It discards attempts strictly older than the window in monotonic seconds. A shutdown deadline escalates to `:kill` through the cooperative actor runtime. The tests compare nested escalation, startup rollback, restart order, both shutdown mechanisms, and a service that handles requests before and after a monitored failure. Native processes that never yield may delay cancellation. [OTP supervisor implementation](https://github.com/erlang/otp/blob/OTP-28.5.0.8/lib/stdlib/src/supervisor.erl)

### GenServer

The actor target supports literal callback modules with `GenServer.start/2,3` and `start_link/2,3`. Startup waits for `init/1` and supports an optional local atom name. An existing registration wins before the competing initializer runs. The supervisor can start a GenServer through a literal child specification. [Startup differential fixture](../tests/project/gen-server/startup.ex)

`GenServer.call/2,3`, `cast/2`, and `reply/2` share the actor mailbox with ordinary messages. Calls select the first reply or terminal monitor result. A timeout removes the call monitor and discards a later reply. A supported explicit server exit preserves the reason and the public `GenServer.call` arguments in the caller's exit. Callbacks run serially and can change the typed state, schedule an immediate continuation, or specify an idle timeout. A message already queued wins over an idle timeout of zero. [Deferred reply fixture](../tests/project/gen-server/deferred.ex) · [Callback actions fixture](../tests/project/gen-server/actions.ex)

`GenServer.stop/1,2,3`, callback stop results, and a trapped exit from the linked parent run the registered `terminate/2` callback. A public stop observes the finished process. A callback can return a final reply after termination. The native crash report includes the server name, exit reason, last message and state. The differential compares those fields from the pinned Logger output. [Termination fixture](../tests/project/gen-server/termination.ex) · [Crash report fixture](../tests/project/gen-server/crash-report.ex)

GenServer callbacks share Tokio's cooperative actor scheduling. A callback that runs native code without yielding can occupy a worker and delay timeout or cancellation handling. The unwinding-panic and process-wide fault behavior described above also applies inside callbacks. In a supervised Mix application, the native fixture holds a replacement in `init/1` while its sibling answers a request, then releases the replacement and verifies fresh process state. The same source runs on pinned BEAM. [Supervised application differential](../tests/project/supervised-otp.sh)

## Mix application environment

In a Mix project, `Application.get_env/2,3`, `Application.fetch_env/2`, `Application.fetch_env!/2`, and `Application.put_env/3` work with literal application and key atoms for applications in the project. Each key starts with the value from the project's configuration, or else the application's `.app` default, matching what a release loads. A stored value can have a different type from the configured one; the key then holds either. `Application.load/1` reports `{:error, {:already_loaded, app}}` because a native program starts with its applications loaded, as `mix run` does. `fetch_env!/2` raises Elixir's `ArgumentError` for a key that has no value. Native programs run on one thread and keep the environment there; actor builds share it across workers behind a lock. Computed application or key arguments and applications outside the project are rejected with a diagnostic rather than reading incomplete configuration.

A project's `config/runtime.exs` runs before the entry on both targets. The frontend compiles the script into a module that imports `Config` under the build's environment and target. Each `config` call deep-merges into a typed accumulator for its key. The module then merges the accumulated keys into the shared application environment. It evaluates values for external applications and applies values for applications in the project. Supported scripts name the application and keys literally and discard the result of each `config` call. A script that returns configuration as a value raises during startup. The project checks compare environment variables, `config_env/0`, deep merges and module keys with `mix run`. The actor check also reads the resulting environment from a newly spawned child. [Application environment checks](../tests/project/environment.sh)

### Application startup

Actor builds accept `Application.ensure_all_started/1,2` for a literal project application and literal restart mode. The default is `:temporary`. The compiler reads Mix-generated `.app` files, orders dependencies before their dependents, and calls each `start/2` with `:normal` and the argument from `:mod`. An already running root keeps its original restart mode. The returned list contains the applications started by the call.

A temporary root can exit for any reason and a transient root can exit with `:normal` while the rest of the executable continues. A later `ensure_all_started` starts a fresh root. A permanent root's exit is fatal, as is a transient root's exit with any other reason, including `:shutdown`. For startup failures, a transient callback that calls `exit(:normal)` returns an `{:EXIT, :normal}` failure to the caller. A transient callback that returns `{:error, :normal}` produces a fatal startup failure. A permanent application's startup failure is fatal. A recoverable failure includes the application, reason, callback and arguments. Explicit rollback stops this call's roots in reverse order, preserves earlier starts, and does not apply the roots' spontaneous-exit policy. The differentials compare root exits, startup outcomes, and rollback with pinned BEAM using one and two native workers. [Startup and rollback check](../tests/project/application-startup.sh) · [Mode differential](../tests/project/application-modes.sh) · [Pinned OTP application controller](https://github.com/erlang/otp/blob/OTP-28.5.0.8/lib/kernel/src/application_controller.erl)

Erlang modules in a Mix project or its dependencies are translated for native compilation, though much of OTP does not compile natively yet. The native oracle builds the translation corpus's OTP and fixture functions natively and compares their output with BEAM: 62 of 157 compile and match, and the diagnostics that stop the rest are listed in [the coverage notes](plan_context/erlang-native-coverage.md). The frontend lowers each module to Core Erlang with the pinned OTP compiler and translates it into the definition format of Elixir debug information, so reachability, pruning, and type inference treat Erlang functions like Elixir ones. Records, comprehensions, maps, binaries, `try`, `receive`, and closures translate. `erlang:setelement/3` with a literal index updates a tuple of one fixed layout, which covers record updates, and `erlang:element/2` reads a field as `Kernel.elem/2` does, counting from one. `erlang:error/1` raises `ErlangError` with the inspected reason when the reason is statically none of those Elixir converts into another exception, and a `try` can catch it as the original term. A match such as `{ok, V} = X` raises `MatchError`, as Elixir reports it.

`raise Module, key: value` and `Module.exception/1` with a literal keyword list build the struct directly when `Module.exception/1` is the one `defexception` defines and the keys are distinct fields that include every enforced key. `Kernel.struct!/2` with a literal module and keyword list does the same. In a native program, an exception struct passed to `erlang:error/1` is reported as Elixir's top-level report shows it: `KeyError` through the native KeyError formatting, and other exceptions with their module's `message/1`, compiled natively and called when the error is reported, as `Exception.message/1` does. That report applies `Exception.blame/3`, so a missing atom key in an atom-keyed map or a keyword list gets the `Did you mean:` suggestions of `KeyError.blame/2`, for dot access as well as raised structs. A rescued exception's message has none, as in Elixir. Elixir keeps the five most similar keys, taking ties in the map's iteration order, which is unspecified and differs between BEAM and native programs, so a tie at the fifth suggestion can pick a different key. A `rescue` clause catches these exceptions by class, with or without a list of classes, and binds the struct as it was raised; `Exception.message/1` on it calls the module's `message/1` when that returns a binary without raising, as `defexception`'s does. Actor builds raise these structs too: a process that does not rescue one exits with `{exception, stacktrace}`, which a monitor can match field by field. There the message is computed when the struct is raised, because functions need the running process, so the module's `message/1` must provably return a binary without raising, as `defexception`'s does, and the struct must be a layout that can cross between processes. Raising an exception struct is rejected for modules other than `KeyError` that define `blame/2`, for a map that may be an exception without a known module, under `catch :error` clauses that could catch it, and under a rescue binding of a class that the protected code also raises natively, such as a `KeyError` from both `Keyword.fetch!/2` and map dot access. Error messages show keyword lists in keyword form, as `inspect` does, including lists whose keys may also be other terms.

`catch Expr` needs a stacktrace value for errors and is rejected with a diagnostic. `erlang:error(badarg)` and `erlang:error(badarg, Args)` raise the argument error Elixir reports as `** (ArgumentError) argument error`, which a `catch` sees as `:badarg` and a process exits with as `{badarg, Stacktrace}`. Other `erlang:error/2` reasons are `erlang:error/1`'s when the argument list has no effects, since it only names the arguments of the top stack frame. `erlang:error/1` reasons that may be another one Elixir converts, such as `{badkey, Key}`, are rejected, as are NIF stubs, which have no native implementation yet. `node/0` returns `:nonode@nohost` and `node/1` accepts a local PID or reference, because native programs are not distributed. When the argument types prove a clause's guards, such as Erlang's `when is_atom(M), is_list(A)`, later clauses are unreachable and not compiled. The translator rebuilds `receive` from Core Erlang's message primitives, including a single clause that takes any message and a clause whose value goes unused, and translates rethrows with `erlang:raise/3`. A module that fails to translate is reported when the program reaches it.

In a Mix project, calls into the Elixir standard library or OTP that no native adapter implements compile from the library's own definitions. The frontend asks the compiler which reached calls its adapters cover, loads the modules behind the others from the pinned Elixir and OTP, translating Erlang ones, and repeats until the program needs no new module. Adapters keep precedence, library specifications are not treated as contracts, and preloaded BIF modules and protocols stay external. A failure inside library code is reported at the project call that entered it, with the full call path. The fixture compiles `Integer.digits/1`, `Integer.undigits/1`, `:lists.seq/2`, and `:lists.foldl/3` this way and compares the output with `mix run`. Single-file programs keep the adapter-only behavior.

ExNative's own `lists` (`frontend/stdlib/erlang/lists.ex`) defines the built-in functions `keymember/3`, `keyfind/3`, `keysearch/3`, `member/2`, and `reverse/2` with the rest of the module, so `Keyword.put/3` and similar standard library functions compile without OTP's code. Each reproduces the BIF for invalid input too: it raises `badarg`, which a `catch` sees as the atom, and Elixir's report names the same arguments, such as `* 3rd argument: not a proper list`. The standard library differential compares them with the BIFs, including improper lists, positions out of range, and integer keys compared with floats.

`System.get_env/1,2`, `System.fetch_env/1`, and `:os.getenv/1` read the process environment natively. A name with NUL or `=` characters or an invalid code point raises the same `ArgumentError` as BEAM, and a value that is not valid UTF-8 decodes byte by byte, as BEAM's file name decoding does. The System functions have adapters instead of compiling from their definitions, because those match `false` from `:os.getenv/1` and then use the remaining value as a charlist, a narrowing the native type system cannot express without singleton atom types. The project check sets UTF-8 and non-UTF-8 variables and compares the output and an invalid-name error report with `mix run`.

`:erlang.float_to_binary/1` and `:erlang.float_to_list/1` format a float natively as BEAM does: 20 digits after the point in scientific notation, rounded from the float's exact binary value, with a signed exponent of at least two digits, so `:lists.concat/1` of a float builds natively. `tests/stdlib/native/float_scientific.ex` compares zeros, extremes, subnormals, powers of two across the exponent range, and 240 values of two multiplicative sequences with BEAM.

`Module.__info__(:functions)` and `Module.__info__(:macros)` for a literal Elixir module are constants of the build, folded at compile time to the list that the module the program uses returns: the program's own modules, Elixir's modules, or ExNative's own standard library module where one replaces Elixir's. Ours leave out functions that Elixir's documentation hides (for example `Config.__eval__!/2,3`), so for those modules the list differs from BEAM's by exactly those functions. Other keys, and Erlang modules, which have no `__info__/1`, are not folded. `tests/stdlib/native/module_info.ex` compares Map, Keyword, and a program module with BEAM.

`:maps.to_list/1`, `keys/1`, `values/1`, `remove/2`, `take/2`, `merge/2`, `from_keys/2`, and `intersect/2` compile natively for maps of any layout and unions of layouts, so `Map.keys/1`, `values/1`, `to_list/1`, `merge/2`, `intersect/2`, and `from_keys/2`, which Elixir's compiler inlines to them, and every function of ExNative's own Map but `from_struct/1` build natively. Listed entries follow the map's own order, which is unspecified, as on BEAM. Removal keeps the order of the remaining entries and takes time linear in the map's size. `tests/stdlib/native/map.ex` compares each Map function with BEAM.

A native build rejects a call whose adapter needs the actor runtime, such as `Process.whereis/1`, with `EXN-TARGET` and the target to use, even when ExNative's own Process defines the function: native programs have no actor runtime to emit against.

List subtraction (`--/2`, `:erlang.--/2`, and so `:lists.subtract/2`) compiles natively for typed proper lists: each element of the right list removes the first exactly equal element of the left, as on BEAM, so duplicates are removed in order and `1.0` does not remove `1`. It runs in time proportional to the product of the lengths, where BEAM switches to a tree for long right lists. `tests/stdlib/native/list_subtract.ex` compares integers, floats, charlists, keyword lists, binaries, mixed, nested, tuple, and map elements, and 2,000-element lists with BEAM.

`:erlang.monotonic_time/0,1`, `:erlang.system_time/0,1`, and `:erlang.convert_time_unit/3` have native adapters, so `:timer.tc/1-3` with a function and Telemetry's span measurements compile. The native time unit is the nanosecond, as on BEAM under Linux. Monotonic time counts from the program's first reading. Use differences between readings because the origin is unspecified. Conversions round down as BEAM does, and a conversion to a finer unit, or one whose unit is known only at run time, produces integers of any size. A unit is an atom (`:second`, `:millisecond`, `:microsecond`, `:nanosecond`, `:native`, `:perf_counter`, or the deprecated plural forms) or a positive integer of parts per second. An invalid unit raises the same `ArgumentError` as BEAM, listing every invalid argument. `tests/stdlib/native/time.ex` compares conversions, extremes, invalid units, and clock behavior with BEAM.

`Kernel.apply/3` and `:erlang.apply/3` compile calls whose module and function can be resolved at build time. Runtime argument lists select among the compiled arities. The same path supports `:timer.tc/4` with a statically known module and function. Unresolved targets produce `EXN-TYPE-UNRESOLVED`. [Static application fixture](../tests/stdlib/native/static_apply.ex)

`System.endianness/0` reports target byte order and `System.otp_release/0` reports the pinned OTP compatibility release. `System.schedulers/0` and `System.schedulers_online/0` expose the declared scheduler total and active workers for actor builds. `Regex.version/0` returns the linked PCRE2 version and target byte order. [System and Regex fixture](../tests/stdlib/native/system_information.ex)

In native programs, a `receive` without clauses only waits, because sending, spawning, and timers need the actor target and nothing can reach the mailbox. So `Process.sleep/1` and `:timer.sleep/1` compile from their definitions, and an invalid timeout raises `ErlangError` with `:timeout_value`, as on BEAM. A `receive` with clauses still needs the actor target.

The native and actor targets support `Process.put/2`, `Process.get/1,2`, `Process.delete/1`, and Erlang's `put/2`, `get/1,2`, and `erase/1` with literal atom, integer, binary, and tuple keys. A key's cell has a typed layout that can hold different values observed at its stores. Every actor gets fresh cells when it starts, and the native target has one dictionary. Elixir's wrappers use their default for a stored `:undefined`, while Erlang's operations preserve the Erlang sentinel. The default expression is evaluated before the lookup. Computed keys and whole-dictionary operations such as `get/0` produce a diagnostic. The differential fixture uses the same key in the root and two children across receive boundaries. [Actor process dictionary fixture](../tests/m9/process-dictionary.ex)

A case whose subject can only produce known atoms, such as a dictionary or environment read that reports a missing value as `nil` or `:os.getenv/1` returning `false`, removes the atom alternative from later clauses once earlier clauses have matched those atoms, so `value || default` and `false -> default; value -> ...` narrow as on BEAM.

A call through a module variable, such as `mod.run(x)` or Erlang's `M:run(X)`, resolves statically when the module is a literal where the function is called. The frontend marks each parameter that a function calls as a module, directly or by passing it on to such a parameter of another function, and the compiler specializes the function for each literal module passed there. This covers `Kernel.struct!/2` as `defexception` uses it and module-parameter dispatch generally. A receiver computed at run time still needs a direct module call. The project check compares Elixir and Erlang dispatch through module parameters with `mix run`.

Recursive functions whose base clause returns an appended or reversed accumulator, such as `rest ++ :lists.reverse(acc)` in `Keyword.merge/3`, infer their return type from the accumulator, so `Keyword.merge/2,3` and Elixir's `Config` deep merge compile from their definitions. The project check compares native and `mix run` output for an Erlang path dependency, including the error reports for a failed match, an `if` without a true branch, and a missing function clause. A separate check translates ten OTP modules and two fixtures, compiles them as Elixir, and compares 1,658 calls with the originals. [Erlang dependency fixture](../tests/project/erlangdep) · [Translation oracle](../tests/erlang)

## Independently implemented Elixir library modules

ExNative covers 88 documented entries from pinned Elixir 1.20.5 across five modules. The executable comparisons call each documented arity directly, including default arities and the documented Version struct constructor.

| Module | Entries | Coverage |
| --- | ---: | --- |
| `Base` | 40 | Base16, Base32, and Base64 families, including URL and hex variants, padding, case, ignored whitespace, and decoding errors. |
| `Range` | 7 | Signed steps, shifts, splits, traversal, and arithmetic disjointness for wide integers. Fixtures include empty ranges, negative-step singletons, and unaligned endpoints. |
| `MapSet` | 18 | Set operations use ExNative's native map storage and preserve exact term identity. Comparisons of unordered results check membership. |
| `Version` | 10 | Semantic versions and requirements, pre-release comparison, errors, String.Chars, and native inspection with limits, width, and colors. A Mix project checks protocol and exception discovery. |
| `OptionParser` | 13 | Typed flags, grouped and Unicode aliases, shell splitting, argv formatting from lists, maps, and Streams, atom handling, and parse and protocol errors. |

The pinned upstream named suites contribute 333 tests. The source differential compares the independent implementations on pinned BEAM and detects a deliberate mutation in each owned module. The native differential compares program output and deprecation warning text. Native deprecation diagnostics contain the warning line. The reachability gate rejects any original definition, original macro expansion, unmeasured macro function, or reached Erlang library definition. Both native modes passed these checks and all 244 previous collection arities in r489-f0a19b3. [Native fixtures](../tests/stdlib/native/) · [Source comparisons](../tests/stdlib/calls/)

## BEAM interoperability

A BEAM supervisor can run a native executable built with `ExNative.ETF.serve_int64/1`. The worker reads requests of the form `{:request, integer, opaque}` and replies with `{:reply, integer, opaque}`. Both integers fit in a signed 64-bit value. The handler receives the request integer and returns the result. The worker passes through the encoded opaque value byte for byte. Standard input and output carry uncompressed standalone ETF with a four-byte big-endian length and a 16 MiB frame limit. [Erlang External Term Format](https://www.erlang.org/docs/28/apps/erts/erl_ext_dist.html)

The BEAM test uses a supervised port, verifies multiple requests, and forces a worker restart with an out-of-range integer. The originating BEAM decodes the returned PID and functions from nested fields, invokes the functions, and sends to the PID. The test also verifies exact encoded bytes and checks malformed frames and output range errors. [BEAM peer](../tests/etf/peer.exs)

Build the example with `exn build examples/etf-worker.ex --entry ExNativeEtfWorker.main/0 --native --release --out ./etf-worker`. Run the peer with `nix develop --command elixir tests/etf/peer.exs "$PWD/etf-worker"`. [Worker example](../examples/etf-worker.ex)

`ExNative.ETF.serve_binary/1` uses the same framing for `{:request, binary, opaque}` and `{:reply, binary, opaque}`. The handler receives arbitrary bytes and returns a binary. The BEAM test exchanges empty binaries and all 256 byte values, then calls an opaque closure returned with the reply. The wire tests check exact preservation of opaque bytes, byte-aligned bit-binary input, and rejection of nonbinary payloads. [Binary worker example](../examples/etf-binary-worker.ex)

`ExNative.ETF.serve_integer/1` passes arbitrary-precision integers to and from the handler within the frame limit. The tests cross both signed 64-bit limits and the 255-byte boundary between ETF's two bignum encodings. They compare exact wire bytes, preserve an opaque PID, reference, and function, and execute the returned function on BEAM. [Integer worker example](../examples/etf-integer-worker.ex)

`ExNative.ETF.serve_atom/2` takes a literal list of accepted atoms and a handler that returns an atom. The worker accepts ETF's UTF-8 and legacy Latin-1 atom encodings and sends UTF-8 replies. Inbound names resolve to the compile-time atom list. The wire tests exercise empty and non-ASCII names, malformed UTF-8, and undeclared atoms. The BEAM test invokes an opaque closure received alongside a transformed atom. [Atom worker example](../examples/etf-atom-worker.ex)

`ExNative.ETF.serve_term/2` takes a literal request schema and a handler. Schemas can use `:int64`, `:integer`, `:binary`, `{:atom, names}`, `{:tuple, fields}`, `{:list, element}`, and `{:map, key, value}`. Map keys require an exact native key layout. The handler can return a separately inferred layout composed of integers, binaries, atoms, tuples, proper lists, and maps. Independently encoded test frames cover malformed arities, improper lists, and duplicate map keys. The BEAM peer sends nested values with a bignum, a compact byte list, binary map keys, and a closure passed through in the opaque field. [Structured worker example](../examples/etf-term-worker.ex)

The job runner is a BEAM GenServer that owns a packet-4 Port. It correlates replies with opaque BEAM references and exits when its native worker fails. Its OTP supervisor starts a fresh server and port. The check queues four jobs before accepting replies, checks the result for each request, forces a native exit with an out-of-range integer, and verifies a successful job on the replacement. The prime-counting example also measures direct BEAM execution of the same function and native execution through the supervised port. [Job runner](../examples/job-runner.ex) · [Restart check](../tests/etf/job-runner.exs) · [Benchmark and measurements](../benchmarks/README.md#supervised-prime-job)

## C interoperability

`ExNative.FFI.call/2` imports a literal C function prototype and emits a direct call to a linked symbol. It supports signed and unsigned 32-bit and 64-bit integers, C `float` and `double`, and `void` returns. The compiler checks Elixir argument types and C integer ranges. A `void` result becomes `nil`. Each reachable symbol has one prototype, which must match the linked C definition. [Scalar fixture](../tests/ffi/scalars.ex)

Run `exn run examples/ffi-abs.ex --entry ExNativeCAbs.main/0 --native --release` to call musl's `abs`. Pass `--link-static FILE` to `exn build` or `exn run` to link an additional static archive. Nix stages the archive as a build input. The tests compare the executable with a separately compiled musl program and check argument overflow, conflicting prototypes, and omission of unreachable symbols. [C example](../examples/ffi-abs.ex) · [Musl fixture](../tests/ffi/scalars.c)

A `const uint8_t *` followed by `size_t` takes one Elixir binary in the argument list. The compiler supplies the pointer and the binary's byte length for that call. C code may read those bytes during the call. It must release all references to the buffer before returning. The musl fixture checks embedded NUL, empty input, all byte values, and a slice beginning at an unaligned bit position. [Borrowed-buffer fixture](../tests/ffi/scalars.ex)

The packaged Rust example calls a `no_std` Cargo crate through a static C ABI archive. The Rust function borrows the binary for the call and owns its scratch histogram. It returns `UINT64_MAX` for lengths above 65,536. The check exercises the largest accepted buffer, oversize failure, embedded NUL and repeated calls, and verifies the original bytes afterward. The build audits the object's unresolved symbols before linking it into the native executable. A std-bearing Rust `staticlib` duplicated runtime symbols in this fat-LTO configuration. A std-using object by itself also failed to resolve allocator and panic symbols. [Rust crate](../examples/rust-crate) · [Rust linkage reference](https://doc.rust-lang.org/reference/linkage.html)

Existing BEAM NIFs require the BEAM VM ABI. The qualification compiles a NIF with the pinned OTP headers and runs it in BEAM, including an exception produced by `enif_make_badarg`. Its shared object exports `nif_init` and imports the `enif_*` functions from BEAM. ExNative emits a source diagnostic for a reached `erlang.load_nif/2`. A library shared across the two hosts can expose a plain C ABI for ExNative and a separate NIF wrapper for BEAM. [NIF probe](../tests/ffi/nif.c) · [Pinned OTP NIF header](https://github.com/erlang/otp/blob/OTP-28.5.0.8/erts/emulator/beam/erl_nif.h)

A literal prototype can include a named C struct definition before the function declaration. A by-value struct takes an Elixir tuple in declaration order. Fixed arrays of 1 through 256 scalar elements are tuple fields. Struct results use the same layout. The compiler rejects conflicting definitions and checks scalar widths inside the tuple before calling C. The independent musl program exercises a mixed integer and floating-point register return and a larger struct containing an array, padding, and a 64-bit integer.

A standalone C array parameter such as `const int32_t values[static 4]` accepts a four-element Elixir tuple. The compiler validates and converts each element, then borrows the array pointer for the duration of the call. The callee may read the temporary array during the call and must release its references before returning.

`ExNative.FFI.with_handle/4` takes an acquisition prototype, an argument list, a release prototype, and a unary Elixir callback. The native target accepts an acquisition returning `struct Tag *` and a release function returning `void` with the same pointer type. A successful acquisition releases the resource on ordinary return, an Elixir raise, a throw, or an exit. A null result raises `RuntimeError` before the callback runs. The callback can borrow the handle in declared C calls. The compiler rejects a handle that escapes in the callback result, a throw or exit payload, or a direct call to the declared release function. The C implementation must honor the declared lifetime. [Struct, array, and handle fixtures](../tests/ffi/scalars.ex) [LuaJIT FFI API](https://luajit.org/ext_ffi_api.html) · [Foreign-call policy](ExNative-SPEC.md#88-standard-library-and-foreign-call-policy)

## Outside the version-1 subset

The [specification](ExNative-SPEC.md#24-explicit-non-goals-for-version-1) excludes complete Elixir, Erlang, Mix, and OTP compatibility, BEAM execution, distributed Erlang, remote PIDs, code loading and upgrades, transparent NIFs, ports, general ETS and process dictionary compatibility, arbitrary Erlang modules or runtime evaluation, universal terms or package translation, automatic preemption, private heaps, alternate backends, and a stable cross-platform C ABI. Reached exclusions will need explicit diagnostics as the relevant compiler surfaces arrive.

Literal C prototypes may declare one synchronous callback in `ExNative.FFI.call/2`. The pointer takes `void *` as its first argument, followed by scalar arguments. A second `void *` parameter immediately after the pointer receives the context from ExNative. The Elixir argument list supplies one closure or capture for this pair, and the C function passes the original context on each call.

Callbacks run on the thread that made the outer C call. The C function finishes every invocation before returning. A call from a different thread or a reentrant invocation of the same context receives a zero value and produces an `ArgumentError` at the outer boundary. An Elixir raise, throw, exit, or failed return conversion is saved until the C function returns. Calls after a saved failure skip the Elixir body. A void callback ignores its Elixir return value.

The independent musl fixture compares multiple invocations with captured values, a context-only void callback, and mixed float and double arguments. It also checks exception and throw propagation, overflow, a joined worker thread, and reentry through a second C function. [Callback fixture](../tests/ffi/callbacks.ex)

`ExNative.FFI.call_shared/3` takes a binary library path, a literal C declaration, and an argument list. Use `exn build --dynamic` or `exn run --dynamic` on linux-amd64 with the release or debug profile. The resulting executable uses `/lib64/ld-linux-x86-64.so.2` and resolves its ABI from the host. NixOS can provide that interpreter through its `nix-ld` system integration. Each loaded library stays live for the process lifetime, with symbol addresses cached per thread.

The shared-library tests resolve the same symbol in two different files, retain state across calls, and pass a C struct by value. The loader also supports scoped callbacks on the native target. The tests check the diagnostic for a missing file, missing symbol, embedded NUL in a path, and the missing `--dynamic` option. The public CLI check passes two paths with spaces through `--`. [Shared library fixture](../tests/ffi/shared.ex)

The release FFI fixture requires `GLIBC_2.34` and `GCC_4.2.0` from the host's `libc.so.6` and `libgcc_s.so.1`, respectively. It passed with Debian 12's glibc 2.36 and GCC support library in an isolated root. The highest version a particular executable requires is available from `readelf --version-info`. Reached operations, build profiles, and the toolchain can affect that requirement. User-supplied shared libraries carry their own ABI requirements.

The deployment check runs the GNU application in an empty filesystem root with the declared ABI libraries and the two FFI test libraries. The fixture's ELF has no RUNPATH, RPATH, or Nix store references. The development build retains a link to the compiled artifact in the Nix store, so deployment from a development build requires copying the executable bytes.

The linux-amd64 SDK contains the frontend, linker, Rust toolchain, vendored crates, and libraries. It builds static native and actor executables and dynamically linked GNU executables without invoking Nix. The SDK host checks build from an installation path with spaces and run without access to the host's Nix store. The GNU check runs the outputs separately on Debian 12 without the SDK. [Static SDK check](../tests/m1/sdk-host.sh) [GNU SDK check](../tests/m1/sdk-gnu-host.sh)

The linux-arm64 SDK builds static AArch64 applications. The isolated
user-mode QEMU check runs the AArch64 compiler, pinned frontend, Cargo, and
Rust. It checks release, small, fast, and a one-worker actor application.
The test invokes AArch64 executables through the emulator. The separate
`nix build .#sdk-linux-arm64-system-check` boots an AArch64 Linux guest
without a Nix store or system compiler. It verifies direct child execution,
Cargo build scripts, and the exact HTTP response from the compiled TCP
application. The `r329-fcf01c` SDK passed the guest check and its archive
passed compression, revision, and Nix reference checks. The `r387-2ac91d`
archive also passed on Apple ARM64 hardware in a Linux guest using Apple's
Virtualization framework. That guest ran the compiler and its child
processes directly on ARM64 and verified native and actor applications
with no Nix store, system compiler, or external network interface.
[Arm64 SDK check](../tests/m1/sdk-arm64-host.sh) · [Hardware guest evidence](release-checklist.md#platform-qualification)

The macOS ARM64 SDK archive includes the relocated pinned frontend, compiler,
Rust, Cargo, PCRE2, and Ryu. Native Darwin checks exercise a moved SDK, a
Unicode macro using OTP crypto, and application builds using the development
linker. The `r349-8bc690` archive also built and ran a native macro program
and an actor program on Apple hardware with system Command Line Tools.
The verifier blocked Nix store and network access during compilation
and execution. [macOS SDK qualification](macos-sdk.md)

## Safe and unsafe runtime alternatives

A few runtime parts exist in a safe and an unsafe implementation, both compiled
into generated programs behind a Cargo feature. `exn build`, `exn run` and
`exn emit-rust` accept `--prefer-safe`, `--prefer-unsafe` or `--prefer-default`
(mutually exclusive), and the `EXN_PREFER` variable takes `safe`, `unsafe` or
`default`. The command line beats the variable, which beats each part's
measured default; `default` at a higher layer restores the defaults. An invalid
value is an error that names its source. Each choice applies to every such part
at once, and the compiler records the measurements beside the code. The
registry is `runtime_alternatives.rs`; a unit test fails when a feature in the
runtime templates has no registry entry or the reverse.

The whole check suite runs twice, once as configured and once with a compiler
that defaults to `--prefer-safe` (the `preferSafe-` checks), with output
compared with BEAM. While the list cell is the only pair, the configured
default equals `--prefer-unsafe`; once pairs have different defaults the
default mix becomes a third configuration. Today the only pair is the list
cell: the pooled cell is the default, and `--prefer-safe` selects the standard
shared pointer. The benchmark harness accepts `--prefer-safe` and
`--prefer-unsafe`.
