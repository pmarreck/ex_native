# PLAN

See [completed work](docs/PLAN_LOG.md) and [the compatibility matrix](docs/compatibility.md).
Worktree inventory paths are relative to the primary checkout, the parent of Git's common directory.

## Worktree continuity

- [ ] Retain `.worktrees/suite` at r459 as the published suite checkpoint while development continues on primary `yolo` (`docs/local/execution-20261130/CONTINUATION.md`).
- [ ] Retain `.worktrees/archived-stdlib-draft` at e4883cd for recovery of the reconciled project split and help/adapter draft, delivered through r454; staged and unstaged changes were verified after relocation (context: docs/local/timeout-investigation/worktree-archives/moves.log).
- [ ] Retain `.worktrees/archived-runtime-benchmarks` at 4b0d5b2 as the archival benchmark checkout; its two untracked binary-fast-path JSON files were verified and backed up (context: docs/local/timeout-investigation/worktree-archives/moves.log).
- [ ] Preserve `/var/tmp/exnative-arm64-sdk-branch.M2Qqjcrw/source`: staged Windows ARM64 OTP work at d24828b, associated with retained branch `windows-arm64` (on hold at owner request, 2026-11-26).

## Reliability

- [x] Repair the integrated Gregorian candidate's pruning, bound-rescue diagnostic, and inline duplicate regex capture failures in both preferences. All 291 Nix checks and five host checks passed in 77m50s (context: docs/plan_context/elixir-stdlib-dependencies.md, done: 2026-12-04T17:52:31-05:00, commit: b1ac3dc).
- [ ] Attribute the historical 90-second prefer-safe stall in cold `Raising.built/0` if matching evidence becomes available (the same fixture reproduces a Mix self-port wait fixed by `112260b`, context: docs/plan_context/check-timeouts.md).
- [ ] Owner decision: enable Nix's ca-derivations here and on CI for early cutoff, so a program whose generated Rust is unchanged reuses its build after a compiler change (context: docs/plan_context/suite-time.md).
- [ ] Explain the 90 s timeout of exnative check env-unknown-app in the prefer-safe project check on 2026-11-28 under heavy IO pressure; the cause remains unknown and per-thread deadline diagnostics are verified (on hold at owner request, 2026-11-30; context: docs/plan_context/check-timeouts.md).

## Independent implementation

- [ ] Complete the Erlang and ERTS runtime prerequisites for the remaining Elixir standard-library APIs, following the dependency inventory in pinned source and native verification (first goal, owner direction 2026-12-02, context: docs/plan_context/elixir-stdlib-dependencies.md).
	- [ ] Compare the remaining StringIO chardata forms through the device. Scanner continuations and exact EOF dispatch passed the full suite. (commit: 889ffc9, context: docs/plan_context/elixir-stdlib-dependencies.md, id: 01a2481c79637c4ea5089505e8a63fca)
	- [ ] Finish Registry selection, locks, and cleanup for unique and duplicate ETS routes. Parallel duplicate dispatch passed the full suite. (commit: 889ffc9, id: 01a248abc05371248a166d5ddd0a2141, context: docs/plan_context/elixir-stdlib-dependencies.md)
	- [ ] Finish native Logger startup with the default formatter and translators. Reduced startup, the group-leader lifecycle with Logger.App.stop/0, and custom formatting on both standard streams passed the full suite. (commit: dcf83eb, context: docs/plan_context/elixir-stdlib-dependencies.md, id: 01a2478cf01075248187f39fb0a103a2)
	- [ ] Before qualifying Phoenix, fail the build with EXN-CONFIG-MODULE when a module named in configuration does not resolve to a module compiled into the executable, both for config.exs values and for modules config/runtime.exs selects at boot; when runtime.exs computes a module the build cannot bound, report that a runtime-chosen module must come from a compiled set. Use the guidance text in decision 0011 and test the code and the complete text. This needs atom value flow from application environment cells to apply/3 sites through singleton atom types, per the owner decisions of 2026-12-05 and 2026-12-06 (context: docs/decisions/0011-closed-world-modules.md, id: 01a249abd34a7cce82cf8515a15469c6)
	- [ ] Seed the runtime atom table with the atoms of every module the compiler receives, not only reached code, so String.to_existing_atom/1 and its relatives succeed for every atom an embedded BEAM release would know, as Phoenix and Ecto expect of request parameters and field names, per the owner decision of 2026-12-06 (context: docs/decisions/0011-closed-world-modules.md, id: 01a249c3eee77b2c9b4cdcc91b356b1a)
	- [x] Finish Task batch yielding, including shared deadlines and monitor cleanup (context: docs/plan_context/elixir-stdlib-dependencies.md, done: 2026-12-05T08:23:43-05:00, commit: ce1b503).
	- [x] Finish full application environment integration for batch updates, lifecycle, persistent configuration, and runtime-selected controller deadlines. All 18 focused checks passed including late reply and monitor cleanup (context: docs/plan_context/elixir-stdlib-dependencies.md, done: 2026-12-05T08:23:43-05:00, commit: ce1b503).
	- [x] Qualify the Calendar raw clock and formatter across Date, Time, NaiveDateTime, and DateTime (context: docs/plan_context/elixir-stdlib-dependencies.md, commit: c4ed093, id: 01a243e7d2db7ea4b21c8a5f279cd5ac, done: 2026-12-04T20:53:16.075861006-05:00)
	- [ ] Finish file mode coverage and land File.Stream with its File.Info prerequisite. The earlier tree passed 349 Nix and five host checks and the Logger integration overlay passed 16 focused checks (context: docs/plan_context/elixir-stdlib-dependencies.md, id: 01a24354669f7ad7959d51e32e7549c6).
	- [x] Qualify IO.stream and IO.binstream on standard streams and local process devices, including enumeration, collection, and typed stream errors (229 Nix and five host checks passed in 24m27s, done 2026-12-04 15:48 EST, commit 2261dc4).
	- [x] Qualify actor binary reads and writes through PID, registered-name, and group-leader devices for raw :file and public IO.binread (227 Nix and five host checks passed in 23m39s, done 2026-12-04 15:25 EST, commit 50e1af8).
	- [x] Qualify native Task.shutdown/1,2 and reject incompatible pinned message alternatives before joining payload layouts (227 Nix and five host checks passed in 24m09s, done 2026-12-04 14:59 EST, commit 200baf2).
	- [x] Qualify native Task.await_many/1,2 and recursive reasons containing both received and new exit variants (227 Nix and five host checks passed in 23m21s, done 2026-12-04 14:35 EST, commit 182861d).
	- [x] Qualify PID and reference map keys in actor programs, including duplicate references and composite tuple keys (227 Nix and five host checks passed in 22m43s, done 2026-12-04 14:12 EST, commit 565c89f).
	- [x] Qualify String.match?/2 and String.to_integer/2 and index the existing byte-slice differential (225 Nix and five host checks passed in 8m54s, done 2026-12-04 13:52 EST, commit 5c66f92).
