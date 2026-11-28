# PLAN log

Completed PLAN.md items retired by plan-retire, oldest retirement first.

## Retired 2026-11-23

- [x] [M0] Lock and qualify the linux-amd64 Nix toolchain and bootstrap test entry point (done 2026-11-23 13:00 EST, commit 392abcf).
- [x] [M0] Verify explicit Rust tail transfers, incompatible signatures, and the bounded-stack dispatcher (done 2026-11-23 13:00 EST, commit 392abcf).
- [x] [M0] Verify Elixir capture of lexical expansion, generated definitions, hygiene, and source metadata (done 2026-11-23 13:00 EST, commit 392abcf).
- [x] [M0] Build isolated generated application packages and verify dependency exclusions against positive controls and a handwritten size baseline (done 2026-11-23 13:00 EST, commit 392abcf).
- [x] [M0] Record M0 results and architecture decisions for frontend capture, errors, actor root lifecycle, and regex (done 2026-11-23 13:00 EST, commit 392abcf).
- [x] [M1] Test and implement the framed frontend exchange and source diagnostics for the hello-world subset (done 2026-11-23 19:28 EST, commit 15ffec2).
- [x] [M1] Normalize literals and direct calls to IR, lower reachable `IO.puts/1`, and build the inspected application through Nix (done 2026-11-23 19:28 EST, commit 15ffec2).
- [x] [M1] Qualify the source-driven hello executable against Elixir, unreachable-code controls, and the M0 baseline (done 2026-11-23 19:28 EST, commit 2bb073f).
- [x] [M2] Derive numeric boundary and error fixtures from the pinned Elixir tests and verify their oracle results (done 2026-11-23 20:03 EST, commit 189d6fd).
- [x] [M2] Implement checked integer promotion through `ibig` and verify that bounded native arithmetic can omit it (done 2026-11-23 20:03 EST, commit 189d6fd).

## Retired 2026-11-24

