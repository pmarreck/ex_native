# PLAN

See [completed work](docs/PLAN_LOG.md) and [the compatibility matrix](docs/compatibility.md).
Worktree inventory paths are relative to the primary checkout, the parent of Git's common directory.

## Worktree continuity

- [ ] Retain `.worktrees/suite` as the active implementation and verification checkout; source, job state and next actions are indexed in `docs/local/execution-20261130/CONTINUATION.md`.
- [ ] Retain `.worktrees/archived-stdlib-draft` at e4883cd for recovery of the reconciled project split and help/adapter draft, delivered through r454; staged and unstaged changes were verified after relocation (context: docs/local/timeout-investigation/worktree-archives/moves.log).
- [ ] Retain `.worktrees/archived-runtime-benchmarks` at 4b0d5b2 as the archival benchmark checkout; its two untracked binary-fast-path JSON files were verified and backed up (context: docs/local/timeout-investigation/worktree-archives/moves.log).
- [ ] Preserve `/var/tmp/exnative-arm64-sdk-branch.M2Qqjcrw/source`: staged Windows ARM64 OTP work at d24828b, associated with retained branch `windows-arm64` (on hold at owner request, 2026-11-26).

## Reliability

- [x] Build the checks and the programs they generate with the compiler built without the build revision, which forced a full rebuild for every commit and kept CI from reusing local builds, so CI stopped at its 30-minute limit on a66d114 (context: docs/plan_context/suite-time.md; done 2026-11-28 10:57 EST; commit r451).
- [x] Confirm CI passes within its limit after removing the native check compiler's revision label: all 74 targets passed on 886bc18 in 312 s, within the 30-minute limit (context: docs/plan_context/suite-time.md; done 2026-11-30 17:30 EST; commit r453).
- [x] Split the project-loading check into discovered parallel sections and overlap both configurations with the host checks, retaining every BEAM comparison and adding FIFO-based scheduling and failure controls; full ./test passed in 21m42s with 74 declared checks and five host checks (context: docs/plan_context/suite-time.md; done 2026-11-30 17:11 EST; commit r453).
- [x] Reduce the host-check critical path with two fixed lanes: all 74 Nix targets and five host checks passed in 10m37s, with 1.31 GiB scope peak under its 16 GiB cap; FIFO controls verify both host lanes and their failures (context: docs/plan_context/suite-time.md; done 2026-11-30 18:11 EST; commit r455).
- [x] Eliminate intermittent scheduling-fixture log corruption: a preserved reproduction shows a host record inserted within the long build record; per-invocation files remove concurrent append writes, with 320 controls, focused Nix verification and full ./test passing (context: docs/plan_context/suite-time.md; done 2026-11-30 18:11 EST; commit r455).
- [x] Verify deadline snapshots distinguish a compiler worker waiting on the frontend from its main thread waiting on a futex; the FIFO control fails before per-thread logging and passes with it, and full ./test passed in 16m48s (context: docs/plan_context/check-timeouts.md; done 2026-11-30 20:02 EST; commit r457).
- [ ] Owner decision: enable Nix's ca-derivations here and on CI for early cutoff, so a program whose generated Rust is unchanged reuses its build after a compiler change (context: docs/plan_context/suite-time.md).
- [ ] Explain the 90 s timeout of exnative check env-unknown-app in the prefer-safe project check on 2026-11-28 under heavy IO pressure; the reconstructed historical compiler passes and a controlled stall verifies per-thread deadline diagnostics for a recurrence (context: docs/plan_context/check-timeouts.md).

## M11

- [ ] Verify the full acceptance matrix on each claimed platform and prepare the release evidence, runnable examples, and license report (on hold at owner request, 2026-11-26).

## Independent implementation

