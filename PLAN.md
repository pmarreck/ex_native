# PLAN

See [completed work](docs/PLAN_LOG.md) and [the compatibility matrix](docs/compatibility.md).

## M11

- [ ] Verify the full acceptance matrix on each claimed platform and prepare the release evidence, runnable examples, and license report (on hold at owner request, 2026-11-26).

## Independent implementation

- [ ] Ship no original Elixir or Erlang code, with Elixir's and OTP's test suites and pinned BEAM verifying behavior, standard library first (owner decision 2026-11-27 13:00 EST; context: docs/decisions/0010-independent-implementation.md).
	- [x] Count what the project fixtures take from original Elixir or Erlang code: reached library functions and macro-injected definitions by source, from the reachability evidence, reported by the project check and printed by ./test (context: docs/plan_context/original-code-measure.md; done 2026-11-27 14:45 EST; commit r421).
	- [ ] Extend the original-code measure to the Phoenix probe, whose analysis does not finish yet, and to expressions that Elixir's own macros inject, counted by the compiler tracer per enclosing definition, then fail the suite when a total that reached zero rises, and remove the coverage caveat that tests/original-code/measure.sh prints.
	- [ ] Add ExNative's own standard library: a source tree of our own Elixir modules compiled with precedence over library capture, verified against Elixir's and OTP's test suites, replacing captured modules in order of reach and disabling each captured module once replaced.
	- [x] Note each macro module whose code a build runs: a compiler tracer passed to the in-process mix compile counts expansions of macros outside Elixir's own applications, and the frontend reports them as an EXN-MACROS info diagnostic, so --diagnostics json stays JSON; a build with nothing to compile runs none and has no note (done 2026-11-27 14:45 EST; commit r421).
	- [ ] Write ExNative's own frontend in Rust: a tokenizer and parser checked against Code.string_to_quoted/2 on a corpus, then a macro expander with our own Kernel and a compile-time evaluator for user and dependency macros.
	- [ ] Write ExNative's own Erlang frontend for third-party Erlang dependencies such as cowboy, ranch, and telemetry.
	- [ ] Precompile the runtime's non-generic parts once into a cached static library, linked with link-time optimization, to cut per-program build time.
- [ ] Embed a build manifest in every executable, with the compiler revision, each resolved setting and its source, runtime alternatives, features, and map hash decisions, and add exn inspect to print it, with no paths or user names (owner request 2026-11-27 14:55 EST; context: docs/plan_context/build-manifest.md).

## Future framework compatibility