- [x] [M2] Qualify additional native type contracts and unresolved boundary diagnostics for G02 (done 2026-11-24 00:24 EST, commit f52b588).
- [x] [M2] Extend G03 coverage to integer radix parsing and formatting (done 2026-11-24 00:21 EST, commit d0a68ac).
- [x] [M5] Extend runtime bitstring construction to float and UTF segments and qualify their errors (done 2026-11-24 02:42 EST, commit e06be0a).
- [x] [M4] Extend recursive return inference and qualify retained state and indirect tail transfers.
- [x] [M2] Support `non_neg_integer()` contracts and qualify the integer-power example (done 2026-11-24 18:08 EST, commit fd513c2).
- [x] [M3] Lower `ArgumentError.exception/1` for the numbers-to-words example (done 2026-11-24 18:18 EST, commit 6c067ea).
- [x] [M3] Lower `:erlang.fun_info/2` for `:arity` on supported closures (done 2026-11-24 18:18 EST, commit 6c067ea).
- [x] [M4] Support non-tail recursion and qualify factorial, Damerau-Levenshtein, and the fixed-point combinator (done 2026-11-24 18:24 EST, commit b3db857).
- [x] [M6] Lower `Enum.find_index/2` and `Enum.split_with/2` on typed lists, and qualify quicksort (done 2026-11-24 18:46 EST, commit cb587f2).
- [x] [M4] Qualify the original collection-division snippet with runtime bucket counts and values (done 2026-11-24 18:53 EST, commit 08fa636).
- [x] [M6] Traverse unions of compatible proper list layouts in comprehensions and `Enum` callbacks (done 2026-11-24 18:53 EST, commit 08fa636).
- [x] [M4] Qualify matrix transpose and the distance-one edit generator with runtime inputs (done 2026-11-24 18:59 EST, commit ddb785a).
- [x] [M6] Qualify the original printable-binary codec and its invalid-character errors (done 2026-11-24 19:07 EST, commit 6d4742e).
- [x] [M6] Join typed proper lists through `String.Chars` and verify mapper and conversion order (done 2026-11-24 19:14 EST, commit 2169f18).
- [x] [M6] Lower binary-delimited `String.split/2,3` with part limits, trimming, and empty-delimiter grapheme handling (done 2026-11-24 19:22 EST, commit f1bfb99).
- [x] [M5] Lower `Regex.replace/3` with binary replacements and qualify RPN text cleanup (done 2026-11-24 19:38 EST, commit 61cabf3).
- [x] [M6] Lower regex-delimited `String.split/2,3` with part limits and trimming (done 2026-11-24 19:42 EST, commit 1aa2750).
- [x] [M6] Qualify the original Sparkline with float parsing, rounding, and typed list extrema (done 2026-11-24 19:48 EST, commit 5516a22).
- [x] [M6] Lower regex scans and typed `Map.new/2` and qualify XML attribute extraction (done 2026-11-24 19:56 EST, commit e6fa1f7).
- [x] [M6] Qualify binary prefix matching and replacement with byte slices and argument order (done 2026-11-24 20:02 EST, commit 723709b).
- [x] [M6] Lower lazy `Stream.iterate/2` through `Enum.take/2` and `Enum.fetch/2` and qualify streaming Fibonacci (done 2026-11-24 20:10 EST, commit c10f866).
- [x] [M6] Lower lazy `Stream.resource/3` through `Enum.take/2` and `Enum.fetch/2`, and verify early termination and resource cleanup against Elixir with the Halton example. Verified in d80cfa5.
- [x] [M8] Lower the actor entry and cooperative process primitives, then qualify selective receive, timeouts, and root shutdown. Verified through 397fc88.
- [x] [BEAM interoperability] Qualify a BEAM-supervised ExNative worker using framed ETF requests and replies with typed payloads. Verified with the signed 64-bit worker and supervisor restart fixture.
- [x] [BEAM interoperability] Round-trip BEAM PIDs and closures as opaque ETF values alongside transformed native data, including nested fields and verification on the originating BEAM.
- [x] [M9] Implement local references, PID liveness, process registration, and registered sends with differential and concurrent-claim tests.
- [x] [M9] Implement actor links, monitors, typed exit signals, and trapped exits.
- [x] [BEAM interoperability] Exchange typed binary payloads over ETF while preserving opaque BEAM values.
- [x] [Upstream Elixir tests] Run selected pinned Elixir suites against the supported subset, fix in-scope failures, and retain the upstream cases as regressions.
- [x] [M3] Lower `:erlang.apply/2` on typed argument lists and qualify functional FizzBuzz currying.
- [x] [BEAM interoperability] Exchange typed arbitrary-precision integers over ETF while preserving opaque BEAM values.
- [x] [M5] Qualify regex function replacements, replacement options, and match-limit diagnostics.
- [x] [C interoperability] Import scalar C prototypes, link reached symbols and static archives, and qualify conversions against musl C fixtures.
- [x] [M4] Stabilize recursive argument and result layouts for RLE.
- [x] [BEAM interoperability] Exchange typed atoms over ETF without runtime atom interning.
- [x] [C interoperability] Borrow Elixir binaries for C pointer-plus-length arguments and qualify against a musl fixture.
- [x] [M9] Qualify typed explicit raises and uncaught throws with the originating source frame in actor exit notifications.

## Retired 2026-11-25

