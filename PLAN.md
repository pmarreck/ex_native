# PLAN

See [completed work](docs/PLAN_LOG.md) and [the compatibility matrix](docs/compatibility.md).

## Reliability

- [ ] Explain the 90 s timeout of exnative check env-unknown-app in the prefer-safe project check on 2026-11-28, not reproduced in 60 direct runs or a rerun, which happened under heavy IO pressure; the harness now records process states at any deadline (context: docs/plan_context/check-timeouts.md).

## M11

- [ ] Verify the full acceptance matrix on each claimed platform and prepare the release evidence, runnable examples, and license report (on hold at owner request, 2026-11-26).

## Independent implementation

- [ ] Ship no original Elixir or Erlang code, with Elixir's and OTP's test suites and pinned BEAM verifying behavior, standard library first (owner decision 2026-11-27 13:00 EST; context: docs/decisions/0010-independent-implementation.md).
	- [ ] Extend the original-code measure to the Phoenix probe, whose analysis does not finish yet, and to expressions that Elixir's own macros inject, counted by the compiler tracer per enclosing definition, then fail the suite when a total that reached zero rises, and remove the coverage caveat that tests/original-code/measure.sh prints.
	- [ ] Add ExNative's own standard library: a source tree of our own Elixir modules compiled with precedence over library capture, verified against Elixir's and OTP's test suites, replacing captured modules in order of reach and disabling each captured module once replaced.
		- [ ] Owner review: Elixir modules too leave out hidden functions, except those their own macros expand into, so Config omits __eval__!/2,3, which only Config.Reader calls (assumed 2026-11-28 02:30 EST from the Erlang decision; context: docs/plan_context/own-stdlib.md).
		- [x] Add native adapters for erlang:monotonic_time/0,1, system_time/0,1 and convert_time_unit/3, which timer:tc/1-4 and Telemetry's spans in Phoenix call (tc with a module, function and arguments also needs erlang:apply/3): literal and run-time units, BEAM's rounding and errors, integers of any size, in native and actor programs (context: docs/compatibility.md; done 2026-11-28 04:49 EST; commit r440).
		- [x] Process, all 42 functions, with the captured Process no longer loaded; the differential compares results, dictionaries, messages and exits on 278 calls, and no project fixture reaches original library code any more (context: docs/plan_context/own-stdlib.md; done 2026-11-28 03:55 EST; commit r428).
		- [ ] Choose the next modules to replace by what the Phoenix probe reaches once its analysis finishes, and meanwhile by what the native suites and upstream fixtures reach (Enum, Map, String, List).
		- [x] Run OTP's lists_SUITE against our lists on BEAM: all 72 cases that test behavior pass, as against OTP's lists, and a changed copy of ours fails some (context: docs/plan_context/own-stdlib.md; done 2026-11-28 04:48 EST; commit r439).
		- [ ] Run OTP's lists_SUITE natively too, translating the suite as an Erlang module of the program.
		- [ ] Question for the owner: arithmetic whose argument the analysis proves may be nil, such as fn v -> v + 10 end passed to Keyword.get_and_update/3, which calls it with nil only for a missing key, is rejected at compile time (EXN-TYPE); should such operations instead compile to the ArithmeticError BEAM raises at run time, possibly with a warning? One upstream test and one doctest wait on this, and lists:keymap/3 with arithmetic in its function, whose argument is a tuple element of unnarrowed type. Recommendation given 2026-11-28 01:20 EST: compile it to BEAM's run-time ArithmeticError with a warning, and offer an option that makes the warning an error.
		- [ ] Run Enum in single-file programs, through our own Enum, for the 7 held-back Keyword doctests that call Enum.sort/1 or Keyword.new/2 with a range and the Integer tests digits/2 and undigits/2, which call Enum.to_list/1.
		- [x] Compare tuples and other compound terms with ordered operators in term order, for the 2 held-back Keyword.equal?/2 doctests: tuples, proper lists and their unions with scalars, in expressions and guards, so lists:sort/1 sorts lists of tuples and both doctests run (context: docs/compatibility.md; done 2026-11-28 05:44 EST; commit r444).
		- [ ] Compare two maps, functions or processes with ordered operators in term order, maps by size, then keys in term order, then values.
		- [x] Support list subtraction (--/2) natively, so lists:subtract/2 builds natively too: first exactly equal element removed per right element, as on BEAM (context: docs/compatibility.md; done 2026-11-28 05:33 EST; commit r442).
		- [ ] Fold Module.__info__/1 for a literal module at compile time from the module the program uses, for the held-back test that Keyword implements (almost) all functions in Map.
		- [ ] Subtract long lists natively in better than quadratic time, as BEAM does with a tree once the right list is long, keeping first-occurrence removal and exact equality.
		- [ ] Widen an improper-list argument that a recursive call extends, as returns already are, so :lists.reverse/2 onto an improper tail stabilizes instead of exceeding the nested layout limit (EXN-LIMIT); Keyword.merge/2,3 copy their checked arguments to avoid it.
		- [ ] Format floats natively as erlang:float_to_list/1 and float_to_binary/1 do, in 20-digit scientific notation, for lists:concat/1 of a float.
		- [x] Keep the debug compiler from overflowing its 8 MB main stack while analyzing the 89-case keyword fixture. Answer: the overflow no longer reproduces at r440 (the debug compiler checks, emits and builds the fixture on an 8 MB stack, likely since our own Keyword replaced the captured one), and the compiler now runs on a thread with a 512 MB reserved stack where threads exist, so analysis depth no longer depends on the main thread's stack; unit tests show a 64 MB recursion completes there and overflows a test thread (done 2026-11-28 05:33 EST; commit r441).
		- [x] Follow elixir-lang/elixir#16234: Elixir 1.20.5 crashes compiling an if whose condition holds a quote do-block when parsed with token metadata, as the frontend parses; fixed on main by #15725. Answer: closed 2026-11-28 without a backport, since v1.20 gets only security releases; the fix ships in v1.21, whose first release candidate is due this weekend (done 2026-11-28 05:37 EST; commit r443).
		- [ ] Move the pinned Elixir to 1.21 once a final release is in the pinned nixpkgs, rerunning the upstream suites, which also fixes the #16234 crash for programs with an if whose condition holds a quote do-block.
	- [ ] Write ExNative's own frontend in Rust: a tokenizer and parser checked against Code.string_to_quoted/2 on a corpus, then a macro expander with our own Kernel and a compile-time evaluator for user and dependency macros.
		- [ ] When our frontend replaces Elixir's compiler, rename the ExNative.Std modules to their public names and delete the frontend's name mapping (owner decision 2026-11-27 19:45 EST; context: docs/plan_context/own-stdlib.md).
	- [ ] Write ExNative's own Erlang frontend for third-party Erlang dependencies such as cowboy, ranch, and telemetry.
	- [ ] Precompile the runtime's non-generic parts once into a cached static library, linked with link-time optimization, to cut per-program build time.