- [ ] Complete independent Elixir standard-library coverage against pinned documentation and upstream tests after qualifying its Erlang prerequisites (second goal and primary product surface, owner direction 2026-12-02, context: docs/plan_context/elixir-stdlib-dependencies.md).
	- [ ] Qualify mixed dot/bracket put_in/2 and update_in/2 and the runtime key-list put_in/3 and update_in/3 through independent Access.get_and_update/3 (context: docs/plan_context/runtime-optimization.md).
- [ ] Ship no original Elixir or Erlang code and verify the supported language and OTP behavior with upstream tests and pinned BEAM before qualifying Phoenix (owner decisions 2026-11-27 13:00 EST and 2026-11-30; context: docs/decisions/0010-independent-implementation.md).
	- [ ] Extend original-code enforcement to the wider project corpus, resolve unmeasured macro expressions in reached definitions, and fail the suite if any measure that has reached zero rises (context: docs/plan_context/original-code-measure.md).
	- [ ] Add ExNative's own standard library: a source tree of our own Elixir modules compiled with precedence over library capture, verified against Elixir's and OTP's test suites, replacing captured modules in order of reach and disabling each captured module once replaced.
		- [ ] Owner review: Elixir modules too leave out hidden functions, except those their own macros expand into, so Config omits __eval__!/2,3, which only Config.Reader calls (assumed 2026-11-28 02:30 EST from the Erlang decision; context: docs/plan_context/own-stdlib.md).
		- [ ] Finish runtime-selected List tuple sorters and runtime-length tuple conversion (context: docs/plan_context/own-stdlib.md).
		- [ ] Extend Enumerable to additional built-in implementations and Stream stages, and preserve dispatch for atom-tagged maps and protocol errors (context: docs/plan_context/own-stdlib.md).
		- [ ] Choose the remaining modules to replace by reach from the native suites and upstream fixtures, including String.
		- [ ] Cover the remaining functions in tests/stdlib/native/pending.exs natively, including spawn options, process information and dictionaries, erlang:apply/3, Config internals, and lists:keymap/3.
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

- [ ] Verify independently implemented OTP behavior in the supported scope with BEAM differential tests, documenting the cooperative scheduler and fault boundaries (owner direction 2026-11-30; context: docs/plan_context/otp-behaviours.md).
	- [ ] Bind exception structs in catch :error clauses, and rescue bindings of a class the protected code raises both as a struct and natively.
	- [ ] Give Exception.message/1 a message/1 that may raise or return a non-binary, describing the failure as Exception.message/1 does.
	- [ ] Apply blame/2 for raised exception modules other than KeyError, which are rejected today, passing a stacktrace only where blame/2 uses it.
	- [ ] Support raise/1 with an exception struct value, such as `raise %Overdrawn{}`, which native raise rejects as a non-binary message.
	- [ ] Match [head | tail] patterns directly on deep recursive Unicode results, which report EXN-PATTERN today; tests/project/unicode-grapheme-deep-walk uses hd/tl instead (id: 01a249abd35178e8a246ace6959cb1a2)
	- [ ] Infer catch payloads for a recursive call under its own try handler, which reports EXN-TYPE-UNRESOLVED today (id: 01a249abd3587050bb5e83d16c43d3b8)
	- [ ] Give UndefinedFunctionError a native message/1 so Exception.message/1 accepts it instead of reporting EXN-UNSUPPORTED (id: 01a249abd35e72dcb411b80125f9b3bc)
