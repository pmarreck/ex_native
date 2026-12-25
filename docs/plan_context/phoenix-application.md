# Full Phoenix application compilation

The near-term goal is to compile arbitrary pure Elixir and Phoenix applications.
As clarified on 2026-12-24, compiling C code in application dependencies is
outside this scope. The generated application is the first acceptance case.
The plaintext HTTP endpoint benchmark alone cannot establish compatibility.
Qualify the application after the independent Elixir, Erlang, and OTP
milestone in [decision 0010](../decisions/0010-independent-implementation.md).

Start with a pinned generated Phoenix application and inventory the compiler,
Mix project, dependency, and runtime gaps. Compile the actual application and
its dependencies, rather than substituting a native endpoint that happens to
return the same response. Qualify the HTTP routing, controller and component
paths, embedded HEEx templates, static asset packaging, supervision, application
configuration, and error behavior used by that fixture. Record separately the
support needed for LiveView, WebSockets, PubSub, persistence, and production
configuration. These are investigation and implementation tasks, not currently
supported features.

Use a generated application with LiveView and Ecto/PostgreSQL enabled as the
acceptance baseline. A static page or a substituted plaintext server cannot
complete the full-application goal. Stage the work so HTTP, templates, LiveView
connections and updates, and database-backed application flows each have
explicit behavioral evidence.

The owner also requested IPv6 and the ancillary facilities expected in a
typical Elixir/Phoenix development environment. Include IPv6 TCP and UDP
loopback, IPv4/IPv6 DNS results and connection selection, TLS certificate
validation and failure handling, HTTP and WebSocket behavior, Plug middleware,
cookies and sessions, configuration, and application supervision. Inventory
development server, rebuild/reload, migrations, and Mix task requirements.
Explicitly classify each as verified, unsupported, or deferred with a reason.

The owner requested a concrete LiveView example. The acceptance source adds
a `/counter` page to the generated application. Its value lives in PostgreSQL;
an atomic update increments it, and PubSub broadcasts changes to connected
visitors. Cover connected events, cross-visitor updates, a new connection
reading saved data, concurrent increments, and transaction rollback. Keep this
same source as the native acceptance target. A passing BEAM reference is a
prerequisite, not completion of native Phoenix support.

The reference source is generated with pinned `phx_new` 1.8.17. Retain the
default LiveView, Ecto/PostgreSQL, assets, mailer, dashboard, and development
dependencies. Normalize only test secrets and the framework version pin;
compare independent generations for reproducibility. Lock development and
test dependencies as well as production dependencies. Build native test tools
from declared sources and provide pinned asset executables, with no downloads
during ordinary compilation.

The initial compiler rejected a project directory with `EXN-BUILD` and
`expected an ordinary file`. Project loading now invokes pinned Mix compilation
with normal dependency checks, captures project and dependency Elixir modules,
and retains each module's source diagnostics. The focused native fixture covers
multiple source files, atom-named Elixir modules, configured source paths,
a dependency macro, a transitive runtime call,
environment-specific compile configuration, and changed dependency bytecode.
Only root-project functions participate in default entry inference.
This loading step does not implement OTP application startup or qualify the
generated Phoenix application's reached runtime operations. Do not replace its
framework modules with a minimal HTTP server to pass the checks.

Database acceptance must exercise an actual database through the application's
ordinary adapter stack. Start with pinned Ecto/PostgreSQL and cover connection
pooling, parameter binding, queries, transactions and rollback, migrations,
timeouts, and connection loss/recovery. Use disposable databases and isolated
test credentials. Record SQLite, MySQL, and other adapter coverage separately;
one passing driver does not establish general database compatibility.

Compare the same application on pinned BEAM and ExNative. Measure source-to-
artifact build wall time, startup, warmed throughput, latency, memory, and
artifact size. Identify cache conditions, compilation concurrency settings,
request mix, concurrency, and exact dependency versions. Retain the native
process fault boundary and cooperative scheduling caveats. Do not extrapolate
from the existing plaintext endpoint to a full Phoenix application.