- [x] [BEAM interoperability] Extend typed ETF payloads to tuples, lists, and maps.
- [x] [M5] Qualify grapheme indexing, splitting, and slicing against selected pinned Elixir String tests.
- [x] [M9] Preserve supported non-tail caller frames in typed actor exit notifications.
- [x] [M10] Implement supervised child lifecycles, restart policies, all three strategies, intensity windows, and escalation.
- [x] [M10] Qualify a request-and-reply service with monitored failure, restart, and cooperative shutdown under G10.
- [x] [M6] Preserve literal atom-key map layouts in patterns and qualify the original regex exercise.
- [x] [M6] Compile the original map-based maze and verify seeded output, topology, startup, and traversal time.
- [x] [M7] Reduce large shared-map update costs and remeasure the original seeded maze against Elixir.
- [x] [C interoperability] Pass and return named C structs with scalar fields and fixed arrays, and qualify their ABI against musl.
- [x] [M5] Qualify Unicode grapheme operations and the admitted built-in sigils including regex and ISO calendar literals.
- [x] [M7] Extend fixed-point pruning qualification to additional dispatch and typed runtime layouts, and verify binary size and startup time on representative workloads.
- [x] [M7] Beat pinned Elixir’s steady-state maze traversal time with an allocation-optimized native profile.
- [x] [C interoperability] Extend C declarations to standalone borrowed arrays and owned handles with explicit cleanup.
- [x] [M6] Lower lazy Stream.unfold/2 for typed states and qualify the original Fibonacci example.
- [x] [M7] Reduce allocation overhead in the small profile and remeasure the original seeded maze.
- [x] [M9] Preserve anonymous function frame identities when the compiled BEAM metadata provides a unique candidate per parent and captured arity.
- [x] [M3] Fix anonymous struct patterns and preserve bound WithClauseError terms found by the pinned Kernel.WithTest suite.
- [x] [M5] Support finite atom domains in interpolated word sigils.
- [x] [C interoperability] Support scoped synchronous C callbacks with explicit lifetimes and verified thread behavior.
- [x] [C interoperability] Support declared shared libraries in a loader-enabled build profile and verify symbol resolution and loader errors.
- [x] [M6] Stabilize recursive nested list results and qualify numbers-to-words.
- [x] [M9] Verify actor failure isolation and lifecycle races against Elixir under G09.
- [x] [M6] Stabilize variable-length improper lists and qualify their remaining operations.
- [x] [M6] Stabilize recursive result layouts in `Xml.element/2` and qualify the original XML parser. (done 2026-11-25 06:48 EST, commit fca3117)
- [x] [M6] Survey the remaining Elixir snippets and add differential coverage for compilable workloads. The 57-file survey and its last differential fixtures are recorded in the compatibility report at `8a87bf7`.
- [x] [Test and build tooling] Replace all Python test runners and build helpers, use Bash for CLI checks, and verify the complete Nix suite with no direct Python dependency (done 2026-11-25 11:59 EST; commit b6d0d01).
- [x] [Script entry points] Infer a unique public `main/0`, support a trailing static script entry call, and document the `.exs` and `.exn` source conventions (done 2026-11-25 12:15 EST; commit e8f68a4).
- [x] [Benchmarking] Add `./bm` for median time to first output and warmed math, binary and string, and actor comparisons against pinned Elixir (done 2026-11-25 12:18 EST; commit e8f68a4).
- [x] [Numeric portability] Implement reached OTP `:math` functions with a pinned backend, verify cross-libc and cross-architecture output bits, and compare accuracy and errors with independent oracles. (done 2026-11-25 18:42 EST, commit 18d0923)
- [x] [Numeric portability] Publish a runnable Elixir example and measured TSV demonstrating transcendental output differences in stock glibc and musl OTP builds. (done 2026-11-25 18:42 EST, commit 18d0923)
- [x] [Portable builds] Make the shipped `exn` compiler, application build pipeline, and generated executables independent of Nix and its store. (done 2026-11-25 19:42 EST, commit b7df854, Linux amd64 SDK)
- [x] [Networking and benchmarking] Implement and qualify actor `:gen_tcp` sockets, including the passive binary operations needed to serve HTTP (context: docs/plan_context/networking-and-benchmarks.md). (done 2026-11-25 19:54 EST, commit 52a49e4, passive IPv4 raw binary)
- [x] [Networking and benchmarking] Implement and qualify actor `:gen_udp` sockets against pinned Elixir. Passive IPv4 binary datagrams matched pinned OTP on Linux amd64 with one and four workers (done 2026-11-25 20:16 EST; commit fdb5b3a).
- [x] [Networking and benchmarking] Qualify an ExNative HTTP workload and compare it with an equivalent Phoenix endpoint under the same client and server limits. The sequential loopback comparison verified every timed response and recorded startup, throughput, and latency (done 2026-11-25 20:47 EST; commit 62dc076).
- [x] [Platform delivery] Add native application output for the supported desktop and server platforms, and define and qualify a WebAssembly application target. (done 2026-11-25 21:32 EST; commit 240835a)
- [x] [Platform delivery] Deliver Linux AMD64 and ARM64 SDKs and qualify offline application builds, including a full ARM64 Linux guest (done 2026-11-25 23:34 EST; commit fcf01c3).

