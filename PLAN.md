# PLAN

See [completed work](docs/PLAN_LOG.md) and [the compatibility matrix](docs/compatibility.md).
Worktree inventory paths are relative to the primary checkout, the parent of Git's common directory.

## Worktree continuity

- [ ] Retain `.worktrees/suite` at r459 as the published suite checkpoint while development continues on primary `yolo` (`docs/local/execution-20261130/CONTINUATION.md`).
- [ ] Retain `.worktrees/archived-stdlib-draft` at e4883cd for recovery of the reconciled project split and help/adapter draft, delivered through r454; staged and unstaged changes were verified after relocation (context: docs/local/timeout-investigation/worktree-archives/moves.log).
- [ ] Retain `.worktrees/archived-runtime-benchmarks` at 4b0d5b2 as the archival benchmark checkout; its two untracked binary-fast-path JSON files were verified and backed up (context: docs/local/timeout-investigation/worktree-archives/moves.log).
- [ ] Preserve `/var/tmp/exnative-arm64-sdk-branch.M2Qqjcrw/source`: staged Windows ARM64 OTP work at d24828b, associated with retained branch `windows-arm64` (on hold at owner request, 2026-11-26).

## Reliability

- [x] Fix the compiler watchdog in `m5FixedSegments` with a precompiled Nix frontend, verify the original diagnostic within 30 seconds under the reproducing CPU quota, and pass all 74 Nix and five host checks in 26m01s (done 2026-12-02 23:15 EST, commit 0cc7407; context: docs/local/erlang-stdlib/shared-next-slice-qualification/).
- [ ] Owner decision: enable Nix's ca-derivations here and on CI for early cutoff, so a program whose generated Rust is unchanged reuses its build after a compiler change (context: docs/plan_context/suite-time.md).
- [ ] Explain the 90 s timeout of exnative check env-unknown-app in the prefer-safe project check on 2026-11-28 under heavy IO pressure; the cause remains unknown and per-thread deadline diagnostics are verified (on hold at owner request, 2026-11-30; context: docs/plan_context/check-timeouts.md).
- [x] Bound native project capture at process services and make the Process differential validate rounded timer readings, with deterministic controls for both failures. Full ./test passed in 10m19s (context: docs/plan_context/check-timeouts.md, done 2026-12-02 04:02 EST, commit r474).

## Independent implementation

- [ ] Complete the Erlang and ERTS runtime prerequisites for the remaining Elixir standard-library APIs, following the dependency inventory in pinned source and native verification (first goal, owner direction 2026-12-02, context: docs/plan_context/elixir-stdlib-dependencies.md).
	- [ ] Integrate the pinned public Elixir inventory and arity-level dependency survey into the Nix suite (focused inventory passed; context: docs/local/elixir-stdlib-prerequisites/README.md).
	- [ ] Integrate and qualify raw binary search, splitting, and Unicode normalization for binary input in both native runtime preferences, including the corresponding `String` paths and pinned malformed-input behavior (isolated focused checks passed; context: docs/local/elixir-stdlib-prerequisites/README.md).
