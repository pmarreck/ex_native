# PLAN

See [completed work](docs/PLAN_LOG.md) and [the compatibility matrix](docs/compatibility.md).

## M11

- [ ] Verify the full acceptance matrix on each claimed platform and prepare the release evidence, runnable examples, and license report (on hold at owner request, 2026-11-26).

## Future framework compatibility

- [ ] Compile and deploy a full Phoenix application, including a LiveView example, embedded templates, framework runtime dependencies, and packaged assets, with differential application tests and representative benchmarks (context: docs/plan_context/phoenix-application.md).
	- [x] Evaluate config/runtime.exs natively before the entry runs, the first diagnostic of the native Phoenix probe since r405, with one typed accumulator per literal key and Mix's deep merge into the application environment (context: docs/plan_context/phoenix-application.md; done 2026-11-27 07:10 EST; commit r411).
	- [ ] Give each actor its own process dictionary so actor builds can use Process.put/get and evaluate config/runtime.exs.
	- [x] Rerun the native Phoenix probe on r411 and take its next diagnostic. Answer: it passed config/runtime.exs and a frontend crash on Elixir's keyword-form receive, then its 578 MB frame exceeded the 512 MB limit, mostly idna_data:lookup/1 (context: docs/plan_context/phoenix-application.md; done 2026-11-27 07:55 EST; commit r414).
	- [x] Shrink frontend frames with a file table that spans name by index and without null end positions, frame protocol 2, 36% smaller on a sample (done 2026-11-27 08:00 EST; commit r414).
	- [ ] Rerun the native Phoenix probe with frame protocol 2 and take its next diagnostic.
- [ ] Translate Erlang abstract code from captured dependencies and OTP modules into the native exchange format, keeping native implementations only for BEAM built-in functions (owner decision 2026-11-27; context: docs/plan_context/phoenix-application.md).
	- [x] Translate Core Erlang into expanded Elixir definitions and verify the translation differentially against OTP modules and Erlang fixtures (done 2026-11-27 04:10 EST; commit r405).
	- [x] Capture Erlang dependency modules in project loading so reachability, pruning, and the exchange format include them, with a native differential test against an Erlang dependency (done 2026-11-27 04:40 EST; commit r406).
	- [x] Capture Elixir standard library and OTP functions the program reaches when no native adapter covers the call, with the compiler naming its adapters to the frontend (done 2026-11-27 05:40 EST; commit r407).
	- [x] Define the pure lists key, member, and reverse built-in functions in Erlang, checked against the BIFs, with BEAM's argument error reports (done 2026-11-27 06:20 EST; commit r409).
	- [x] Read environment variables natively through os:getenv/1 and typed System.get_env/1,2 and fetch_env/1 adapters, with BEAM's name errors and byte-wise decoding of non-UTF-8 values (done 2026-11-27 06:35 EST; commit r410).
	- [x] Support the process dictionary with literal keys in native programs, with typed cells shared with the application environment, and infer accumulator returns built with ++ and lists:reverse so Keyword.merge and Config's deep merge compile (done 2026-11-27 06:50 EST; commit r411).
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

## Platform delivery

- [ ] Qualify `exn` delivery on Windows ARM64 with the pinned OTP frontend, hosted application builds, and a Windows ARM64 verifier (on hold at owner request, 2026-11-26).