## Retired 2026-11-26

- [x] [M3] Extend M3 control flow to nested binding expressions, closures, and exception handling. The canonical suite and five focused comparisons verified earlier bindings, closure captures, cross-module defaults, and exception cleanup (done 2026-11-26 01:01 EST, commit 21855e8).
- [x] [M3] Extend structural matching and guard narrowing across multiple compatible shapes and complete source errors. The full suite and pinned shape comparisons verified nested maps and structs, exact keys, and alias narrowing (done 2026-11-26 01:14 EST, commit 54eab76).
- [x] [M6] Resolve custom `Enumerable` and `Collectable` implementations through reachable functions and cleanup, and qualify remaining collector and accumulator types. The full suite verified the declared finite protocol dispatch, comprehension options, and cleanup paths (done 2026-11-26 01:16 EST, commit 198c86f).
- [x] [M6] Extend `Kernel.inspect/1` to remaining typed values and native protocol implementations. The full suite verified documented typed values, custom documents, and literal nesting modes (done 2026-11-26 01:16 EST, commit f849f4d).
- [x] [Platform delivery] Complete macOS ARM64 and WebAssembly compiler delivery qualification. The r349 Mac SDK built with system tools, and the host-assisted WASI compiler completed its offline application workflow (done 2026-11-26 02:20 EST, commit 8bc6904).
- [x] [Networking and benchmarking] After scoped compatibility, benchmark representative workloads against pinned Elixir under matched conditions, then profile and optimize prime counting, binary record decoding, and mailbox round trips. Two matched runs verified 270 launches each and established prime parity, faster Mandelbrot, and substantially improved record decoding and multicore mailbox throughput (done 2026-11-26 02:40 EST, commit dc499f8).
- [x] [README] After scoped compatibility and benchmark-guided optimization, document verified scope, usage, delivery, measured performance, reproduction commands, advantages, tradeoffs, and the MIT license in `README.md`. The examples were run on the canonical build, the links were checked, and platform and benchmark claims were independently reviewed (done 2026-11-26 02:50 EST, commit ad4dcb9).
- [x] [M3] Match or improve pinned Elixir diagnostics in the supported subset, including exception messages, argument values, failed clauses and guards, and source locations (context: docs/plan_context/diagnostics.md). The scoped checks cover exception classes, operands, failed guarded clauses, and filenames fixed at compilation. The linked scope records profile choices and other diagnostic boundaries (done 2026-11-26 05:13 EST, commit 2ac91d0).
- [x] [M9] Extend actor exit reasons to other source exceptions and resolve ambiguous anonymous function frame identities. The supported reasons carry pinned payloads, proven closure names, and compiled filenames on ordinary named frames (done 2026-11-26 05:13 EST, commit 2ac91d0).
- [x] [Platform delivery] Qualify `exn` delivery on Windows AMD64. The relocated `r387-2ac91d` SDK built and ran native and actor applications on Windows 10 AMD64 without Nix.

## Retired 2026-11-27