- [ ] Complete independent Elixir standard-library coverage against pinned documentation and upstream tests after qualifying its Erlang prerequisites (second goal and primary product surface, owner direction 2026-12-02, context: docs/plan_context/elixir-stdlib-dependencies.md).
- [ ] Ship no original Elixir or Erlang code and verify the supported language and OTP behavior with upstream tests and pinned BEAM before qualifying Phoenix (owner decisions 2026-11-27 13:00 EST and 2026-11-30; context: docs/decisions/0010-independent-implementation.md).
	- [ ] Extend original-code enforcement to the wider project corpus, resolve unmeasured macro expressions in reached definitions, and fail the suite if any measure that has reached zero rises (context: docs/plan_context/original-code-measure.md).
	- [ ] Add ExNative's own standard library: a source tree of our own Elixir modules compiled with precedence over library capture, verified against Elixir's and OTP's test suites, replacing captured modules in order of reach and disabling each captured module once replaced.
		- [x] Independently implement all 88 documented arities of Base, Version, OptionParser, Range, and MapSet with zero original code or reached Erlang library definitions in both native modes, 333 pinned upstream tests, and full ./test in 29m32s (context: docs/plan_context/elixir-pure-stdlib.md; done 2026-12-02 17:48 EST; verified r489-f0a19b3).
			- [x] Qualify Base, Range, and MapSet with direct native comparisons for all 65 documented arities (done 2026-12-02 17:48 EST; commit f0a19b3).
			- [x] Qualify Version and OptionParser with direct native comparisons for all 23 documented entries and a native Mix project regression (done 2026-12-02 17:48 EST; commit f0a19b3).
		- [ ] Owner review: Elixir modules too leave out hidden functions, except those their own macros expand into, so Config omits __eval__!/2,3, which only Config.Reader calls (assumed 2026-11-28 02:30 EST from the Erlang decision; context: docs/plan_context/own-stdlib.md).
		- [x] Complete the independent collection milestone with all 244 documented arities in the supported input scope, zero original code across 39 differential programs per mode, and seven warmed wins against pinned BEAM (context: docs/plan_context/own-stdlib.md, done 2026-12-02 07:09 EST, verified r479, recorded r480).
			- [x] Enforce all 244 arities and zero original code or unmeasured macro expressions in 39 differential programs per mode. Full ./test passed in 11m28s (context: docs/plan_context/own-stdlib.md, done 2026-12-02 07:02 EST, commit r479).
			- [x] Verify 20 additional Enum consumer arities and seven Stream transform arities, reaching 141 of 244 required arities. Full ./test passed in 24m36s (context: docs/plan_context/own-stdlib.md, done 2026-12-02 02:02 EST, commit r472).
			- [x] Verify 18 additional Enum arities and 13 Stream arities for sources and stateful stages, reaching 172 of 244 required arities. Full ./test passed in 27m20s (context: docs/plan_context/own-stdlib.md, done 2026-12-02 02:32 EST, commit r473).
			- [x] Verify eight additional Enum and seven additional Stream arities, MapSet's four Enumerable callbacks, and literal module sorters, reaching 187 of 244 documented arities. Full ./test passed in 10m19s (context: docs/plan_context/own-stdlib.md, done 2026-12-02 04:02 EST, commit r474).
			- [x] Verify 14 additional Enum and seven Stream arities for chunking, distinct streams, indexing and reductions, reaching 208 of 244 documented arities. Full ./test passed in 22m18s (context: docs/plan_context/own-stdlib.md, done 2026-12-02 04:32 EST, commit r475).
			- [x] Verify pairwise zip and List.myers_difference/3 and fuse eligible deep map updates, reaching 214 of 244 documented arities with all 44 List arities. Full ./test passed in 10m40s (context: docs/plan_context/own-stdlib.md, done 2026-12-02 05:12 EST, commit r476).
			- [x] Verify extrema, bounded random sampling, slide, grouped zip, cycle and timers, reaching 240 of 244 documented arities. Full ./test passed in 24m33s (context: docs/plan_context/own-stdlib.md, done 2026-12-02 05:43 EST, commit r477).
			- [x] Verify Enum.into/2,3 and Stream.into/2,3 and Enum's module sorters, and require all 244 documented arities in both native coverage checks. Full ./test passed in 24m39s (context: docs/plan_context/own-stdlib.md, done 2026-12-02 06:10 EST, commit r478).
			- [x] Beat pinned Elixir on all seven registered warmed workloads, including deep map updates and StreamingPi, with matched CPU affinity, checksummed outputs and preserved raw samples (context: docs/plan_context/own-stdlib.md, done 2026-12-02 05:18 EST, measured r476).
			- [x] Remeasure all seven registered workloads on r479-35a8d3, verify all warmed medians beat pinned BEAM, and retain startup separately (context: docs/plan_context/own-stdlib.md, done 2026-12-02 07:09 EST, measured r479, recorded r480).
		- [ ] Finish runtime-selected List tuple sorters and runtime-length tuple conversion (context: docs/plan_context/own-stdlib.md).
		- [ ] Extend Enumerable to additional built-in implementations and Stream stages, and preserve dispatch for atom-tagged maps and protocol errors (context: docs/plan_context/own-stdlib.md).
		- [ ] Choose the remaining modules to replace by reach from the native suites and upstream fixtures, including String.
		- [ ] Cover the remaining functions in tests/stdlib/native/pending.exs natively, including actor timers, send/3, spawn options, aliases, process information and dictionaries, erlang:apply/3, Config internals, and lists:keymap/3.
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
	- [ ] Build the native and actor acceptance corpus from Elixir and Erlang source with the independent frontends and libraries; verify zero original Elixir or Erlang code in the output and use pinned BEAM separately for differential checks.
	- [ ] Precompile the runtime's non-generic parts once into a cached static library, linked with link-time optimization, to cut per-program build time.
