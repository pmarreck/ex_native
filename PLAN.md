# PLAN

See [completed work](docs/PLAN_LOG.md) and [the compatibility matrix](docs/compatibility.md).

## M11

- [ ] Verify the full acceptance matrix on each claimed platform and prepare the release evidence, runnable examples, and license report (on hold at owner request, 2026-11-26).

## Future framework compatibility

- [ ] Compile and deploy a full Phoenix application, including a LiveView example, embedded templates, framework runtime dependencies, and packaged assets, with differential application tests and representative benchmarks (context: docs/plan_context/phoenix-application.md).
	- [x] When a native build reaches an operation that needs processes, such as spawning, sending, receiving, self/0, or a gen_server or application controller call, report that the program needs the actor target, naming the operation and its call path and suggesting --actor, instead of a missing-definition error (owner request 2026-11-27 10:50 EST; done 2026-11-27 11:45 EST; commit r418).
	- [x] Run the Phoenix probe with the actor target, since a Phoenix server needs processes, and take its next diagnostic. Answer: it stops at the KeyError struct Keyword.fetch!/2 raises, because actor builds rejected exception structs (context: docs/plan_context/phoenix-application.md; done 2026-11-27 11:45 EST; commit r418).
	- [ ] Support in actor builds what tonight's work supports only natively: raising, reporting, and rescuing exception structs, and evaluating config/runtime.exs, which needs the per-actor process dictionary below.
	- [x] Rescue exception structs raised with erlang:error/1, by class and with class-less bindings, binding the struct with its typed fields, and give Exception.message/1 the module's message/1 when it returns a binary without raising (owner priority 2026-11-27 10:15 EST; done 2026-11-27 10:20 EST; commit r417).
	- [ ] Bind exception structs in catch :error clauses, and rescue bindings of a class the protected code raises both as a struct and natively.
	- [ ] Give Exception.message/1 a message/1 that may raise or return a non-binary, describing the failure as Exception.message/1 does.
	- [ ] Give each actor its own process dictionary so actor builds can use Process.put/get and evaluate config/runtime.exs.
	- [x] Compile the KeyError path from Keyword.fetch!/2: literal `raise Module, fields`, `Module.exception/1`, and `Kernel.struct!/2` calls build the struct directly, and erlang:error/1 reports exception structs natively (done 2026-11-27 10:05 EST; commit r417).
	- [x] Rerun the native Phoenix probe on r417 and take its next diagnostic. Answer: it passed Keyword.fetch!/2 and stopped in Keyword.validate!/2, where code after an always-raising case was still typed; with calls and statements after an always-raising expression no longer lowered, Application.ensure_all_started/2 reaches OTP's application controller through gen_server:call/3 (context: docs/plan_context/phoenix-application.md; done 2026-11-27 11:45 EST; commit r418).
	- [ ] Start OTP applications natively: Application.ensure_all_started/1,2 calls the application controller through gen_server:call/3, so the actor runtime needs an application controller that loads each application's specification and starts its callback module in dependency order (context: docs/plan_context/phoenix-application.md).
	- [x] Fix native reports of exception structs passed to erlang:error/1, which printed `** (ErlangError) Erlang error: %Overdrawn{...}`: KeyError uses the native KeyError report and other exceptions their module's message/1, called when the error is reported; maps that may be exceptions are rejected (owner request 2026-11-27) (done 2026-11-27 10:05 EST; commit r417).
	- [ ] Apply blame/2 for raised exception modules other than KeyError, which are rejected today, passing a stacktrace only where blame/2 uses it.
	- [ ] Support raise/1 with an exception struct value, such as `raise %Overdrawn{}`, which native raise rejects as a non-binary message.
	- [x] Fix native KeyError reports, which omitted the `Did you mean:` hints KeyError.blame/2 adds at top level, for map dot access and raised KeyError structs, with OTP's Jaro similarity over grapheme clusters; error messages also show keyword lists in keyword form (owner request 2026-11-27) (done 2026-11-27 10:05 EST; commit r417).