- [x] [Future framework compatibility › Translate Erlang abstract code from captured dependencies an…] Translate Core Erlang into expanded Elixir definitions and verify the translation differentially against OTP modules and Erlang fixtures (done 2026-11-27 04:10 EST; commit r405).
- [x] [Future framework compatibility › Translate Erlang abstract code from captured dependencies an…] Capture Erlang dependency modules in project loading so reachability, pruning, and the exchange format include them, with a native differential test against an Erlang dependency (done 2026-11-27 04:40 EST; commit r406).
- [x] [Future framework compatibility › Translate Erlang abstract code from captured dependencies an…] Capture Elixir standard library and OTP functions the program reaches when no native adapter covers the call, with the compiler naming its adapters to the frontend (done 2026-11-27 05:40 EST; commit r407).
- [x] [Future framework compatibility › Translate Erlang abstract code from captured dependencies an…] Define the pure lists key, member, and reverse built-in functions in Erlang, checked against the BIFs, with BEAM's argument error reports (done 2026-11-27 06:20 EST; commit r409).
- [x] [Future framework compatibility › Compile and deploy a full Phoenix application, including a L…] Evaluate config/runtime.exs natively before the entry runs, the first diagnostic of the native Phoenix probe since r405, with one typed accumulator per literal key and Mix's deep merge into the application environment (context: docs/plan_context/phoenix-application.md; done 2026-11-27 07:10 EST; commit r411).
- [x] [Future framework compatibility › Compile and deploy a full Phoenix application, including a L…] Rerun the native Phoenix probe on r411 and take its next diagnostic. Answer: it passed config/runtime.exs and a frontend crash on Elixir's keyword-form receive, then its 578 MB frame exceeded the 512 MB limit, mostly idna_data:lookup/1 (context: docs/plan_context/phoenix-application.md; done 2026-11-27 07:55 EST; commit r414).
- [x] [Future framework compatibility › Compile and deploy a full Phoenix application, including a L…] Shrink frontend frames with a file table that spans name by index and without null end positions, frame protocol 2, 36% smaller on a sample (done 2026-11-27 08:00 EST; commit r414).
- [x] [Future framework compatibility › Translate Erlang abstract code from captured dependencies an…] Read environment variables natively through os:getenv/1 and typed System.get_env/1,2 and fetch_env/1 adapters, with BEAM's name errors and byte-wise decoding of non-UTF-8 values (done 2026-11-27 06:35 EST; commit r410).
- [x] [Future framework compatibility › Translate Erlang abstract code from captured dependencies an…] Support the process dictionary with literal keys in native programs, with typed cells shared with the application environment, and infer accumulator returns built with ++ and lists:reverse so Keyword.merge and Config's deep merge compile (done 2026-11-27 06:50 EST; commit r411).
- [x] [Future framework compatibility › Compile and deploy a full Phoenix application, including a L…] Rerun the native Phoenix probe with frame protocol 2 and take its next diagnostic. Answer: the 149 MB frame decodes, and analysis stops at Kernel.struct!/2 calling __struct__/1 on a module parameter, reached from Keyword.fetch!/2 raising KeyError (done 2026-11-27 08:10 EST; commit r415).
- [x] [Future framework compatibility › Compile and deploy a full Phoenix application, including a L…] Resolve calls through module parameters when every call passes a literal module, directly or forwarded, for Elixir and translated Erlang (done 2026-11-27 08:25 EST; commit r415).
- [x] [Future runtime performance › Raise runtime performance beyond pinned Elixir with math and…] Should native map hashing favor speed or resistance to hash flooding? Answer: keep the randomized hash keyed by a per-process secret for flood resistance, and make it as fast as possible (owner decision 2026-11-27 09:15 EST, recorded in docs/decisions/0006-map-hashing.md; optimization pass 4's fixed unkeyed hash is not accepted).
- [x] [Future framework compatibility › Compile and deploy a full Phoenix application, including a L…] Compile the KeyError path from Keyword.fetch!/2: literal `raise Module, fields`, `Module.exception/1`, and `Kernel.struct!/2` calls build the struct directly, and erlang:error/1 reports exception structs natively (done 2026-11-27 10:05 EST; commit r417).
- [x] [Future framework compatibility › Compile and deploy a full Phoenix application, including a L…] Fix native reports of exception structs passed to erlang:error/1, which printed `** (ErlangError) Erlang error: %Overdrawn{...}`: KeyError uses the native KeyError report and other exceptions their module's message/1, called when the error is reported; maps that may be exceptions are rejected (owner request 2026-11-27) (done 2026-11-27 10:05 EST; commit r417).
- [x] [Future framework compatibility › Compile and deploy a full Phoenix application, including a L…] Fix native KeyError reports, which omitted the `Did you mean:` hints KeyError.blame/2 adds at top level, for map dot access and raised KeyError structs, with OTP's Jaro similarity over grapheme clusters; error messages also show keyword lists in keyword form (owner request 2026-11-27) (done 2026-11-27 10:05 EST; commit r417).
- [x] [Future framework compatibility › Translate Erlang abstract code from captured dependencies an…] Compile the Erlang translation oracle corpus natively and compare each function's results with BEAM. Answer: 62 of 157 functions compile natively and match BEAM after fixing keyword-list inspection the comparison found (context: docs/plan_context/erlang-native-coverage.md) (done 2026-11-27 10:05 EST; commit r416).
- [x] [Future framework compatibility › Translate Erlang abstract code from captured dependencies an…] Keep a manifest of the oracle functions that compile natively and match BEAM, checked by ./test as `erlangNative`, so native Erlang coverage cannot shrink silently (done 2026-11-27 10:05 EST; commit r416).
- [x] [Future runtime performance › Raise runtime performance beyond pinned Elixir with math and…] Should native maps iterate in BEAM's order? Answer: No. Elixir and Erlang leave map order unspecified, and BEAM's own order is an implementation detail (OTP 28 orders atom keys of small maps by when each atom was created); native maps use whatever order is fastest, such as insertion order, guarantee nothing, and never sort to imitate BEAM (owner decision 2026-11-27 10:05 EST; commit r417).
- [x] [Future framework compatibility › Compile and deploy a full Phoenix application, including a L…] Rescue exception structs raised with erlang:error/1, by class and with class-less bindings, binding the struct with its typed fields, and give Exception.message/1 the module's message/1 when it returns a binary without raising (owner priority 2026-11-27 10:15 EST; done 2026-11-27 10:20 EST; commit r417).
- [x] [Future framework compatibility › Compile and deploy a full Phoenix application, including a L…] When a native build reaches an operation that needs processes, such as spawning, sending, receiving, self/0, or a gen_server or application controller call, report that the program needs the actor target, naming the operation and its call path and suggesting --actor, instead of a missing-definition error (owner request 2026-11-27 10:50 EST; done 2026-11-27 11:45 EST; commit r418).

## Retired 2026-11-28

- [x] [Future framework compatibility › Compile and deploy a full Phoenix application, including a L…] Run the Phoenix probe with the actor target, since a Phoenix server needs processes, and take its next diagnostic. Answer: it stops at the KeyError struct Keyword.fetch!/2 raises, because actor builds rejected exception structs (context: docs/plan_context/phoenix-application.md; done 2026-11-27 11:45 EST; commit r418).
- [x] [Future framework compatibility › Compile and deploy a full Phoenix application, including a L…] Raise, report, and rescue exception structs in actor builds: a process killed by one exits with {exception, stacktrace}, and the message is computed when raising, where message/1 provably cannot raise (done 2026-11-27 13:20 EST; commit r419).
- [x] [Future framework compatibility › Compile and deploy a full Phoenix application, including a L…] Rerun the actor-target Phoenix probe with exception structs supported. Answer: it passes Keyword.fetch!/2 and Keyword.validate!/2 and stops at gen_server:call/3 under the application controller, since actor builds have no GenServer (context: docs/plan_context/phoenix-application.md; done 2026-11-27 13:20 EST; commit r419).
- [x] [Future framework compatibility › Compile and deploy a full Phoenix application, including a L…] Rerun the native Phoenix probe on r417 and take its next diagnostic. Answer: it passed Keyword.fetch!/2 and stopped in Keyword.validate!/2, where code after an always-raising case was still typed; with calls and statements after an always-raising expression no longer lowered, Application.ensure_all_started/2 reaches OTP's application controller through gen_server:call/3 (context: docs/plan_context/phoenix-application.md; done 2026-11-27 11:45 EST; commit r418).
- [x] [Independent implementation › Ship no original Elixir or Erlang code, with Elixir's and OT…] Count what the project fixtures take from original Elixir or Erlang code: reached library functions and macro-injected definitions by source, from the reachability evidence, reported by the project check and printed by ./test (context: docs/plan_context/original-code-measure.md; done 2026-11-27 14:45 EST; commit r421).
- [x] [Future framework compatibility › Translate Erlang abstract code from captured dependencies an… › Close the native gaps the oracle survey finds, adding each n…] Lower erlang:error/2 with an argument list, which OTP uses for badarg, as Elixir reports it: badarg as the argument error, other reasons as erlang:error/1 when the arguments have no effects; with node/0,1, pruning of clauses after one whose guards the argument types prove, and translation of Core Erlang's single-clause and unused-value receive loops and raw_raise for Erlang dependencies (done 2026-11-27 14:10 EST; commit r420).
- [x] [Independent implementation › Ship no original Elixir or Erlang code, with Elixir's and OT…] Note each macro module whose code a build runs: a compiler tracer passed to the in-process mix compile counts expansions of macros outside Elixir's own applications, and the frontend reports them as an EXN-MACROS info diagnostic, so --diagnostics json stays JSON; a build with nothing to compile runs none and has no note (done 2026-11-27 14:45 EST; commit r421).
- [x] [Independent implementation › Ship no original Elixir or Erlang code, with Elixir's and OT… › Add ExNative's own standard library: a source tree of our ow…] Keyword, all 50 functions, in frontend/stdlib, loaded ahead of capture in Mix projects and single files, with the captured Keyword no longer loaded; verified by a BEAM differential with an API check and control mutation (tests/stdlib) and by 13 tests and 76 doctests of Elixir's keyword_test.exs run natively (context: docs/plan_context/own-stdlib.md; done 2026-11-28 01:14 EST; commit r424).
- [x] [Future runtime performance › Raise runtime performance beyond pinned Elixir with math and…] Implement the configuration layers of docs/decisions/0009-configuration.md for the target: argument, EXN_TARGET, the project exnative.json beside mix.exs or a single source file, the global config.json under EXN_CONFIG_DIR, XDG_CONFIG_HOME, HOME, or APPDATA, --save/--persist and --save-global/--persist-global with atomic writes that keep unknown keys, and exn config/configs in text and JSON (done 2026-11-27 15:50 EST; commit r422).
- [x] [Future runtime performance › Raise runtime performance beyond pinned Elixir with math and…] Add Clippy to the pinned toolchain, clear its 200-warning baseline (177 from the large Diagnostic error type), and fail the compiler check on Clippy warnings beside cargo fmt --check (context: docs/plan_context/rust-linting.md). Done: the large Diagnostic is boxed behind Deref, threaded context is grouped (PatternScope, FieldSite, BuildOptions, and try and tail-call nodes passed whole), two oversized wire variants are boxed, and runtime templates carry a reasoned expect for code only generated programs use; the gate's failing control and the m4 tail check's catch of Clippy's unsafe any() suggestion are recorded in the commit (done 2026-11-27 19:40 EST; commit r423).