- [ ] Compile and deploy a full Phoenix application, including a LiveView example, embedded templates, framework runtime dependencies, and packaged assets, with differential application tests and representative benchmarks (context: docs/plan_context/phoenix-application.md).
	- [x] When a native build reaches an operation that needs processes, such as spawning, sending, receiving, self/0, or a gen_server or application controller call, report that the program needs the actor target, naming the operation and its call path and suggesting --actor, instead of a missing-definition error (owner request 2026-11-27 10:50 EST; done 2026-11-27 11:45 EST; commit r418).
	- [x] Run the Phoenix probe with the actor target, since a Phoenix server needs processes, and take its next diagnostic. Answer: it stops at the KeyError struct Keyword.fetch!/2 raises, because actor builds rejected exception structs (context: docs/plan_context/phoenix-application.md; done 2026-11-27 11:45 EST; commit r418).
	- [x] Raise, report, and rescue exception structs in actor builds: a process killed by one exits with {exception, stacktrace}, and the message is computed when raising, where message/1 provably cannot raise (done 2026-11-27 13:20 EST; commit r419).
	- [x] Rerun the actor-target Phoenix probe with exception structs supported. Answer: it passes Keyword.fetch!/2 and Keyword.validate!/2 and stops at gen_server:call/3 under the application controller, since actor builds have no GenServer (context: docs/plan_context/phoenix-application.md; done 2026-11-27 13:20 EST; commit r419).
	- [ ] Evaluate config/runtime.exs in actor builds, which needs the per-actor process dictionary.
	- [x] Rescue exception structs raised with erlang:error/1, by class and with class-less bindings, binding the struct with its typed fields, and give Exception.message/1 the module's message/1 when it returns a binary without raising (owner priority 2026-11-27 10:15 EST; done 2026-11-27 10:20 EST; commit r417).
	- [ ] Bind exception structs in catch :error clauses, and rescue bindings of a class the protected code raises both as a struct and natively.
	- [ ] Give Exception.message/1 a message/1 that may raise or return a non-binary, describing the failure as Exception.message/1 does.
	- [ ] Give each actor its own process dictionary so actor builds can use Process.put/get and evaluate config/runtime.exs.
	- [x] Rerun the native Phoenix probe on r417 and take its next diagnostic. Answer: it passed Keyword.fetch!/2 and stopped in Keyword.validate!/2, where code after an always-raising case was still typed; with calls and statements after an always-raising expression no longer lowered, Application.ensure_all_started/2 reaches OTP's application controller through gen_server:call/3 (context: docs/plan_context/phoenix-application.md; done 2026-11-27 11:45 EST; commit r418).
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
		- [x] Lower erlang:error/2 with an argument list, which OTP uses for badarg, as Elixir reports it: badarg as the argument error, other reasons as erlang:error/1 when the arguments have no effects; with node/0,1, pruning of clauses after one whose guards the argument types prove, and translation of Core Erlang's single-clause and unused-value receive loops and raw_raise for Erlang dependencies (done 2026-11-27 14:10 EST; commit r420).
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
	- [x] Implement the configuration layers of docs/decisions/0009-configuration.md for the target: argument, EXN_TARGET, the project exnative.json beside mix.exs or a single source file, the global config.json under EXN_CONFIG_DIR, XDG_CONFIG_HOME, HOME, or APPDATA, --save/--persist and --save-global/--persist-global with atomic writes that keep unknown keys, and exn config/configs in text and JSON (done 2026-11-27 15:50 EST; commit r422).
	- [ ] Resolve prefer through the configuration layers when the runtime alternatives registry lands, through its resolve seam between the environment and the default, and add map-order with the decision 0006 representations.
	- [ ] Decide the pooled list cell allocator by docs/decisions/0008-unsafe-code.md: a safe version, both benchmarked, the losing version compiled behind a non-default generated-program feature, unsafe-list-cell or safe-list-cell, selected by --prefer-safe or --prefer-unsafe and EXN_PREFER, with the configuration layers of docs/decisions/0009-configuration.md, over each pair's measured default, with the whole suite run under each option by ./test and the Nix checks, each run's duration reported and recorded beside the benchmarks, and the benchmark harness taking the option (owner: whole suite both ways, 2026-11-27 11:40 EST; delegated to the optimization agent 2026-11-27 11:05 EST; feature-gate refinement 11:31 EST; options 11:35 EST).
	- [ ] Can native sorts beat BEAM's merge sort by sorting in place? Answer: Yes; compile Enum.sort/1,2, Enum.sort_by/2,3, and lists:sort/1,2 to Rust slice sorts, stable where equal elements are distinguishable or a function decides order, unstable where they are not, in place when the list is uniquely owned, keeping the translated merge sort for comparators with side effects and never panicking on a non-total comparator (owner question 2026-11-27 10:56 EST; context: docs/plan_context/native-sorting.md).
	- [ ] Fail the suite when generated Rust or the runtime calls a platform float function such as f64::sin or f64::powf instead of libm, enforcing docs/decisions/0007-portable-math.md (owner decision 2026-11-27 10:10 EST).
	- [ ] Make keyed map hashing as fast as possible: one per-process secret instead of a seed per map, no hashing for maps of up to 16 entries, and SipHash for every key, since iteration order reveals hash order (optimization passes 5 and 6; decision: docs/decisions/0006-map-hashing.md).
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