- [ ] Finish the remaining public Erlang `stdlib` contract after the Elixir standard-library milestone (deferred by owner 2026-12-02, prior evidence: docs/local/erlang-stdlib/progress.md, context: docs/plan_context/erlang-native-coverage.md).
- [ ] Use the existing Erlang abstract-code translator as a development probe while the independent Erlang frontend and OTP modules land (context: docs/plan_context/erlang-native-coverage.md).
	- [ ] Close the native gaps the oracle survey finds, adding each newly native function to the manifest (context: docs/plan_context/erlang-native-coverage.md).
		- [ ] Compile grapheme segmentation through unicode_util and unicode:characters_to_list/1,2 natively, which every `string` function needs.
		- [ ] Define erlang:binary_to_list/1 and erlang:apply/3 natively (maps:keys/1 and maps:remove/2 are native since r449).
		- [ ] Accept map keys and ordered comparisons over non-scalar layouts, and arithmetic on operands not proven to be integers, where the oracle needs them.
	- [ ] Implement remaining built-in functions reached by the corpus and upstream tests, including binary:match/2.
	- [ ] Add singleton atom types so a case clause on a literal atom narrows the remaining alternatives, which the EXN-CONFIG-MODULE build check needs before Phoenix qualification and which library idioms such as `case :os.getenv(name) do false -> default; value -> List.to_string(value) end` need (context: docs/plan_context/phoenix-application.md).
	- [ ] Support Erlang `catch` expressions, which need a native stacktrace value for errors.
	- [ ] Lower runtime-selected `erlang:error/1` reasons to their Elixir exceptions and retain the exact raw reason for `catch`, including mixed scalar and tuple replies passed through `IO.binwrite/2` (context: docs/plan_context/elixir-stdlib-dependencies.md).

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

- [ ] Close the measured twelve-CPU mailbox round-trip gap using checksum-verified samples against precompiled BEAM (context: benchmarks/README.md).
- [ ] Run the full suite and integrate unboxed literal keys in fused nested map updates, with focused correctness and matched integration-source benchmarks complete (context: docs/plan_context/runtime-optimization.md).
- [ ] Qualify indexed-map structural sharing with a stable flat update path, shared and unique updates, read and conversion costs, and separate promotion and demotion thresholds (context: docs/plan_context/runtime-optimization.md).
- [ ] Reverse uniquely owned list spines in place in :lists.reverse/1,2 and Enum.reverse/1, copying from the first shared cell on, with matched BEAM benchmarks, from the owner discussion of 2026-12-05 (context: docs/plan_context/runtime-optimization.md, id: 01a249abd3647712a35565424c6de174)
- [ ] Update uniquely owned tuples and maps in place, such as put_elem/3 and Map.put/3, reusing a value whose reference count is one, with matched BEAM benchmarks, from the owner discussion of 2026-12-05 (context: docs/plan_context/runtime-optimization.md, id: 01a249abd36a740d8842bf67b4970a84)
- [ ] Measure a hybrid list representation, VList-style shared buffers with constant-time cons and chunked indexing and reversal, against the cons list on matched workloads before adopting it, from the owner discussion of 2026-12-05 (context: docs/plan_context/runtime-optimization.md, id: 01a249abd370707ea99b81f7b583e2b8)
- [ ] Collect runtime-created atoms nobody references: keep compile-time atoms static, reference-count atoms created at run time with weak entries in the intern table, count only live atoms against the 1,048,576 limit, and document that to_existing_atom then fails for a dropped runtime atom; measure the cost of reference counts on atom copies, from the owner question of 2026-12-06 (context: docs/plan_context/runtime-optimization.md, id: 01a249c3eeef72e098cd7b42da02831f)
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
	- [ ] Track atom keys derived from external input, emit a build note for atom creation from such input, and support atom-word interpolation over runtime strings (owner question 2026-11-27 17:00 EST, context: docs/plan_context/map-key-taint.md).
	- [ ] Print maps with inspect/1,2 and in error messages in iteration order without sorting, and keep IO.inspect sorting map keys, per the owner: map order is unspecified, so printed order need not match Elixir's, but IO.inspect output is expected sorted (owner decision 2026-11-27 10:55 EST; record in docs/decisions/0006-map-hashing.md).

## Platform delivery

- [ ] M11: Verify the full acceptance matrix on each claimed platform and prepare the release evidence, runnable examples, and license report (on hold at owner request, 2026-11-26).
- [ ] Qualify `exn` delivery on Windows ARM64 with the pinned OTP frontend, hosted application builds, and a Windows ARM64 verifier (on hold at owner request, 2026-11-26).