Phoenix embeds templates as functions during compilation. Runtime dependencies
of the generated functions still need native support. JavaScript, CSS, fonts,
and images need deployment packaging or an explicit embedding design.
[Template embedding](https://phoenix-live-view.hexdocs.pm/Phoenix.Component.html#embed_templates/2)
and [deployment](https://phoenix.hexdocs.pm/deployment.html) describe the upstream
behavior to preserve.

## Authentication and sessions

For new applications, pass `--hashing-lib pbkdf2` to `mix phx.gen.auth`.
This selects `pbkdf2_elixir` and avoids the C NIF in `bcrypt_elixir`. Phoenix
1.8.17 generates the version requirement `~> 2.0`. Check the resolved 2.x
source before relying on any findings from 3.0.0. The acceptance application's
lockfile includes neither password library. PBKDF2 cannot verify existing
bcrypt hashes. How to handle those accounts remains undecided.

Even without a password library, signed sessions and tokens need OTP runtime
support. In the locked sources, `Plug.Session.COOKIE` (Plug 1.20.4) and
`Phoenix.Token` (Phoenix 1.8.17) use Plug Crypto 2.2.1. On the pinned OTP 28
reference, key derivation uses `:crypto.pbkdf2_hmac/5`, signing and verification
use `:crypto.mac/4`, and comparison can use `:crypto.hash_equals/2`. The older
key derivation fallback uses `:crypto.mac/4` and `:crypto.exor/2`.

Encrypted cookies and tokens also reach `:crypto.strong_rand_bytes/1`,
`:crypto.crypto_one_time/5`, `:crypto.exor/2`, and
`:crypto.crypto_one_time_aead/6` and `/7`. Verify signed and encrypted flows
separately against the reference. These source calls and OTP exports identify
requirements. Native support remains unverified.

## Native probe of the generated application

`nix build .#phoenix-native-probe` stages the acceptance source with its
locked dependency bundle and records what `exn check` reports, followed by an
inventory of the operations the native entry reaches. The probe documents
gaps; it is not an acceptance check.

Mix validates Git dependencies through their checkout metadata: the origin
URL and a resolvable `HEAD` at the locked revision. The fetched dependency
bundle keeps only `HEAD`, and repositories retained by `fetchgit` were not
reproducible across fetches of the same revision. The probe therefore fetches
each locked Git dependency's source tree without metadata, fetches the raw
upstream commit object separately at build time, and rebuilds a shallow
repository. Git must hash the commit object to the locked revision, and the
commit must name the tree Git computes from the fetched source. The working
tree is then read from those objects with Mix's sparse pattern and must match
the bundled directory byte for byte. Normal Mix dependency checks stay
enabled. Hex dependencies need Hex on the Mix code path, as they do for `mix`
itself; the probe provides the pinned Hex package.

The first runs found and fixed a frontend defect: a variable named `with`,
`for`, `case`, `cond`, `receive`, `try`, or `super` was dispatched as the
special form. The m3 `special-names` fixture covers it.

### Dynamic calls and value types

Calls through a runtime module value, such as LiveView callbacks, GenServer
callbacks, adapters selected by configuration, and telemetry handlers, need a
closed-world dispatcher over the captured project and dependency modules
(specification section 9.2, item 6). Code created at runtime, such as
`Code.eval_string/1`, `Module.create/3`, and hot code reloading, stays
unsupported.

Values without a finite precise type, such as maps keyed by runtime data,
telemetry metadata, and terms decoded from outside the program, may need a
universal term representation, which version 1 excludes. Owner direction on
2026-11-27: prefer speed, and allow flexibility behind an explicit option
named `--types strict|gradual`. `--types strict` is the default and keeps
today's inference: compilation fails at, and names, any site that would need a
universal value. `--types gradual` keeps precise types wherever inference
succeeds and boxes values only at the remaining sites, with a report listing
each fallback.
Both modes must produce identical program behavior; the option changes which
programs are accepted and how fast they run, not their semantics. Struct-like
inference of maps with literal atom keys, including the keys assigned through
helpers such as `assign/3`, should come first, since it keeps those values on
the fast path. Implement universal terms only where the probe shows inference
fails on the real application.

Use the pinned Elixir type checker's work where it helps. Elixir 1.20 records
inferred signatures in each module's `ExCk` chunk as `Module.Types.Descr`
values. The frontend can read them for captured modules to seed or
cross-check native inference, and a signature Elixir itself infers as
`dynamic()` marks a likely gradual fallback site. The descriptor format is
internal to the pinned Elixir version, so treat it as frontend input bound to
that version, never as a stable interface.

### Frontend cost on the generated application

Measured on 2026-11-27 with `MIX_ENV=prod` and the project already compiled.
Before reachability pruning, the frontend converted all 958 captured project
and dependency modules into a 208,591,131-byte frame in 71 seconds. Pruning
keeps 528 modules and 5,192 of 12,279 definitions; the frame is 127,774,802
bytes and the frontend still takes 73 seconds. The frame limit is now 512 MiB.

A few large generated functions on reachable paths dominate the frame:
`Postgrex.DefaultTypes` encodes to 19.8 MB, `Jason.Decoder` to 11.2 MB (its
`escapeu/6` alone is 7.8 MB), followed by the Jason escape tables,
`HPAX.Huffman`, and Expo plural forms. The JSON wire format repeats the source
file path in every span and a structural identifier on every node, so a
compact encoding could shrink it substantially. Profiled frontend time is
spread across the Erlang compiler passes used by the bytecode origin
analyses, closure lowering, set and map traversal, and JSON encoding. These
belong to the build performance item.

The reachability inventory reaches 761 external functions in 118 modules and
394 dynamic call sites. The external surface includes `:ets`, `:ssl` and
`:public_key`, `:gen_tcp` and `:inet`, `GenServer`, `Supervisor`, `Registry`,
`Task`, `Agent`, `DynamicSupervisor`, `:gen_statem`, `:persistent_term`,
`:counters`, `Logger`, `:zlib`, `:crypto`, and the calendar modules. The first
native analysis failure is `Application.load/1` in the acceptance entry.

### Erlang code

Owner decision on 2026-11-27: compile Erlang code as well, rather than
rewriting Erlang libraries and OTP behavior by hand in Rust. Phoenix depends
on Erlang dependencies such as `telemetry` and on OTP modules such as
`gen_server`, `supervisor`, `proc_lib`, and the logger. Modules compiled with
debug information keep their abstract code (`erl_abstract_code`), which the
frontend can translate into the same exchange format it builds from Elixir
definitions. Built-in functions implemented inside the BEAM, such as process
primitives, ETS, sockets, and the cryptography and TLS NIFs, still need native
implementations; the reachability inventory should measure which of them the
application reaches. Elixir standard library functions keep their native
adapters where those exist.

The first measurement walked Erlang abstract code from the 324 external
Erlang functions that the acceptance entry reaches. It reached about 3,200
Erlang functions in 169 modules, mostly from `stdlib`, `kernel`, and Elixir's
own Erlang modules. The remaining native surface was 205 built-in functions,
161 of them in `erlang` and the rest in `prim_inet`, `prim_file`, `zlib`,
`persistent_term`, `atomics`, and `counters`, plus 90 NIF stubs, chiefly in
`ets`, `binary`, `zstd`, `maps`, and `lists`. The walk found 98 dynamic call
sites. Calls into Elixir standard library modules without native adapters
add more Erlang code, so these counts are a lower bound.

Working design, a reversible choice recorded on 2026-11-27: lower each
Erlang module to Core Erlang with the pinned OTP compiler and translate Core
into the expanded Elixir definition format the frontend already consumes.
Core Erlang makes Erlang's implicit pattern pinning and variables exported
from case branches explicit, and the compiler has already expanded records,
macros, and comprehensions. Reachability, pruning, closure lifting, and the
exchange format then apply to Erlang modules unchanged.

The translator lives in `frontend/erlang.exs`, with the recognizers for
compiler-generated Core shapes in `frontend/erlang_shapes.exs`. Its check
compiles each translated module as Elixir and calls it with the same
arguments as the original: 1,658 calls across `lists`, `string`, `base64`,
`proplists`, `orddict`, `queue`, `sets`, `gb_trees`, `calendar`,
`uri_string`, and two fixtures covering records, comprehensions, maps,
binaries, `try`, `catch`, `receive`, closures, and failure reasons. Most
inputs come from a fixed random seed, and about 93 percent of the calls
return normally. A control run changes one translated operator and must
produce differences.

Details the translation handles:

- The compiler lowers `receive` to mailbox primops in a `recv$` loop, and
  the translator rebuilds the `receive` expression from that loop.
- Generated failure clauses are dropped only where Elixir raises the same
  reason: `function_clause` for function heads and `case_clause` for a case
  over its own subject. Erlang's `badmatch` and `if_clause` keep explicit
  clauses.
- `letrec` functions become private helpers that take their captured
  variables as leading parameters.
- Functions implemented as NIF stubs stay remote calls, so they reach the
  native implementation.
- Erlang functions may be named like Elixir special forms, for example
  `uri_string:unquote/1`, so local calls carry `erlang_local: true` in
  their metadata.
- Record tests in guards become the primitive guards Elixir's `is_record/2`
  uses.

Elixir's signature inference runs out of memory on large translated
modules such as `string`, so the oracle turns it off. That affects only the
oracle's own compilation, not the translation.

Project loading translates every Erlang module in the project and
dependency ebins and keeps the reached functions. The project check's
Erlang dependency fixture compiles natively and matches `mix run`, but that
fixture is small. The oracle above runs translations on BEAM, so it shows
the translation is faithful, not that the native backend compiles the
translated OTP modules; docs/plan_context/erlang-native-coverage.md
measures that separately. Translating the fixture showed shapes that
needed exact handling:

- A record update checks the record again and raises `badrecord` if the
  check fails. When the variable was already matched as that record by an
  alias pattern, the translator drops the clauses after the one that
  matches any record of that tag and size, because they cannot run.
- A `try` handler is a case over the class, reason, and stacktrace with a
  compiler-generated re-raise clause. It becomes Elixir catch clauses
  without the re-raise, which Elixir performs itself, and binds the
  stacktrace only where the Erlang code uses it.
- `{ok, V} = X` lowers to a case with a generated `badmatch` clause and
  becomes an Elixir assignment, which raises the same error.

### Runtime configuration

The generated Phoenix application's `config/runtime.exs` is now the first
diagnostic of the native probe. In the pinned Mix, `mix run` evaluates
`runtime.exs` with `Config.Reader.read!/2` starting from an empty
configuration, so its `config` calls deep-merge only with each other. Mix
then deep-merges that result into each application's current environment
(`Mix.Tasks.Loadconfig.load_runtime/1`). The deep merge replaces a value
unless both sides are keyword lists, and it is not associative: applying
each `config` call directly to the build-time environment would differ
when a call replaces a keyword list with another value and a later call
sets a keyword list again. A native implementation therefore has to
accumulate the runtime configuration separately and merge it at the end.

The script itself calls `System.get_env/1`, `String.to_integer/1`, and the
`Config` functions, none of which have native adapters. Compiling Elixir
standard library and OTP definitions natively when no adapter covers a
call, with adapters only for BEAM built-in functions, would cover these and
much of the remaining Phoenix surface, so that is the next frontend step.

Library capture landed in r407 for Mix projects. A hidden `exn adapted FILE`
query filters tab-separated calls through the compiler's own adapter
resolver, so the frontend never keeps a second copy of the adapter table.
Project loading walks in waves: it asks which new external calls have
adapters, loads the standard library or OTP modules behind the rest, and
walks again. Adapted functions stop the walk even inside a loaded module.
Two backend changes made the first library functions compile: recursive
return hints now see each clause's variable parameters with the instance's
argument types, which `lists:seq_loop/3` needed because its base clauses
come last, and a list with a known tail hints a list type. The reachability
walk also follows `super` calls, which Elixir's default arguments use, a
gap that dropped full-arity definitions of dependencies before.

Plan for `config/runtime.exs`, a reversible choice recorded on 2026-11-27:
run the script natively under Elixir's own `Config` code instead of a
special lowering. The frontend wraps the script in a generated function
that replicates `Config.__eval__!/3` (set `{Config, :opts}` to the build's
environment and target, set `{Config, :config}` to `[]`, run the body,
read the accumulated configuration, and fall back to the script's value
when it returned a keyword list) and then Mix's final step: for each
literal application and key the script configures, deep-merge the result
into the application environment with `Config.Reader.merge/2` semantics.
The entry calls this function first. That needs native support for the
process dictionary with literal keys, `os:getenv/1`, and the built-in
functions `Config` and `Keyword` reach; library capture supplies the rest.

Environment variables (r410): `System.get_env/2` compiled from its
definition fails to type, because `case :os.getenv(name) do false ->
default; other -> List.to_string(other) end` cannot narrow `other` to the
charlist: the native type lattice has one `atom` type, so matching the
literal `false` does not remove the atom alternative. `System.get_env/1,2`
and `System.fetch_env/1` therefore have typed adapters, and `os:getenv/1`
has its own for Erlang callers. Singleton atom types would let the library
definitions compile and would help every `nil`, `false`, `:error`, and
`:ok` idiom, but they touch every place that handles `Type::Atom`, so they
are a separate PLAN item.

Process dictionary (r410): literal keys become cells of the same kind as
application environment cells (`EnvKey::Dictionary`), refined to a fixed
point from every stored value. `Process.get/2` evaluates its default first,
as an argument. Actor builds reject it until each actor carries its own
dictionary; a global cell would be shared across processes. With this and
the `++`/`lists:reverse` accumulator hints, `Config.__merge__/2` over
heterogeneous nested keyword lists passes native analysis, which is the
deep merge `config/runtime.exs` evaluation needs. Next: the frontend
wrapper that evaluates the script under `Config` and hydrates the
application environment cells.

config/runtime.exs (r411): the first version ran the script under the real
`Config` code with one accumulated keyword list, as `Config.__eval__!/3`
does. It typed and matched `mix run`, but the accumulated list held the
union of every configured value, and every `Keyword` and `lists` instance
over it was specialized for that union: the 13-line fixture generated
6.5 MB of Rust (597 functions), and the release build timed out. Part of
that came from per-position list facts (`ListPrefix`): an accumulator gets
a new layout, and so a new instance, at every recursive step. Dropping the
facts at recursive calls halved the size, but a run-length encoder in the
snippets then diverged: its `[{a, 2} | tail]` needs the facts to keep `a`
an integer, and without them every step nests the element union in a new
tuple. Dropping them only past a recursion depth still diverged, so the
facts stay; bounding such growth needs a widening that keeps convergence,
which is future work.

What brought the program to about 790 KB (194 functions) is a per-key
accumulator: the frontend rewrites each literal `config` call into deep
merges into one process dictionary cell per key, so each key's type stays
its own. Both merges are per key in `Config.__merge__/2` and Mix's
`hydrate_apps/1`, so the rewrite is exact. `config` returns the
previous configuration, so calls are accepted only where their value is
unused.

The `||` in `Config.get_opts!/0` (`Process.get(key) || raise ...`) needed
narrowing: the type lattice has one atom type, so the falsy clause could
not remove it. A case subject that can only produce known atoms (a
dictionary or environment read reporting a missing value, `os:getenv/1`'s
`false`) now loses its atom alternative once earlier clauses have matched
all of those atoms. Full singleton atom types remain a separate item.

Frame size (r414): with `config/runtime.exs` evaluated, the native Phoenix
probe got past it and past a frontend crash on Elixir's keyword form
`receive after: (...)` (r411), then stopped at a frontend frame of 578 MB,
over the 512 MB limit. Library capture reaches far more code: the profile
shows `idna_data` (an Erlang Unicode table in the `idna` dependency) at
109 MB, 99 MB of it in `lookup/1` alone, and `Postgrex.DefaultTypes` at
20 MB. In a sample frame, spans were 37% of the bytes, mostly the absolute
file path repeated in every node and null end positions. Frame protocol 2
writes a file table ahead of the packet, spans name files by index, and
null end positions are left out, which shrank the sample by 36%. That
leaves room for the probe; the frame will need further work as capture
reaches more of OTP, such as shorter node ids or not capturing data tables
like `idna_data:lookup/1` until a program needs them.

Literal module dispatch (r415): with frame protocol 2 the probe's frame
decoded, and analysis stopped at `Kernel.struct!/2` calling `__struct__/1`
on its module parameter, from `defexception`'s `exception/1`
(`struct!(__MODULE__, args)`) on the path from `Keyword.fetch!/2` raising
`KeyError`. Calls through module parameters now resolve when the module is
a literal at the call site, including through forwarding parameters. The
same path then stops at `Kernel.validate_struct!/3`, whose fallback clause
inspects the value `KeyError.__struct__/1` returned. That function builds
the struct with `Map.replace!/3` over its keyword argument, so the result
is typed as a map with an atom-typed `__struct__` field rather than a
struct layout, and native inspection cannot pick struct or map form
statically. Elixir's `Inspect` dispatches on the `__struct__` value at run
time. Keeping a struct layout through that dynamic update, or avoiding the
update where the fields are literal, is the next item.

Application startup (r418): with exception structs raised natively, the
probe passed `Keyword.fetch!/2` and stopped in `Keyword.validate!/2`. For an
empty option list, the `case` that builds its error message has no clause
an empty list can match, so it always raises, and the `raise` after it can
never run; the analysis still typed that unreachable `raise` and rejected
its argument. Calls after an always-raising argument, and statements after
an always-raising statement, are no longer lowered. The native probe then
reaches `Application.ensure_all_started/2`, which runs supervision trees,
and now reports that it requires the actor target. A Phoenix server needs
processes, so `phoenix-actor-probe` runs the same probe with the actor
target. It first stopped at the KeyError struct that `Keyword.fetch!/2`
raises, since actor builds rejected exception structs, which is the next
item.

Processes (r419): actor builds now raise and rescue exception structs, and
a process killed by one exits with `{exception, stacktrace}`. The
actor-target probe passes `Keyword.fetch!/2` and `Keyword.validate!/2` and
stops at `gen_server:call/3`, which the application controller uses. Actor
builds have no GenServer yet. By the owner's decisions, GenServer and the
application controller become runtime implementations written from
documentation and test suites, and nothing of OTP's is compiled.
[OTP behaviors](otp-behaviours.md) [Independent implementation](../decisions/0010-independent-implementation.md)

On 2026-12-03, a fresh actor-target analysis at `a921aba` staged the
same locked application and ran its production `exn check`. The
diagnostic run used a five-minute observation limit and reached it with
exit 124 and an empty diagnostic stream. At 259 seconds, the linked
BEAM frontend had used 567 CPU seconds and the compiler driver was
still waiting for its output. This run yielded no updated native
analysis diagnostic. Focused native GenServer, supervision, and
application startup fixtures have advanced since r419. The generated
application's native acceptance, including LiveView and PostgreSQL,
remains open. [Current probe receipt](../local/elixir-stdlib-prerequisites/phoenix-current-actor-check.output/)

A subsequent production actor check at `8d8c843` increased the diagnostic
observation window to 15 minutes. The run returned after 342.659 seconds
with `EXN-INTERNAL` for a duplicate `File.CopyError.message/1`. The build
directory held 1,001 BEAM files by the 60-second sample. Analysis produced
its diagnostic after that count had stabilized. As a cold control, the
small Mix fixture with two path dependencies completed `exn check` in
1.697 seconds and emitted Rust in 1.694 seconds in separate workspaces.
[Extended Phoenix result](../local/elixir-stdlib-prerequisites/phoenix-actor-fifteen-minute.output/) [Small Mix control](../local/elixir-stdlib-prerequisites/simple-mix-observation.output/)

A constant-returning entry added to the same Phoenix project reached a
separately chosen four-minute observation limit. The captured BEAM stack
was inside `beam_ssa_type` while `ExNative.Frontend.Capture.replay_origins/3`
recompiled a module to establish closure origins. The supplied entry
still included the project's application callbacks and runtime
configuration in its reachability roots. The watchdog captured part of
the stack before cleanup returned exit 137.
[Constant-entry watchdog receipt](../local/elixir-stdlib-prerequisites/phoenix-actor-leaf-four-minute.output/)

An instrumented full run entered project module loading at 39.0 seconds
and reachability at 43.2 seconds. It began 65 capture batches between
78.3 and 151.3 seconds and returned the same duplicate diagnostic after
359.9 seconds. The trace recorded selected call entries and omitted
their arguments. The uninstrumented check provides the elapsed time
without that tracing overhead.
[Frontend phase trace](../local/elixir-stdlib-prerequisites/phoenix-actor-phase-trace.output/)

A one-module Mix fixture reproduced the duplicate with a direct call to
`File.CopyError.message/1`. The project loader captured the stock
definition, then exchange added the independent File error helper under
the same arity. The exchange now keeps the helper in that case and
retains the captured module's other definitions. The focused fixture
emits Rust with zero original definitions, original macro expansions, or
unmeasured macro functions. The native executable matches BEAM's error
message byte for byte. The local `./test` run against the same candidate
source reused completed Nix outputs after the host reboot and passed all
175 Nix and five host checks in 17m25s.
[Duplicate control](../local/elixir-stdlib-prerequisites/file-helper-overlay-original.output/) [Native differential](../local/elixir-stdlib-prerequisites/file-helper-overlay-native-differential.output/) [Full suite receipt](../local/elixir-stdlib-prerequisites/file-helper-overlay-suite-reboot-resume.log)

Rechecking the same locked project with the updated packaged frontend
returned after 415.274 seconds. The actor analyzer reached
`Application.ensure_all_started/1` in `ExNativePhoenix.Reference.start/0`
and reported `EXN-APP` for the missing `:logger` application
specification. The Rust compiler binary and dependency lock were the
same as in the earlier check.
[Phoenix check with the helper fix](../local/elixir-stdlib-prerequisites/phoenix-actor-file-helper-overlay.output/)

## Sequenced path to Phoenix with strong linear performance

This sequence interleaves the Phoenix qualification gates with the open
independent-compiler, OTP, networking, and runtime-optimization items so
progress is measurable after each milestone rather than deferred until
the end:

1. **Closed-world config/module tracking + singleton-atom consumers (C5/C6):**
   Finish `EXN-CONFIG-MODULE` (decision 0011) and C6 dispatch narrowing so
   default-handler `Logger` startup (`{Logger.Formatter, %Logger.Formatter{}}`
   vs `:logger_formatter`) compiles cleanly.
2. **Rust-frontend Phoenix probe progress ratchet (interspersed gate):**
   `nix build .#phoenix-rust-actor-probe` runs the independent Rust compiler
   (`EXN_ELIXIR=/no/elixir EXN_FRONTEND=/no/frontend EXN_PARSER=/no/parser`,
   zero Elixir/Erlang/Mix tools in its build closure) against the staged
   `phx_new 1.8.17` source and locked dependencies for `--actor`. Baseline on
   2026-12-22: `MIX_ENV=prod target=actor exit=1 elapsed=0.337s` (down from
   415s on the BEAM capture probe), stopping at `EXN-FRONTEND`:
   `mix.exs: unsupported Mix project definition (unexpected declaration)`
   (`crates/exnative-cli/src/direct/project/manifest/computed.rs`).
   On 2026-12-23, adding locked Hex/Git/rebar3 (`.app.src`) dependency loading,
   Mix metadata key pruning, host-assisted manifest expansion, alias-valued
   module attributes, and module-body conditional definitions (`if`/`unless`
   around `def`/`defp`) cleared the root `mix.exs`, `deps/phoenix/mix.exs`,
   `deps/plug/mix.exs`, `deps/mime/mix.exs`, `deps/plug_crypto/mix.exs`, and
   `deps/telemetry/src/telemetry.app.src` (`490c6029`).
   Later on 2026-12-23, embedding pinned OTP 28 standard Erlang headers
   (`kernel`, `stdlib`, `public_key`, `ssl`), completing Erlang reader support
   for all 25 third-party `.erl`/`.hrl` files (`telemetry`, `telemetry_poller`,
   `plug_multipart`, `idna`, `mint_shims`, and `expo` yecc parsers), adding
   `Mix.Project.build_path/0` + `Path.expand/2` to build-config evaluation,
   supporting `@type`/`@spec` in `defprotocol`, supporting top-level
   `if`/`unless` with `Code.ensure_loaded?`/`function_exported?`/`Mix.env`,
   and making `exnative-eval` decode compiled modules lazily (`449.4s` ->
   `15.92s`, ~22x faster) cleared **100% of manifest loading, source parsing,
   and `config/config.exs` + `config/prod.exs` evaluation across the entire
   Phoenix app and all 44 locked dependencies**. Extending `exnative-expander`
   with `@type`/`@typep`/`@opaque`/`@typedoc`/`@deprecated`/`@dialyzer`/`@vsn`/`@behavior`
   and full Elixir typespec forms, `unquote_splicing` in definition fragments,
   built-in `Logger` macros, `Module.__put_attribute__` for `@attr` inside
   module-body code, compile-time stdlib evaluator builtins (`Macro.var/2`,
   `Path.join/1,2`, `Path.absname/2`, `System.version/0`, `System.otp_release/0`,
   `Kernel.inspect/1`, `String.split/2`, `Enum.into/2`, `math.log2/1`,
   `:erlang.binary_to_existing_atom/1,2`, `:erlang.system_info(:otp_release)`),
   >31-field structs in independent mode, and partial-file module publication
   in `Project::prepare` (breaking cross-file nested-struct cycles such as
   `Ecto.Query` <-> `Ecto.Query.Builder.OrderBy`) cleared `Ecto.Query`,
   `Ecto.Query.Builder`, `Ecto.Association`, `Ecto.Changeset`, `Phoenix.Router`,
   `Phoenix.LiveView`, and `Jason`. The probe now completes in `20.74s` and
   reaches `deps/ecto/lib/ecto/json.ex: unsupported a top-level for`.
   On 2026-12-24, adding top-level `=`/`for`/remote-call evaluation (`Module.create/3`),
   module-body dynamic `def`/`defp`/`defmacro`/`defmacrop` and `@spec`, built-in
   `Record` (`defrecord`/`defrecordp`/`is_record`/`Record.extract/2` over embedded
   OTP 28 headers), built-in `EEx` (`function_from_file`/`function_from_string`
   and pure Rust SmartEngine compilation), built-in `Mix.Task`/`Mix.Generator`,
   per-package `Mix.Project.config/0`, nested `defprotocol` and self-aliased
   nested `defmodule`, macros and `@attr` in bitstring specifiers, Erlang
   string-literal bitstring segments (`plug_multipart.erl`), dynamic `quote line:`,
   unquoted `@type`/`@spec`, `@attr.t()` typespecs, computed `defexception`,
   dotted `Left.unquote(name)(...)` fragments, `@derive Inspect`, Kernel `in`
   (range structs and non-literal bounds), remote Kernel macro captures,
   remote-call `reraise`, and expanded compile-time stdlib builtins brought
   22 locked Phoenix Hex packages (`bandit`, `plug`, `plug_crypto`,
   `thousand_island`, `websock`, `hpax`, `jason`, `decimal`, `mime`,
   `db_connection`, `dns_cluster`, `phoenix_html`, `phoenix_template`,
   `phoenix_pubsub`, `telemetry_metrics`, `nimble_pool`, `file_system`,
   `fine`, `esbuild`, `tailwind`, `elixir_make`, `cc_precompiler`) to 100%
   end-to-end `exn check --actor` expansion, alongside full `postgrex`
   (including `Postgrex.DefaultTypes` compile-time codegen) and `mint`
   expansion. `.#phoenix-rust-actor-probe` now runs in `35.85s` and reaches
   `deps/phoenix/lib/phoenix/test/conn_test.ex: unsupported a require of
   Elixir.ExUnit.Assertions, which the expander cannot tell is loaded`.
   A tenth batch added external function captures (`&Mod.fun/arity`) in
   attributes, `Macro.escape/1` for loaded and open-module structs,
   `ExUnit.Assertions` exports, `Application.app_dir/1,2`, `@on_definition`
   and `@after_verify` hooks, `Module.put_attribute/3` for `:doc` and
   `:before_compile`, shallow caller updates (`function`, `line`, `context`)
   and `Macro.expand_literal(s)/2` in `Macro.expand`, `Macro.Env` helpers
   (`has_var?/2`, `vars/1`, `required?/2`, `lookup_import/2`, `stacktrace/1`,
   `in_match?/1`), `Code.{can_await_module_compilation?/0, loaded?/1,
   ensure_compiled!/1, string_to_quoted(!)/1,2}`, scoped `:counters` and
   open-module host forwarding during macro evaluation, pure-Rust
   `EEx.tokenize/1,2` (including `<%!-- ... --%>` comments), non-Kernel and
   overridden `def*` module-body macro flattening (respecting quoted
   `imports:` metadata), `ExState` preservation across `Step::Conditional`,
   and additional compile-time stdlib builtins (`Enum`, `String`, `Path`,
   `Macro`, `Function.identity/1`, `Atom.to_string/1`, `IO`, `Kernel.inspect/2`,
   `:maps`, `:erlang.{phash2/1,2, term_to_binary/1, md5/1}`, `:crypto.hash(:md5, _)`,
   and `:exnative_bif`). All of `phoenix` 1.8.17, `ecto`, `ecto_sql`
   (including `Ecto.Schema`), `phoenix_ecto`, `expo`, `gettext`,
   `nimble_options`, `finch`, `phoenix_live_reload`, and `phoenix_live_view`
   (including `Phoenix.Component.Declarative` `attr`/`slot` and HEEx `~H`
   compilation via `TagEngine`) now expand cleanly. The actor probe then
   stopped at `Kernel.def/2` in LiveDashboard's `chart_component.ex`.

   The next frontend changes let `.#phoenix-rust-actor-probe` expand
   `ChartComponent`, `LayoutView`, and `PageBuilder`. The probe reached
   `phoenix_live_dashboard/lib/phoenix/live_dashboard.ex`, where the module
   reads its documentation from a relative `README.md` path. Reading the
   parent project's file leaves `Enum.fetch!/2` without the expected section.
   The source loader now resolves the path from the package that owns
   the source file. The project test reads the dependency's own README.

   On 2026-12-25 the isolated frontend probe resolved the dependency's
   README and progressed through Swoosh's mailbox preview and adapters.
   The frontend now handles compiled binary route patterns, overridable
   functions wrapped again by compile hooks, long literal spans in string
   sigils, public XML record layouts and first-only string replacement.
   The focused checks matched Elixir on 70 evaluator and 1,009 expander
   modules. The combined tree passed the full local suite in both
   configurations. The Phoenix application still fails the separate probe.

   The production probe exits 1 in `Swoosh.TestAssertions`, which
   imports `ExUnit.Assertions` unconditionally. The expander recognizes the
   export but cannot expand `assert_received/1`. Check zero-time selective
   receive, exported pattern bindings, pins, preservation of unrelated
   messages and the assertion error on a miss against pinned Elixir. Keep
   the dependency intact throughout the acceptance test.

   The actor runtime already handles the underlying selective receive.
   The macro must return the whole matching message and export the new
   bindings. A miss requires `ExUnit.AssertionError` and a non-consuming
   snapshot from `Process.info(self(), :messages)`. With 13 messages in
   arrival order, pinned Elixir reports the last ten and leaves all 13 in
   place. A custom error message replaces the generated one. A failed
   `refute_received` consumes the match. Check the exception fields and
   formatted output separately. Keep unsupported formatting explicit.
   Swoosh also uses `assert_receive/1` with a configured timeout and
   ordinary `assert/1`, which need separate coverage.

   The native and actor tests in `tests/project/builtin-stacktrace.ex`
   compare the failing built-in, its arguments, and the caller's source line
   with Elixir. The actor test in `tests/project/table-stacktrace.ex` covers
   missing and private ETS tables. It calls `:ets.info/2` to check existence.
   The actor test in `tests/project/table-existence.ex` covers the
   `case :ets.info(table)` check in `Phoenix.Config.cache/3`. It distinguishes
   a missing table from a private one and evaluates the argument once.
   Uses that need the metadata list itself remain unsupported.
3. **Unblock `:logger` + core OTP/Erlang prerequisites:**
   Land default-handler `Logger` startup and `:logger` application spec,
   application controller metadata (`:ets.lookup_element/4`, `:ets.match/2`),
   `:persistent_term`, `:counters`, `:atomics`, `:gen_statem`, and Rust
   Erlang-reader preprocessing for third-party dependencies (`telemetry`,
   `ranch`).
4. **Staged `--types gradual` with hot-path unboxed audit:**
   Keep `--types strict` as the fast default (unboxed structs, known-key
   maps including `assign/3`, fixed-width integers, zero-copy binaries).
   Add `--types gradual` to box *only* sites where static inference cannot
   prove a finite type (`conn.assigns`, `conn.private`, telemetry metadata,
   decoded SQL/JSON rows), emitting a per-site fallback report and auditing
   the HTTP/HEEx/Jason/Postgrex request path so hot paths stay unboxed.
5. **Networking & TLS on Tokio actors:**
   IPv4/IPv6 passive and active (`true`, `:once`, `N`, `false`) TCP/UDP,
   `reuseaddr`, iodata sends, DNS lookups and `:inet` address parsing/formatting,
   socket ownership transfer, socket options/buffers/linger/backlog/statistics,
   `:erlang.decode_packet/3` (including HTTP/1.1 lines), TCP `:packet` framing,
   `:file.sendfile/2,5`, and OTP-matching async TCP send queuing are now verified
   against pinned OTP 28.5.0.8 (`31bcc589`..`28dcc080`). Native `:ssl` /
   `:public_key` / `:crypto` TLS remains to be qualified.
6. **Staged Phoenix `phx_new 1.8.17` acceptance + matched linear benchmarks:**
   Qualify Stage A (Endpoint + Plug + HEEx + static assets over HTTP/1.1),
   Stage B (Ecto + Postgrex against real disposable PostgreSQL), and
   Stage C (WebSockets + PubSub + LiveView `/counter`). At each stage,
   compare single-request latency, low-concurrency linear throughput,
   cold startup, and artifact size against pinned BEAM alongside
   `core_math_rs` and cursor/small-int emitter optimizations.