- [ ] Ship no original Elixir or Erlang code, with Elixir's and OTP's test suites and pinned BEAM verifying behavior, standard library first (owner decision 2026-11-27 13:00 EST; context: docs/decisions/0010-independent-implementation.md).
	- [ ] Extend the original-code measure to the Phoenix probe, whose analysis does not finish yet, and to expressions that Elixir's own macros inject, counted by the compiler tracer per enclosing definition, then fail the suite when a total that reached zero rises, and remove the coverage caveat that tests/original-code/measure.sh prints.
	- [ ] Add ExNative's own standard library: a source tree of our own Elixir modules compiled with precedence over library capture, verified against Elixir's and OTP's test suites, replacing captured modules in order of reach and disabling each captured module once replaced.
		- [ ] Owner review: Elixir modules too leave out hidden functions, except those their own macros expand into, so Config omits __eval__!/2,3, which only Config.Reader calls (assumed 2026-11-28 02:30 EST from the Erlang decision; context: docs/plan_context/own-stdlib.md).
		- [ ] Choose the next modules to replace by what the Phoenix probe reaches once its analysis finishes, and meanwhile by what the native suites and upstream fixtures reach (Enum, Map, String, List).
		- [x] Replace the captured Map with ExNative's own, the only original module the upstream fixtures still reached: all 40 documented functions, 432,577 differential calls agree, and the frontend no longer captures Map for single files (context: docs/plan_context/own-stdlib.md; done 2026-11-28 08:33 EST; commit r449).
		- [x] Add native adapters for maps:to_list/1, keys/1, values/1, remove/2, take/2, merge/2 and from_keys/2, so every Map function builds natively: also maps:intersect/2, to which Elixir inlines Map.intersect/2; 39 of the 40 Map functions build and match BEAM (context: docs/plan_context/own-stdlib.md; done 2026-11-28 08:58 EST; commit r449).
		- [x] Check mechanically that every public function of our standard library builds natively in a program the suite compares with BEAM, or is pending with the compiler's reason: 221 of 270 count; native builds now reject Process.whereis/1 with the actor target instead of emitting Rust that cannot compile (context: docs/plan_context/own-stdlib.md; done 2026-11-28 09:52 EST; commit r450).
		- [ ] Track the probe that writes pending.exs's reasons in tests/stdlib/native, and run the coverage check's mutation controls (a dropped program, a stale entry, an unknown name) inside stdlibNativeCoverage so the gate verifies itself on every run.
		- [ ] Cover the 49 functions in tests/stdlib/native/pending.exs natively: the actor backend's timers, send/3, spawn options, aliases, process info and per-process dictionary; erlang:apply/3; Config's internals; lists:keymap/3; Map.from_struct/1.
		- [ ] Build Map.from_struct/1 natively, converting a struct to a map in the maps:remove/2 adapter, and accept unions of map layouts in the maps:find/2 adapter.
		- [x] Run Map's doctests natively, as Keyword's are: 57 of the 59 run and agree (context: docs/plan_context/own-stdlib.md; done 2026-11-28 09:04 EST; commit r449).
		- [ ] Support a list as a map key and the update syntax %{map | key => value} with binary keys whose values change type natively, for the 2 held-back Map doctests.
		- [ ] Remove map entries in amortized constant time from a uniquely owned map, with tombstones compacted when they outnumber live entries, as runtime/map.rs describes.
		- [ ] Run OTP's lists_SUITE natively too, translating the suite as an Erlang module of the program.
		- [ ] Question for the owner: arithmetic whose argument the analysis proves may be nil, such as fn v -> v + 10 end passed to Keyword.get_and_update/3, which calls it with nil only for a missing key, is rejected at compile time (EXN-TYPE); should such operations instead compile to the ArithmeticError BEAM raises at run time, possibly with a warning? One upstream test and one doctest wait on this, and lists:keymap/3 with arithmetic in its function, whose argument is a tuple element of unnarrowed type. Recommendation given 2026-11-28 01:20 EST: compile it to BEAM's run-time ArithmeticError with a warning, and offer an option that makes the warning an error.
		- [ ] Run Enum in single-file programs, through our own Enum, for the 7 held-back Keyword doctests that call Enum.sort/1 or Keyword.new/2 with a range and the Integer tests digits/2 and undigits/2, which call Enum.to_list/1.
		- [ ] Compare two maps, functions or processes with ordered operators in term order, maps by size, then keys in term order, then values.
		- [ ] Subtract long lists natively in better than quadratic time, as BEAM does with a tree once the right list is long, keeping first-occurrence removal and exact equality.
		- [ ] Widen an improper-list argument that a recursive call extends, as returns already are, so :lists.reverse/2 onto an improper tail stabilizes instead of exceeding the nested layout limit (EXN-LIMIT); Keyword.merge/2,3 copy their checked arguments to avoid it.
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
		- [ ] Question for the owner: now that ExNative's own standard library compiles Elixir modules written from documentation and verifies them against BEAM (Process, timer, Config), should GenServer be ExNative.Std.GenServer in Elixir over actor primitives (option 3 in the context) instead of the Rust runtime helper chosen on 2026-11-27 (option 2)? Option 3 reuses the differential harness and needs no Rust protocol kept in step with OTP; it needs selective receive on references and monitors in actor builds (context: docs/plan_context/otp-behaviours.md).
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
		- [ ] Define erlang:binary_to_list/1 and erlang:apply/3 natively (maps:keys/1 and maps:remove/2 are native since r449).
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
	- [ ] Can native sorts beat BEAM's merge sort by sorting in place? Answer: Yes; compile Enum.sort/1,2, Enum.sort_by/2,3, and lists:sort/1,2 to Rust slice sorts, stable where equal elements are distinguishable or a function decides order, unstable where they are not, in place when the list is uniquely owned, keeping the translated merge sort for comparators with side effects and never panicking on a non-total comparator (owner question 2026-11-27 10:56 EST; context: docs/plan_context/native-sorting.md).
	- [ ] Fail the suite when generated Rust or the runtime calls a platform float function such as f64::sin or f64::powf instead of libm, enforcing docs/decisions/0007-portable-math.md (owner decision 2026-11-27 10:10 EST).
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