- [ ] Embed a build manifest in every executable, with the compiler revision, each resolved setting and its source, runtime alternatives, features, and map hash decisions, and add exn inspect to print it, with no paths or user names (owner request 2026-11-27 14:55 EST; context: docs/plan_context/build-manifest.md).

## Independent OTP behavior

- [x] Qualify application restart modes, BEAM-supervised native jobs, and Rust library interoperation. Full ./test passed all 74 Nix and five host checks in 24m24s (evidence: docs/local/20261202-otp-deployment/STATUS.md; context: docs/plan_context/otp-behaviours.md; done 2026-12-02 14:47 EST; commit r485-7b8fcd).
	- [x] Track the application root's exit and extend Application.ensure_all_started/2 to :permanent and :transient, with all three restart modes and explicit rollback compared with pinned BEAM (context: docs/compatibility.md#application-startup; done 2026-12-02 14:47 EST; commit r485-7b8fcd).
	- [x] Qualify a BEAM-supervised native job runner using framed ETF request correlation, failure and replacement, and measure round-trip latency against the same BEAM job (context: benchmarks/README.md#supervised-prime-job; done 2026-12-02 14:47 EST; commit r485-7b8fcd).
	- [x] Prove Rust-crate interop through the static C ABI with a no_std archive, and verify that an existing NIF requires BEAM term and environment services (context: docs/compatibility.md#c-interoperability; done 2026-12-02 14:47 EST; commit r485-7b8fcd).
- [ ] Verify independently implemented OTP behavior in the supported scope with BEAM differential tests, documenting the cooperative scheduler and fault boundaries (owner direction 2026-11-30; context: docs/plan_context/otp-behaviours.md).
	- [x] Run a supervised OTP application through runtime configuration, GenServer messaging, dependency-ordered startup and crash recovery, comparing the same application with pinned BEAM and enforcing complete zero-original-code evidence (owner approval 2026-12-02; verified r484, 2026-12-02 13:33 EST; context: docs/plan_context/otp-behaviours.md).
		- [x] Give each actor its own process dictionary and evaluate config/runtime.exs before the actor entry runs (verified 2026-12-02 in both Nix configurations; context: docs/plan_context/otp-behaviours.md).
		- [x] End an actor whose failure has no registered typed reason with a reason its monitors and links receive, or stop the executable with a report (verified the unregistered runtime time unit and invalid process flag with pinned BEAM, 2026-12-02; context: docs/plan_context/otp-behaviours.md).
		- [x] Implement GenServer.start_link/2,3 and start/2,3 with a literal callback module, including init/1 results and the :name option (verified r484, 2026-12-02 13:33 EST).
		- [x] Implement GenServer.call/2,3, cast/2, and reply/2 with the callback return shapes, handle_continue/2, and timeouts (verified r484, 2026-12-02 13:33 EST).
		- [x] Implement GenServer.stop/1,2,3, {:stop, ...} returns, terminate/2, and Logger crash report text (verified r484, 2026-12-02 13:33 EST).
		- [x] Integrate GenServer child specifications with the native supervisor and verify crash replacement and sibling progress (verified r484, 2026-12-02 13:33 EST).
		- [x] Start applications natively from their .app specifications in dependency order through Application.ensure_all_started/1,2 in the default and explicit :temporary modes (verified 2026-12-02 in both Nix configurations; context: docs/plan_context/otp-behaviours.md).
	- [ ] Bind exception structs in catch :error clauses, and rescue bindings of a class the protected code raises both as a struct and natively.
	- [ ] Give Exception.message/1 a message/1 that may raise or return a non-binary, describing the failure as Exception.message/1 does.
	- [x] Should the next GenServer milestone use Elixir source or the previously chosen Rust runtime implementation? Answer: keep the Rust runtime implementation and verify the public APIs against pinned BEAM (context: docs/plan_context/otp-behaviours.md, decided 2026-12-02 11:08 EST).
	- [ ] Apply blame/2 for raised exception modules other than KeyError, which are rejected today, passing a stacktrace only where blame/2 uses it.
	- [ ] Support raise/1 with an exception struct value, such as `raise %Overdrawn{}`, which native raise rejects as a non-binary message.
- [ ] Finish the remaining public Erlang `stdlib` contract after the Elixir standard-library milestone (deferred by owner 2026-12-02, prior evidence: docs/local/erlang-stdlib/progress.md, context: docs/plan_context/erlang-native-coverage.md).
	- [x] Derive the pinned 1,589-arity inventory and independently qualify all 42 documented ordsets and orddict arities. Full ./test passed 74 Nix checks and five host checks in 9m46s (context: docs/plan_context/erlang-native-coverage.md; done 2026-12-02 15:27 EST; commit r487-a6fae3).
	- [x] Independently qualify 38 `queue`, 12 `base64`, and 22 `proplists` arities against pinned BEAM and their OTP suites, with full `./test` in 26m01s (done 2026-12-02 23:15 EST, commit 0cc7407; context: docs/plan_context/erlang-native-coverage.md).
- [ ] Use the existing Erlang abstract-code translator as a development probe while the independent Erlang frontend and OTP modules land (context: docs/plan_context/erlang-native-coverage.md).
	- [ ] Close the native gaps the oracle survey finds, adding each newly native function to the manifest (context: docs/plan_context/erlang-native-coverage.md).
		- [ ] Compile grapheme segmentation through unicode_util and unicode:characters_to_list/1,2 natively, which every `string` function needs.
		- [ ] Define erlang:binary_to_list/1 and erlang:apply/3 natively (maps:keys/1 and maps:remove/2 are native since r449).
		- [ ] Accept map keys and ordered comparisons over non-scalar layouts, and arithmetic on operands not proven to be integers, where the oracle needs them.
	- [ ] Implement remaining built-in functions reached by the corpus and upstream tests, including binary:match/2.
	- [ ] Add singleton atom types so a case clause on a literal atom narrows the remaining alternatives, which library idioms such as `case :os.getenv(name) do false -> default; value -> List.to_string(value) end` need (context: docs/plan_context/phoenix-application.md).
	- [ ] Support Erlang `catch` expressions, which need a native stacktrace value for errors.
	- [ ] Lower `erlang:error/1` reasons that Elixir converts into other exceptions, such as `badarg` and `{badkey, Key}`, to those exceptions.

## Future framework compatibility

- [ ] Compile and deploy a full Phoenix application after the independent implementation milestone, including the LiveView example, embedded templates, framework runtime dependencies, and packaged assets, with differential application tests and representative benchmarks (context: docs/plan_context/phoenix-application.md).
	- [ ] Extend the original-code measure to the Phoenix probe once its analysis finishes, verify all four totals are zero with complete trace evidence, and use the probe to prioritize the remaining framework dependencies and native operations (context: docs/plan_context/original-code-measure.md).
- [ ] Qualify IPv6 TCP/UDP, DNS, TLS, HTTP/WebSockets, Plug/session behavior, and real Ecto/PostgreSQL integration for the Phoenix application; inventory other database adapters and development tooling gaps (context: docs/plan_context/phoenix-application.md).
- [ ] Make everything work on WASI within its limits: every program the native and actor targets build also builds as a WASI command, actor mode runs on a single-threaded scheduler, sockets use WASI Preview 2 where the host provides them, and whatever WASI cannot support is diagnosed with the reason (owner request 2026-11-28 00:00 EST; context: docs/compatibility.md#webassembly-application-output).

## Future build performance

- [ ] Measure cold and cached compilation costs and parallel build scaling, including Cargo jobs and Rust code-generation/LTO settings, while checking runtime speed and executable size tradeoffs.

## Future Rust interoperation

- [ ] Add direct build-time Cargo interop for typed calls to Rust source crates after covering the entire Elixir and Erlang API surface (deferred by owner 2026-12-02; context: docs/plan_context/rust-interop.md).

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

- [ ] M11: Verify the full acceptance matrix on each claimed platform and prepare the release evidence, runnable examples, and license report (on hold at owner request, 2026-11-26).
- [ ] Qualify `exn` delivery on Windows ARM64 with the pinned OTP frontend, hosted application builds, and a Windows ARM64 verifier (on hold at owner request, 2026-11-26).
