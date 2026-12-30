# ExNative

ExNative compiles a statically analyzable subset of Elixir to standalone
executables. It targets command-line programs, numeric and binary workloads,
and concurrent services whose reached calls and data layouts can be resolved
at build time. The resulting program starts directly on its target platform.

This is an experimental implementation with a deliberately restricted scope.
It does not compile arbitrary Elixir projects or provide the full BEAM runtime.
The compatibility claims below apply to the named fixtures and inferred data
layouts. Passing those fixtures does not establish general Elixir compliance
or production readiness.

On Linux AMD64, the default compiler parses source, expands macros and
evaluates compile-time expressions in Rust. It analyzes the expanded
program, emits typed Rust and builds the application with the locked
toolchain. These steps run without Elixir, Erlang or saved compiler
output. The test suite uses Elixir 1.20.5 and Erlang/OTP 28.5.0.8
separately to check the behavior of the generated programs.

[Specification](docs/ExNative-SPEC.md) · [Compatibility matrix](docs/compatibility.md)

## Build and run

On a Linux AMD64 development host, build with Nix. The build writes a regular
executable at `./bin/exn`.

```sh
./build
./bin/exn version --verbose
work=$(mktemp -d)
./bin/exn build examples/binary-codec.ex --native --small --out "$work/codec"
"$work/codec" roundtrip café
./bin/exn run examples/binary-codec.ex --native --small -- roundtrip café
```

`exn build` creates an executable. Add `--print-reachability` to print the
generated package's JSON report to stdout after the build succeeds. It lists
reachable functions, capabilities and dependencies, including those selected
by the build profile. Redirect stdout to save it alongside the executable.

`exn run` builds and runs the program and
passes arguments after `--` to `System.argv/0`. Sources can use `.ex`, `.exs`,
or `.exn`. In `.ex` and `.exs`, top-level statements select the
entry, followed by a unique public `main/0` when there are no statements.
In `.exn`, put `@entry` immediately before a public function callable with zero arguments
to select it. Otherwise a unique public `main/0` takes precedence over
top-level statements. Top-level statements run in the application.
Use `--entry Module.function/0` to override inference.
Statements before, between, and after module declarations retain their order
in the script body. Module declarations compile before that body runs. This
differs from directly interpreting a file with Elixir: a top-level forward
call can succeed in ExNative where pinned Elixir raises `UndefinedFunctionError`
because the module has not yet been defined. Module bodies and macros still
execute during compilation with the builder's privileges.
Script-body bindings are supported. File-level macro behavior and top-level
values used to construct module definitions or attributes are not qualified
by this transformation; wrapping those forms is not generally equivalent to
Elixir's file evaluation.
The `.exn` extension can identify source that uses APIs such as ExNative FFI.
[Runnable examples](examples/README.md)

ExNative requires explicit fallbacks by default. Write `else` on every
`if`, `unless`, and `with`. Use `else: nil` when a conditional should
return `nil`. To pass an unmatched value through a `with`, write
`else value -> value`. End each `case` with an unguarded `_ -> ...`,
even if the preceding patterns cover every expected value. A named variable
or a guarded wildcard does not count.

```elixir
case System.argv() do
  [name] -> IO.puts(name)
  _ -> IO.puts("expected one name")
end
```

Set `EXN_ALLOW_MISSING_ELSE=1` on a compiler invocation to use ordinary
Elixir behavior, for example `EXN_ALLOW_MISSING_ELSE=1 exn check legacy.ex --native`.
The check runs on source before macro expansion. It covers standalone
files, Mix application sources (including cached builds), the root
`mix.exs`, `config/config.exs`, and `config/runtime.exs` in the independent compiler.
Dependencies and compiler libraries are exempt.

You can also pass a project directory. ExNative reads literal
`Mix.Project` definitions and local path dependencies directly from
source. It selects a unique public `main/0` in the root application.
Use `--entry` to choose another function. For example, try
`exn build tests/project/simple --native --out ./program`.

Local applications and path dependencies can also contain Erlang modules
in `src/`. The Rust reader accepts a subset of Erlang, including records,
function guards, comprehensions, bit patterns and `try` with `catch`.
For a mixed project, try `exn run tests/project/erlangdep --native`.
The module name must match the filename. Includes, the preprocessor
and arbitrary build steps are unsupported.

