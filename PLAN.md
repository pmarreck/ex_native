# PLAN

See [completed work](docs/PLAN_LOG.md) and [the compatibility matrix](docs/compatibility.md).

## M11

- [ ] Verify the full acceptance matrix on each claimed platform and prepare the release evidence, runnable examples, and license report (on hold at owner request, 2026-11-26).

## Future framework compatibility

- [ ] Compile and deploy a full Phoenix application, including a LiveView example, embedded templates, framework runtime dependencies, and packaged assets, with differential application tests and representative benchmarks (context: docs/plan_context/phoenix-application.md).
	- [x] Rescue exception structs raised with erlang:error/1, by class and with class-less bindings, binding the struct with its typed fields, and give Exception.message/1 the module's message/1 when it returns a binary without raising (owner priority 2026-11-27 10:15 EST; done 2026-11-27 10:20 EST; commit r417).
	- [ ] Bind exception structs in catch :error clauses, and rescue bindings of a class the protected code raises both as a struct and natively.
	- [ ] Give Exception.message/1 a message/1 that may raise or return a non-binary, describing the failure as Exception.message/1 does.
	- [ ] Give each actor its own process dictionary so actor builds can use Process.put/get and evaluate config/runtime.exs.
	- [x] Rerun the native Phoenix probe with frame protocol 2 and take its next diagnostic. Answer: the 149 MB frame decodes, and analysis stops at Kernel.struct!/2 calling __struct__/1 on a module parameter, reached from Keyword.fetch!/2 raising KeyError (done 2026-11-27 08:10 EST; commit r415).
	- [x] Resolve calls through module parameters when every call passes a literal module, directly or forwarded, for Elixir and translated Erlang (done 2026-11-27 08:25 EST; commit r415).
	- [x] Compile the KeyError path from Keyword.fetch!/2: literal `raise Module, fields`, `Module.exception/1`, and `Kernel.struct!/2` calls build the struct directly, and erlang:error/1 reports exception structs natively (done 2026-11-27 10:05 EST; commit r417).
	- [ ] Rerun the native Phoenix probe on r417 and take its next diagnostic.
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
	- [ ] Fail the suite when generated Rust or the runtime calls a platform float function such as f64::sin or f64::powf instead of libm, enforcing docs/decisions/0007-portable-math.md (owner decision 2026-11-27 10:10 EST).
	- [x] Should native map hashing favor speed or resistance to hash flooding? Answer: keep the randomized hash keyed by a per-process secret for flood resistance, and make it as fast as possible (owner decision 2026-11-27 09:15 EST, recorded in docs/decisions/0006-map-hashing.md; optimization pass 4's fixed unkeyed hash is not accepted).
	- [ ] Make keyed map hashing as fast as possible: one per-process secret instead of a seed per map, no hashing for maps of up to 16 entries, and SipHash for every key, since iteration order reveals hash order (optimization passes 5 and 6; decision: docs/decisions/0006-map-hashing.md).
	- [x] Should native maps iterate in BEAM's order? Answer: No. Elixir and Erlang leave map order unspecified, and BEAM's own order is an implementation detail (OTP 28 orders atom keys of small maps by when each atom was created); native maps use whatever order is fastest, such as insertion order, guarantee nothing, and never sort to imitate BEAM (owner decision 2026-11-27 10:05 EST; commit r417).

## Platform delivery

- [ ] Qualify `exn` delivery on Windows ARM64 with the pinned OTP frontend, hosted application builds, and a Windows ARM64 verifier (on hold at owner request, 2026-11-26).