- [ ] Embed a build manifest in every executable, with the compiler revision, each resolved setting and its source, runtime alternatives, features, and map hash decisions, and add exn inspect to print it, with no paths or user names (owner request 2026-11-27 14:55 EST; context: docs/plan_context/build-manifest.md).

## Future framework compatibility

- [ ] Make everything work on WASI within its limits: every program the native and actor targets build also builds as a WASI command, actor mode runs on a single-threaded scheduler, sockets use WASI Preview 2 where the host provides them, and whatever WASI cannot support is diagnosed with the reason (owner request 2026-11-28 00:00 EST; context: docs/compatibility.md#webassembly-application-output).
- [ ] Compile and deploy a full Phoenix application, including a LiveView example, embedded templates, framework runtime dependencies, and packaged assets, with differential application tests and representative benchmarks (context: docs/plan_context/phoenix-application.md).
	- [ ] Evaluate config/runtime.exs in actor builds, which needs the per-actor process dictionary.
	- [ ] Bind exception structs in catch :error clauses, and rescue bindings of a class the protected code raises both as a struct and natively.
	- [ ] Give Exception.message/1 a message/1 that may raise or return a non-binary, describing the failure as Exception.message/1 does.
	- [ ] Give each actor its own process dictionary so actor builds can use Process.put/get and evaluate config/runtime.exs.
	- [ ] End an actor whose failure the analysis did not register with a reason its monitors and links receive, or stop the program with a report, instead of printing a top-level error and leaving monitors waiting forever, as an unregistered run-time time unit badarg did before r440.
	- [ ] Run GenServer in actor builds as a runtime implementation of OTP's behaviour, chosen by the owner over compiling OTP's gen_server for a working Phoenix sooner, written from documentation and test suites and each behaviour tested against BEAM (owner decision 2026-11-27 12:30 EST; context: docs/plan_context/otp-behaviours.md).
		- [ ] GenServer.start_link/2,3 and start/2,3 with a literal callback module: init/1 results and the :name option.
		- [ ] GenServer.call/2,3, cast/2, and reply/2 with the callback return shapes, handle_continue/2, and timeouts.
		- [ ] GenServer.stop/1,2,3, {:stop, ...} returns, terminate/2, and Logger crash report text.
		- [ ] GenServer child specifications under the native supervisor.
		- [ ] Start applications natively from their .app specifications in dependency order, as Application.ensure_all_started/1,2 does.
	- [ ] Apply blame/2 for raised exception modules other than KeyError, which are rejected today, passing a stacktrace only where blame/2 uses it.
	- [ ] Support raise/1 with an exception struct value, such as `raise %Overdrawn{}`, which native raise rejects as a non-binary message.
- [ ] Translate Erlang abstract code from captured dependencies and OTP modules into the native exchange format, keeping native implementations only for BEAM built-in functions (owner decision 2026-11-27; context: docs/plan_context/phoenix-application.md).
	- [ ] Close the native gaps the oracle survey finds, adding each newly native function to the manifest (context: docs/plan_context/erlang-native-coverage.md).
		- [ ] Compile grapheme segmentation through unicode_util and unicode:characters_to_list/1,2 natively, which every `string` function needs.
		- [ ] Define maps:keys/1, maps:remove/2, erlang:binary_to_list/1, and erlang:apply/3 natively.
		- [ ] Accept map keys and ordered comparisons over non-scalar layouts, and arithmetic on operands not proven to be integers, where the oracle needs them.
	- [ ] Implement the remaining built-in functions that captured library code reaches, starting with those the Phoenix probe needs, such as binary:match/2.
	- [ ] Add singleton atom types so a case clause on a literal atom narrows the remaining alternatives, which library idioms such as `case :os.getenv(name) do false -> default; value -> List.to_string(value) end` need (context: docs/plan_context/phoenix-application.md).
	- [ ] Support Erlang `catch` expressions, which need a native stacktrace value for errors.
	- [ ] Lower `erlang:error/1` reasons that Elixir converts into other exceptions, such as `badarg` and `{badkey, Key}`, to those exceptions.
- [ ] Qualify IPv6 TCP/UDP, DNS, TLS, HTTP/WebSockets, Plug/session behavior, and real Ecto/PostgreSQL integration for the Phoenix application; inventory other database adapters and development tooling gaps (context: docs/plan_context/phoenix-application.md).

## Future build performance

- [ ] Measure cold and cached compilation costs and parallel build scaling, including Cargo jobs and Rust code-generation/LTO settings, while checking runtime speed and executable size tradeoffs.

## Future runtime performance

- [ ] Profile the remaining BEAM advantage in binary decoding, literal dispatch, and append/checksum workloads; investigate borrowed match cursors and batched field loads with varying payloads and preserved error/arithmetic behavior (context: benchmarks/README.md).
- [ ] Raise runtime performance beyond pinned Elixir with math and binary handling first, then list operations and deeply nested map access and updates, each with matched BEAM benchmarks and differential correctness evidence (owner request 2026-11-27; binary, list and map workloads benchmarked and ahead of BEAM except append and checksum (within 4 percent) as of r409; context: docs/plan_context/runtime-optimization.md).
	- [ ] Enforce docs/decisions/0008-unsafe-code.md: forbid unsafe_code in the compiler crate, deny it in generated programs with allow attributes only on C calls and the allocator, and add a suite gate that lists every unsafe site on each run and fails on one without a SAFETY comment or missing from a checked-in inventory (owner request 2026-11-27 11:00 EST, gate question 11:05 EST).
	- [ ] Enforce decision 0008 with a [lints] table that denies unsafe_code outside allowed runtime modules and requires SAFETY comments, and run the unsafe side of runtime alternatives under Miri (context: docs/plan_context/rust-linting.md).
	- [ ] Report Clippy findings on the generated Rust of the test corpus as a measure of emitter quality (context: docs/plan_context/rust-linting.md).
	- [ ] Later: check vendored crates against the RustSec advisory database with cargo-deny or cargo-audit, with the database as a pinned Nix input (owner approved 2026-11-27 16:00 EST; context: docs/plan_context/rust-linting.md).
	- [ ] Resolve prefer through the configuration layers when the runtime alternatives registry lands, through its resolve seam between the environment and the default, and add map-order with the decision 0006 representations.
	- [x] Decide the pooled list cell allocator by docs/decisions/0008-unsafe-code.md: a safe version, both benchmarked, the losing version compiled behind a non-default generated-program feature, unsafe-list-cell or safe-list-cell, selected by --prefer-safe or --prefer-unsafe and EXN_PREFER, with the configuration layers of docs/decisions/0009-configuration.md, over each pair's measured default, with the whole suite run under each option by ./test and the Nix checks, each run's duration reported and recorded beside the benchmarks, and the benchmark harness taking the option (owner: whole suite both ways, 2026-11-27 11:40 EST; delegated to the optimization agent 2026-11-27 11:05 EST; feature-gate refinement 11:31 EST; options 11:35 EST). (delivered: the pooled cell is the default and the safe-list-cell feature the alternative, chosen with --prefer-safe, --prefer-unsafe and EXN_PREFER, and ./test runs every check under each; the configuration layers follow in the item above; done 2026-11-28 04:47 EST; commits r429-r436)
	- [ ] Can native sorts beat BEAM's merge sort by sorting in place? Answer: Yes; compile Enum.sort/1,2, Enum.sort_by/2,3, and lists:sort/1,2 to Rust slice sorts, stable where equal elements are distinguishable or a function decides order, unstable where they are not, in place when the list is uniquely owned, keeping the translated merge sort for comparators with side effects and never panicking on a non-total comparator (owner question 2026-11-27 10:56 EST; context: docs/plan_context/native-sorting.md).
		- [x] Sort lists of integers, atoms and binaries with Enum.sort/1 through the unstable slice sort, whose equal elements cannot be told apart: 1M random integers in 160 ms against 887 ms on BEAM (context: docs/plan_context/runtime-optimization.md; done 2026-11-28 04:47 EST; commits r429-r436).
	- [ ] Fail the suite when generated Rust or the runtime calls a platform float function such as f64::sin or f64::powf instead of libm, enforcing docs/decisions/0007-portable-math.md (owner decision 2026-11-27 10:10 EST).
	- [x] Make keyed map hashing as fast as possible: one per-process secret instead of a seed per map, no hashing for maps of up to 16 entries, and SipHash for every key, since iteration order reveals hash order (optimization passes 5 and 6; decision: docs/decisions/0006-map-hashing.md). (delivered: one per-process SipHash-1-3 secret, no hashing up to 16 entries, and an insertion-order map with a keyed index above; done 2026-11-28 04:47 EST; commits r429-r436)
	- [ ] Add --map-order=canonical|insertion|hash, with maybe-beam an alias of canonical, default canonical (term order, 1 before 1.0, atoms by name, at every size; stored hashed and sorted lazily), through the configuration layers, documenting each mode's guarantee, measured cost, and why BEAM's own order cannot be reproduced (atom creation history, internal hash above 32 keys); equal maps hash equally in every mode (owner decision 2026-11-27 17:05 EST; context: docs/decisions/0006-map-hashing.md).
	- [ ] Choose the map hash by measurement among fast seeded hashes (foldhash, aHash, rapidhash, xxh3) and BLAKE3 against SipHash on short and long keys, seeded wherever keys may be tainted (owner request 2026-11-27; context: docs/decisions/0006-map-hashing.md).
	- [ ] Rewrite Elixir tests extracted into tests/upstream that assume BEAM's map order without meaning to test it, so they check contents without depending on order, logging each rewrite, and log tests whose subject is BEAM's size-dependent order as will not fix in docs/decided-out-of-scope.md.
	- [ ] Warn when code assumes a map order, EXN-MAP-ORDER, with a compile-time dataflow from map iteration to order-sensitive comparisons and positional access, cleared by sorting or order-insensitive folds, in builds and in an exn lint mode over every function, and use it to list the Elixir tests to rewrite (owner suggestion 2026-11-27 15:25 EST; context: docs/plan_context/map-order-lint.md).
	- [ ] Draft an upstream Elixir patch making those tests independent of map order, for the owner to review; submit nothing without the owner's approval.
	- [ ] Choose each map layout's hash from key taint: keyed where keys may come from outside the program, fast where they provably cannot, a perfect hash for atom keys, decided at compile time with no user setting (owner proposal 2026-11-27 14:55 EST; context: docs/plan_context/map-key-taint.md).
	- [ ] Support run-time atoms: String.to_existing_atom and binary_to_existing_atom as lookups in the program's static atom table with BEAM's ArgumentError, then String.to_atom and interpolated atoms with an append-only intern table, BEAM's default limit of 1,048,576 atoms and SystemLimitError, taint on atoms from outside input, and a build note for to_atom on outside input; meanwhile reject them with a diagnostic suggesting to_existing_atom or a case over known values (owner question 2026-11-27 17:00 EST; verified all three forms are rejected only for lack of an adapter).
	- [ ] Print maps with inspect/1,2 and in error messages in iteration order without sorting, and keep IO.inspect sorting map keys, per the owner: map order is unspecified, so printed order need not match Elixir's, but IO.inspect output is expected sorted (owner decision 2026-11-27 10:55 EST; record in docs/decisions/0006-map-hashing.md).

## Platform delivery

- [ ] Qualify `exn` delivery on Windows ARM64 with the pinned OTP frontend, hosted application builds, and a Windows ARM64 verifier (on hold at owner request, 2026-11-26).