Application settings come from the declared defaults, project
configuration and supported `config/runtime.exs` statements, in that
order. Actor programs can start declared applications and their
dependencies with `Application.ensure_all_started/1,2`.

For projects that need Mix to evaluate the build, use
`nix build .#mix-compiler` and invoke `./result/bin/exn` explicitly.
That package runs pinned Mix with its normal build cache and
`MIX_ENV`. It requires dependencies to be available and Hex installed
for Hex dependencies. The default compiler reports unsupported
source without starting Mix.

A reached attempt to load
BEAM modules or evaluate Elixir source at runtime produces a compilation
diagnostic. Calls through module-valued parameters work when the compiler
can resolve the module from the caller. Runtime loading of C libraries uses
the separate [shared-library interface](docs/compatibility.md#c-interoperability).

Settings such as the target come from the first of the command line, the
environment (`EXN_TARGET`), the project's `exnative.json`, and the global
`config.json` ([decision 0009](docs/decisions/0009-configuration.md)).
`exn build path/to/project --actor --save` records the actor target in the
project's `exnative.json`, which a project can check in, and later builds
need no target option; `--save-global` writes the global file instead. `exn
config` shows each setting, the layer it came from, and where the files live.
Umbrella projects, fetched Hex/Git dependencies, and native dependency builds
are not yet qualified.

The development compiler invokes Nix during application builds. The
portable SDKs bundle the frontend, toolchain, and supported libraries for
offline builds on hosts without a Nix installation.
The Linux AMD64, Linux ARM64, Windows AMD64 and macOS ARM64 SDKs
compile supported source with the Rust
frontend. They need no Elixir installation or BEAM runtime.
Linux SDK builds and standalone deployment have been tested with the Nix
store unavailable. A development build can publish an output link into the
Nix store. To copy that application for deployment, copy the executable
bytes with `cp -L`.

Use `--release` for an optimized build. On Linux and macOS ARM64, `--small`
uses a compact Rust standard library. `--fast` optimizes for execution speed
and uses mimalloc, with a possible increase in executable size.
Linux applications link musl by default. In the Linux AMD64 and ARM64 SDKs,
`--dynamic` uses the host's glibc loader and enables shared-library FFI.
Both Linux SDKs can also build WASI applications with `--platform wasm32-wasip1`.

Ordinary regexes use PCRE2 bytecode. On Linux AMD64, Linux ARM64 and
macOS ARM64, use `ExNative.Regex` in compiled Elixir to generate machine
code for a pattern you plan to reuse. Keep the handle for repeated matches. Actors
in one executable can share it in messages, tasks and GenServer state.
`inspect/1` displays the pattern, for example `#ExNative.Regex<~r/a/i>`.
To send a pattern over the wire, send its source and options and compile
at the destination.

```elixir
@compile {:no_warn_undefined, ExNative.Regex}

def example do
  original = ~r/^order-(\d+)$/
  fast = ExNative.Regex.jit!(original)
  ExNative.Regex.match?(fast, "order-42")  # true
  ExNative.Regex.run(fast, "order-42")     # ["order-42", "42"]
  Regex.run(original, "order-42")          # the original still uses bytecode
end
```

`jit!/1` raises if the target supports JIT but PCRE2 cannot generate
machine code. Use `jit/1` for
`{:ok, handle}` or `{:error, message}`. A miss returns `false` or `nil`.
Match errors raise. JIT counts work differently and ignores the interpreter's
depth limit, so some matches that raise in Elixir can succeed. If the JIT
stack fills, ExNative retries once in bytecode. When signing a macOS app
with the hardened runtime, include Apple's
[`allow-jit` entitlement](https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.security.cs.allow-jit)
to permit executable memory.

WASI and SDKs with only the bytecode archive use the same handle API
and enforce the interpreter's depth limit. The compiler emits one
`EXN-REGEX-JIT` warning listing the affected calls. Windows cross targets
lack the PCRE2 runtime and reject regexes.

Arithmetic on a value the compiler cannot prove is a number, such as a
closure argument that may be nil, compiles with a warning and raises
`ArithmeticError` at run time if the value is not a number, as in Elixir.
`--warnings-as-errors` fails the command on project warnings.
Use `--dependency-warnings-as-errors` for warnings in Mix dependencies.
Both flags can be used together. A warning with calls in both the project
and a dependency counts for both flags.
Explicit legacy frontend frames lack source ownership information, so
their warnings count as project warnings.

### Uncaught exceptions

In Linux AMD64 builds, an uncaught `raise ArgumentError, "bad argument"`
in the native or actor entry point exits with status 1. In all four
profiles (`--debug`, `--release`, `--fast`, and `--small`), stderr contains
one line.

```text
** (ArgumentError) bad argument
```

If a monitored child raises instead, it prints the same line and exits.
The parent can receive `:DOWN` with the exception and continue. This
also works with `--small`. A Rust panic in that profile aborts the whole
OS process.

ExNative currently omits the stack trace that Elixir prints. A child
failure also lacks Elixir's timestamped Logger error report.

### Building without Elixir

On Linux AMD64, try the default compiler on a standalone module.

```sh
nix build
./result/bin/exn run tests/m0/independent.ex --native
./result/bin/exn explain-reachability tests/m0/independent.ex --native
```

Rust parses the file, runs macros and translates expanded functions
directly to the analyzer. The example calls a generated function and
prints its module as a value. Look for both occurrences in
`source_aliases`. A confirmed call has the same module and call site in
the source and in the expanded function. A value can be a registered
name or ordinary data. The report makes no claim that the function
containing a source reference runs.

The standalone compiler handles guarded clauses, recursive calls,
closures, captures, bitstrings, comprehensions and exception handlers.
Try `./result/bin/exn run tests/m0/independent-actor.ex --actor` for a
worker process, selective receive and timeout. The compiler generates its
Unicode tables from pinned data without starting Elixir. Unsupported
forms stop compilation.

The same compiler can run a script or a project with a literal
`Mix.Project` definition, local path dependencies and static configuration.
For example, the project below loads a macro from one dependency and a
function from a second dependency.

```sh
./result/bin/exn run tests/m0/independent-script.exs --native
MIX_ENV=dev ./result/bin/exn run tests/project/simple --native
MIX_ENV=test ./result/bin/exn run tests/project/simple --native
```

The script prints two lines. The project prints `41` in development and
`49` in test. Rust evaluates `config/config.exs` in the selected environment.
For a project with `config/runtime.exs`, the compiler resolves
`config_env()` and `config_target()` at build time. The generated program
reads environment variables at startup. Assignments and branches can
select an application or a key from a finite set of atoms.

```elixir
import Config

key =
  case System.get_env("PROFILE") do
    "test" -> :test_handler
    _ -> :handler
  end

config :my_app, key, MyApp.Handler
```

The program writes only the selected setting. If the project uses that
setting as a module receiver, every possible receiver must be available
in the executable. A module name stored only as data stays an atom.
The compiler rejects an application or key computed from unrestricted
input, such as `String.to_atom(System.get_env("KEY"))`.

### Trying ExNative's own parser

`exn parse FILE` runs ExNative's own Elixir parser on one file. It prints the
tree the parser returns, in Elixir's notation, or the syntax error it
reports, and the warnings Elixir's parser would give on stderr. With
`--compare`, it also runs Elixir's `Code.string_to_quoted/2` on the file. It checks whether the parser
returns the same tree, or rejects the source with the same error, with the
same warnings. It reports the first difference. `--tokens` adds columns
and token metadata, as the compiler parses. The compiler parses a single
file, a project's `config/runtime.exs` and a Mix project's files, its
dependencies' included, with this parser. The explicit fallback rule applies
when compiling application code. `exn parse` and `exn parse --compare`
remain syntax tools and accept Elixir's implicit fallbacks.
For this optional comparison, the Linux AMD64 compiler looks for
`--elixir PATH`, then `EXN_ELIXIR`, then `elixir` on your `PATH`.
The test suite supplies the pinned executable.
See [the frontend notes](docs/plan_context/native-frontend.md) for
how compilation and comparison use the parser.

```sh
./bin/exn parse examples/binary-codec.ex
./bin/exn parse examples/binary-codec.ex --compare --tokens
```

## Compatibility

The compiler must determine the reachable functions and represent their data
layouts at build time. A supported language feature or library operation can
still be rejected for an unsupported combination of types, dispatch, or effects.
The unit of coverage is a documented operation with particular data layouts,
rather than every function in a module or every application using that module.

| Area | Verified scope |
| --- | --- |
| Language | Macro expansion, selected built-in and custom sigils, default arguments, lexical closures, pattern matching, guards, `with`, comprehensions, and the listed exception and tail-call forms. |
| Data and libraries | Checked integers with overflow promotion, finite IEEE 754 floats, the listed `:math` operations with correctly rounded results, byte and bitstring layouts, Unicode, PCRE2, typed `Enum` and `Stream` operations, and finite protocol dispatch. |
| Concurrency | Cooperative actors, selective receive, links and monitors, supervision, worker controls, IPv4/IPv6 passive and active TCP and UDP, DNS and address parsing, `:erlang.decode_packet/3` (including HTTP lines), TCP `:packet` framing, `:file.sendfile/2,5`, and OTP-matching queued TCP sends. |
| BEAM interoperability | Framed ETF messages with typed payloads. Opaque PIDs, references, and functions can travel back to BEAM with their original bytes. |
| C interoperability | Declared scalar and struct calls, borrowed binary buffers, selected callbacks, static linkage, and the supported Linux AMD64 dynamic loader. |

The matrix names the supported APIs, layouts, profiles, and differential
fixtures. Dynamic code evaluation, distributed Erlang, unrestricted ETS and process
dictionaries, native ports and transparent NIF loading are outside the
version-1 scope. General Mix and OTP applications can reach unsupported
operations. Reached incompatibilities produce source diagnostics.
The suite compares selected cases from pinned Elixir's own tests against
native builds, alongside project differential fixtures. This is a selected
corpus, and it does not measure a percentage of total Elixir compatibility.
[Supported APIs and limits](docs/compatibility.md)

## Benefits and tradeoffs

| Property | Evidence and limits |
| --- | --- |
| Standalone execution | Qualified native executables run without an installed BEAM or Nix. Building still needs a frontend and toolchain, provided by development Nix inputs or a portable SDK. |
| Startup | The measured examples reach first output sooner than fresh Elixir VM launches, including precompiled BEAM launches. These measurements include stdout delivery and ordinary filesystem caching. |
| Computation | Some measured numeric and string workloads are faster. Other workloads favor BEAM. The table below reports both outcomes and does not predict the speed of an arbitrary application. |
| Executable size | Reachability pruning and `--small` reduce the measured executables. Static linking includes library code, and actor applications add runtime dependencies. Size varies with the reached program and profile. |
| Compilation cost | The default Linux AMD64 build uses the Rust frontend, compiler and linker. `./bm` reports build wall times separately, with existing caches left intact. Current optimized profiles use one Rust code-generation unit and fat LTO; parallel build scaling remains to be measured. |
| Compatibility | The Linux AMD64 compiler expands supported macros in Rust. Runtime behavior is reimplemented or lowered for the documented static subset and checked against pinned Elixir. Full Mix application compatibility, dynamic code evaluation, hot code loading, distributed Erlang, ETS, process dictionaries, and transparent NIF loading are outside the current scope. |
| Actor scheduling | Actors share a cooperative scheduler. CPU-heavy code can occupy a worker until it yields. BEAM-style preemptive reductions are not implemented. |
| Fault isolation | Supported source failures and unwinding Rust panics can be isolated in the qualified actor profiles. Native faults and C FFI crashes can terminate every actor in the OS process. `--small` aborts on a Rust panic. |
| Networking | The qualified adapters cover IPv4/IPv6 passive and active TCP and UDP, DNS lookups, address parsing/formatting, socket options/ownership/statistics, `:erlang.decode_packet/3`, TCP `:packet` framing, `:file.sendfile/2,5`, and queued TCP sends. TLS, WebSockets, and full Phoenix application compatibility remain outside the current verified scope. |
| Floating-point math | ExNative uses its pinned portable math implementation. Its results are not guaranteed to match every host libc used by OTP bit for bit. |
| Interoperability | ETF supports documented typed payloads and opaque value round trips. An opaque BEAM PID or closure does not become a locally usable ExNative actor or function. FFI requires explicit declarations and the caller must respect ownership and ABI rules. |
| Platforms | The delivery table distinguishes native hardware, virtualized guests, emulation, and backend-only checks. Windows ARM64 hosted SDK qualification and signed macOS distribution remain incomplete. |

The HTTP benchmark compares two particular plaintext endpoints. ExNative's
example does not reproduce Phoenix's application framework, routing features,
ecosystem, or operational capabilities. Its throughput result is not evidence
that ExNative can replace Phoenix or compile a Phoenix application.

The [LiveView counter reference](examples/phoenix-counter/README.md) defines a
full generated Phoenix application with PostgreSQL-backed shared state. It runs
on BEAM as the behavioral reference for the planned native implementation.
Native compilation of the generated Phoenix application is not implemented.

ExNative uses the same `:math` implementation across both Linux link
modes. Stock OTP uses the platform math library. The linked Elixir example
shows six inputs with a one-ULP result difference between pinned glibc and
musl builds. [Runnable libc comparison](examples/math-libc.md)

## Actors

```sh
./bin/exn build examples/parallel-mandelbrot.ex --actor --fast --out "$work/mandelbrot"
EXN_WORKER_THREADS=1 "$work/mandelbrot" 2048 360 256
EXN_WORKER_THREADS=128 "$work/mandelbrot" 2048 360 256
```

The application takes the square image side length, iteration limit, and
actor count. The worker count controls the scheduler.
An explicit `exn run --workers N` wins over
`EXN_WORKER_THREADS`, followed by the recognized Erlang scheduler flags,
`TOKIO_WORKER_THREADS`, and the build default. The scheduler detects the
available CPUs when these are absent. It is cooperative, so a long-running
actor can occupy a worker until it yields.
[Worker settings and actor examples](examples/README.md#actors)

The actor runtime handles supported source failures. Standard and
`--fast` builds isolate unwinding Rust panics to the failing actor.
All actors in an executable share its OS process.
A native segmentation fault can terminate that process and all of its actors.
The test suite exercises this with a real fault. C FFI inherits the
process-level fault boundary. [Actor fault model](docs/ExNative-SPEC.md#12-links-monitors-exits-and-failure-isolation)

## Performance

The benchmark run used ExNative `r392-235b7b` on Linux AMD64 with an
AMD Ryzen Threadripper 3990X and the `--fast` profile. Stock Elixir used
Elixir 1.20.5 and OTP 28.5.0.8. Each runtime used the same input and CPU
affinity, completed warmup in the same process, and had to produce both
expected checksums.
The precompiled comparison excludes source compilation from launch.

On one CPU, the prime program first printed after a median 7.73 ms in
ExNative, 413.68 ms in Elixir from source, and 247.60 ms in Elixir with
precompiled BEAM files. Startup varied across pools and with host load.

| Workload | CPUs | ExNative warmed (ms) | Precompiled BEAM warmed (ms) |
| --- | ---: | ---: | ---: |
| Prime counting | 1 | 25.36 | 25.86 |
| 2D distance sums | 1 | 44.65 | 65.35 |
| UTF-8 split and join | 1 | 40.96 | 71.73 |
| Binary record decoding | 1 | 156.13 | 29.16 |
| Mailbox round trips | 12 | 29.36 | 20.19 |
| Mandelbrot, 128 actors | 1 | 152.45 | 782.65 |
| Mandelbrot, 128 actors | 12 | 17.49 | 85.51 |

These are medians from nine fresh launches per runtime, workload, and CPU
count. Trial division is near parity at 150,000 candidates. Summing two
million distances with `:math.sqrt/1` took about two-thirds as long in
ExNative and produced the same floating-point bits. Mandelbrot ran about
five times as fast across both CPU counts. Binary record decoding and
multicore mailbox round trips still favor BEAM.
[Profile comparison and checksums](benchmarks/README.md#speed-first-compilation)

The separate HTTP loopback test used ExNative `r376-dc499f` in the standard
release profile and checked 72,000 timed responses. On one server CPU
the ExNative example served 6,992 requests/s and reached its first ready
line in 3.41 ms.
The Phoenix 1.8.17 endpoint using Bandit 1.15.0 served
3,529 requests/s and reached its first ready line in 356.89 ms. This is
plain HTTP/1.1 with a fresh connection per request and one in flight.
It measures the example endpoint and the pinned Phoenix endpoint for that
request pattern.

The stripped Linux AMD64 hello program was 60,992 bytes with `--small`.
The static Linux AMD64 codec was 127,072 bytes with `--small`, 476,032
bytes with `--release`, and 751,088 bytes with `--fast`. All three ran
with only the executable mounted. `--small` aborts on a Rust panic.

```sh
./bm --samples 9 --cores 12 --json /tmp/exnative-performance.json
./bm http --samples 9 --requests 2000 --warmup 250 --cores 12 --json /tmp/exnative-http.json
```

[Startup medians, workload inputs, and benchmark methodology](benchmarks/README.md)

## Delivery

| Platform | Qualified path |
| --- | --- |
| Linux AMD64 | Relocated SDK builds and runs static native and actor apps without Nix. A separate check qualifies dynamically linked GNU apps. |
| Linux ARM64 | The relocated SDK built and ran apps on Apple ARM64 hardware in a hardware-virtualized Linux guest without Nix, a system compiler, or external network access. Separate QEMU checks cover emulated execution. |
| macOS ARM64 | The [SDK](docs/macos-sdk.md) builds native and actor programs without Elixir or Erlang on Apple hardware. The link check uses the development linker. Signed distribution remains open. |
| Windows AMD64 | The [SDK](docs/windows-sdk.md) builds native and actor programs without Elixir or Erlang under Wine. The native Windows 10 results cover earlier SDK archives. |
| Windows ARM64 | The compiler and cross-built apps run in ARM64 Wine. The pinned Windows ARM64 Rust toolchain also built an emitted application in that guest. The pinned frontend and full hosted SDK remain open. |
| WebAssembly | The WASI Preview 1 compiler checks and emits Rust directly from source. The host uses Cargo to link the application. The [WASI probe](docs/decisions/0005-portable-tooling.md#wasi-compiler-backend) compares its output with pinned Elixir. |

To build a Linux AMD64 SDK archive, use the development checkout.

```sh
nix build .#sdk-linux-amd64-archive --out-link "$work/sdk-archive"
```

Extract the archive on the destination and keep its `bin`, `lib`,
and `share` trees together. The SDK exposes the same `build` and `run`
commands through its own `bin/exn`.

Use the release checklist for package output names, qualification commands,
and the distinction between hardware and emulator evidence. `./test`
runs the canonical differential and deployment suite. `./test --release`
also requires the complete release matrix, which still has an open G11 row.
`./test CHECK...` builds only the named checks of `.push-checks`, each in
both configurations where it runs in both, or one with `--one`, to iterate
on a change. `./test --unit` runs the Rust tests for both compiler configurations,
including the independent frontend, and the parser crates. Run the whole
suite before pushing.
[Release checklist](docs/release-checklist.md)

On Linux, `./test` checks the Nix daemon's memory use and pressure.
An idle host with 32 GiB available and a daemon limit of at least
48 GiB can run eight jobs. Smaller and shared hosts use fewer jobs.
Without a daemon memory controller the launcher prints a notice and
keeps your Nix settings.

The guard stops the build at 40 GiB or five sixths of a smaller daemon
limit. It also stops if the daemon spends at least 20% of its time
stalled on memory for 60 seconds, measured by the ten-second PSI average.
Inspect the failed run and its evidence directory under
`docs/local/admission/`. After an eight-job memory or pressure stop,
set `EXN_AFTER_PRESSURE` to that directory's absolute path and repeat
the same command on the same source. This permits one continuation
with at most six jobs. A failed check needs investigation.

## License

ExNative is an independent project built on the work of the
[Elixir](https://elixir-lang.org/) and [Erlang/OTP](https://www.erlang.org/)
communities. Pinned Elixir on BEAM supplies the behavioral reference
for differential tests and powers the optional Mix compiler.
Selected upstream test cases are attributed in the compatibility documentation.
OTP's [binary handling documentation](https://www.erlang.org/doc/system/binaryhandling.html)
and compiler implementation also inform the optimization work. The generated
programs use [Rust](https://www.rust-lang.org/), with
[Tokio](https://tokio.rs/) for the actor scheduler, and compute the
transcendental `:math` functions with
[CORE-MATH](https://core-math.gitlabpages.inria.fr/)'s correctly rounded
algorithms, translated into Rust as
[core_math_rs](https://github.com/pmarreck/core_math_rs). These projects'
mature implementations and documentation make this experiment possible.

Original ExNative code is [MIT licensed](LICENSE). Adapted upstream files
retain their license notices. ExNative's own parser runs on tables generated
from Elixir's grammar, `lib/elixir/src/elixir_parser.yrl`
([decision 0013](docs/decisions/0013-grammar-derived-parser-tables.md)),
with the grammar's actions and helper functions adapted from the Erlang code
in that file. The generated tables and the adapted modules, `tables.rs`,
`actions.rs`, `build.rs`, `messages.rs`, `meta.rs`, `stab.rs`, `strings.rs`
and `warn.rs` in `crates/exnative-syntax/src/lalr/`, are under Elixir's
[Apache 2.0 license](LICENSES/Apache-2.0.txt) and keep its copyright
notices. Two functions of the table generator, in
`crates/exnative-lalr/src/table.rs`, are adapted from OTP's `yecc.erl` and
are marked as an Apache 2.0 snippet with its copyright notice. The
lexer's `crates/exnative-syntax/src/lexer/suggestion.rs`, which decides
where an identifier that mixes scripts is reported, adapts Elixir's
`security.ex` and `elixir_tokenizer.erl` and is under the same license.
So are the lexer's `messages.rs` and `warnings.rs`, which hold the wording
of the tokenizer's errors and warnings, from Elixir's
`elixir_tokenizer.erl`, `elixir_interpolation.erl` and
`unicode/tokenizer.ex`; the check also fails when that wording appears in a
file not marked as adapted. So is `crates/exnative-syntax/src/elixir_tokens/lint.rs`,
the warning for confusable identifiers, from `security.ex` and
`elixir_tokenizer.erl`.
The macro expander adapts Elixir's expansion modules, `elixir_expand.erl`
and the modules it calls, and OTP's `erl_internal.erl`
([decision 0013](docs/decisions/0013-grammar-derived-parser-tables.md#the-expander)).
Its files in `crates/exnative-expander/src/` are under the same license and
keep each upstream file's notices, except `at_macro.rs`, `attributes/module.rs`, `defaults.rs`,
`calendar.rs`, `definitions/exception.rs`, `definitions/fragments.rs`, `definitions/guards.rs`,
`definitions/protocol.rs`, `definitions/specs.rs`,
`defstruct.rs`, `enforce_keys.rs`, `environment.rs`, `kernel.rs`, `kernel_macros.rs`,
`kernel_source.rs`, `library.rs`, `macro_expand.rs`, `meta.rs`, `modules_table.rs`, `project.rs`, `regex.rs`,
`require_file.rs`,
`scripts.rs`, `settings.rs`, `sha256.rs`, `structs_table.rs` and the tests in
`attributes/tests.rs`, which are ExNative's own. Kernel's macros are
ExNative's own too, written from their documentation and Elixir's
behavior: `kernel_macros.rs` holds `defmodule`, `def` and `defp`,
`at_macro.rs` holds `@`, `defaults.rs` default arguments,
`definitions/guards.rs` `defguard` and `defguardp`,
`defstruct.rs` `defstruct` and `enforce_keys.rs` `@enforce_keys`, and
the others written so far are Elixir
source in `crates/exnative-expander/kernel/{kernel,predicates,sigils}.ex`, which
`kernel_source.rs` combines in one module for the evaluator to run.
The frontend's project scheduler, `frontend/parallel_compiler.exs` and the
three `parallel_compiler_*.exs` beside it, adapts Elixir's
`lib/kernel/parallel_compiler.ex` and keeps its Apache 2.0 notice.
`crates/exnative-syntax/src/lalr/erl_print.rs` and its `layout.rs`, which write the token a
syntax error names as yecc and `io_lib` do, adapt OTP's `yeccpre.hrl`,
`io_lib.erl` and `io_lib_pretty.erl` and keep OTP's Apache 2.0 notice.
Their float writer, in `crates/exnative-syntax/src/lalr/erl_print/float/`,
adapts OTP's Ryu (`d2s.c` and its tables, Apache 2.0 or Boost) and the
`to_chars.h` from Microsoft's STL that `d2s.c` includes (Apache 2.0 with
the LLVM exception, and Boost), keeping each file's notices.
The lexer's Unicode tables, `grapheme_tables.rs`, `identifier_tables.rs`,
`nfc_tables.rs` and `suggestion_tables.rs` in `crates/exnative-syntax/src/lexer/`,
are generated from the Unicode data in pinned OTP and Elixir and keep its
notices: OTP's data under the Unicode License v3, and Elixir's under the
Unicode license text Elixir keeps for it. [LICENSES](LICENSES) holds the
texts of the licenses these notices name.
[tests/notices/adapted.txt](tests/notices/adapted.txt) lists the adapted
source files, and a check holds their notices. The packaged toolchains and
application dependencies carry their own notices. The SDKs and the WASI
compiler also carry the notices of the Cargo packages the compiler is
built from, in `share/exnative/notices/compiler` (`nix build
.#compiler-notices`).
[Dependency and notice inventory](docs/dependencies.md)