- [ ] Translate Erlang abstract code from captured dependencies and OTP modules into the native exchange format, keeping native implementations only for BEAM built-in functions (owner decision 2026-11-27; context: docs/plan_context/phoenix-application.md).
	- [x] Compile the Erlang translation oracle corpus natively and compare each function's results with BEAM. Answer: 62 of 157 functions compile natively and match BEAM after fixing keyword-list inspection the comparison found (context: docs/plan_context/erlang-native-coverage.md) (done 2026-11-27 10:05 EST; commit r416).
	- [x] Keep a manifest of the oracle functions that compile natively and match BEAM, checked by ./test as `erlangNative`, so native Erlang coverage cannot shrink silently (done 2026-11-27 10:05 EST; commit r416).
	- [ ] Close the native gaps the oracle survey finds, adding each newly native function to the manifest (context: docs/plan_context/erlang-native-coverage.md).
		- [ ] Lower erlang:error/2 with an argument list, which OTP uses for badarg, as Elixir reports it.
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
	- [ ] Implement docs/decisions/0009-configuration.md: prefer and target settings resolved from arguments, EXN_PREFER and EXN_TARGET, a project exnative.json beside mix.exs or a single source file, and a global config.json under EXN_CONFIG_DIR or the platform default, with --save/--persist writing the project file, --save-global/--persist-global writing the global file, and exn config/configs showing values, sources, and paths (owner request 2026-11-27 11:45 EST, save targets 11:50 EST; main session).
	- [ ] Decide the pooled list cell allocator by docs/decisions/0008-unsafe-code.md: a safe version, both benchmarked, the losing version compiled behind a non-default generated-program feature, unsafe-list-cell or safe-list-cell, selected by --prefer-safe or --prefer-unsafe and EXN_PREFER, with the configuration layers of docs/decisions/0009-configuration.md, over each pair's measured default, with the whole suite run under each option by ./test and the Nix checks, each run's duration reported and recorded beside the benchmarks, and the benchmark harness taking the option (owner: whole suite both ways, 2026-11-27 11:40 EST; delegated to the optimization agent 2026-11-27 11:05 EST; feature-gate refinement 11:31 EST; options 11:35 EST).
	- [ ] Can native sorts beat BEAM's merge sort by sorting in place? Answer: Yes; compile Enum.sort/1,2, Enum.sort_by/2,3, and lists:sort/1,2 to Rust slice sorts, stable where equal elements are distinguishable or a function decides order, unstable where they are not, in place when the list is uniquely owned, keeping the translated merge sort for comparators with side effects and never panicking on a non-total comparator (owner question 2026-11-27 10:56 EST; context: docs/plan_context/native-sorting.md).
	- [ ] Fail the suite when generated Rust or the runtime calls a platform float function such as f64::sin or f64::powf instead of libm, enforcing docs/decisions/0007-portable-math.md (owner decision 2026-11-27 10:10 EST).
	- [ ] Make keyed map hashing as fast as possible: one per-process secret instead of a seed per map, no hashing for maps of up to 16 entries, and SipHash for every key, since iteration order reveals hash order (optimization passes 5 and 6; decision: docs/decisions/0006-map-hashing.md).
	- [x] Should native maps iterate in BEAM's order? Answer: No. Elixir and Erlang leave map order unspecified, and BEAM's own order is an implementation detail (OTP 28 orders atom keys of small maps by when each atom was created); native maps use whatever order is fastest, such as insertion order, guarantee nothing, and never sort to imitate BEAM (owner decision 2026-11-27 10:05 EST; commit r417).
	- [ ] Print maps with inspect/1,2 and in error messages in iteration order without sorting, and keep IO.inspect sorting map keys, per the owner: map order is unspecified, so printed order need not match Elixir's, but IO.inspect output is expected sorted (owner decision 2026-11-27 10:55 EST; record in docs/decisions/0006-map-hashing.md).

## Platform delivery

- [ ] Qualify `exn` delivery on Windows ARM64 with the pinned OTP frontend, hosted application builds, and a Windows ARM64 verifier (on hold at owner request, 2026-11-26).
