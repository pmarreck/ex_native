# Measuring original code in native output

Decision 0010 drives original Elixir and Erlang code out of native output.
The measure tracks four kinds, per program in the test corpus and for the
Phoenix probe, from the reachable program only:

1. **Library functions:** reached functions compiled from captured Elixir
   modules or translated Erlang modules. The frontend already marks these
   definitions `library`; the analysis reports them in its reachability
   evidence, grouped by module.
2. **Injected definitions:** reached functions that standard macros add to
   other modules. Elixir 1.20.5's debug information records them: on a
   module that calls `use GenServer` and `defstruct`, `child_spec/1`,
   `handle_call/3`, `handle_cast/2`, `handle_info/2`, `terminate/2`, and
   `code_change/3` carry `context: GenServer` and a `file` naming
   `lib/elixir/lib/gen_server.ex` with a line, and `__struct__/0,1` carry
   `context: Kernel`. User-written definitions carry neither. A
   definition whose context is a module of Elixir's own library counts.
3. **Injected expressions:** standard macro expansions inside user
   functions, such as `if`, `unless`, `|>`, `&&`, `for`, and `with`. Their
   expansions carry no quote context in the expanded code (`if` in a user
   function shows none), so the frontend counts them as they happen with
   an Elixir compiler tracer, which reports each `remote_macro` and
   `imported_macro` expansion with its module, attributed to the
   enclosing definition.
4. **Adapted runtime code:** native adapters whose implementation is a
   port of original Elixir or Erlang code. The original-code report
   gives these adapters their own count. A collection coverage control
   inserts a synthetic `adapted:List` entry and verifies that the
   checker rejects it. The String Myers snippet now exercises the
   independent implementation and requires clean reachability evidence.

`emit-rust` writes these measures into `reachability.json`, and
`exn explain-reachability` returns the same evidence. The `original`
field records library, injected and adapted definitions. The frontend
attributes observed stock macro expansions to their enclosing definitions
in `original_macro_expansions`. `unmeasured_macro_functions` lists the
reached definitions for which the frontend cannot establish a trace,
including definitions loaded from cached BEAMs. This distinction keeps
missing trace evidence from counting as an observed zero.

The r479 project report covers 32 programs. It records zero library
functions or adapted adapters, six injected definitions, 77 observed
stock macro expansions, and 57 reached functions without a trace.

The collection gate checks 39 programs in each native build configuration
after their BEAM differential checks succeed. It requires a zero count
for each kind of original code and for unmeasured definitions. Its
controls reject reports with an observed stock macro, an adapted
definition, an injected definition, an unmeasured function or missing
evidence. See [the collection milestone](own-stdlib.md).

### Project enforcement

The project check now requires a complete report for every program.
The December 18 comparison covered 152 ordinary programs in each of
the default and safe profiles. Both had zero library functions,
injected definitions, adapted adapters, stock macro expansions and
unmeasured definitions. The Phoenix probe remains outside this summary.

The stock compiler runs a positive control in the supervised OTP
fixture. Its runtime configuration must expand Kernel.if/2 exactly
once. The aggregate checks the exact program, entry, trace and absence
of other original code. It requires this control once and retains its
report in `original-code/stock-control.json` alongside the independent
summary. An ordinary program with the same directory name still counts.

`tests/original-code/measure.sh` rejects every nonempty source category,
including unknown categories. Missing fields, malformed counts and
unmeasured functions also fail. The controls in
`tests/suite/project-artifacts.sh` exercise each failure, including
a missing, duplicate or contaminated stock control.

The independent compiler checks the final reachable definitions before
emission on both targets. It reports the offending function for original
code, a stock expansion or missing evidence. Unreachable definitions do
not enter the report. Explicit frame comparisons and the separate stock
compiler retain their own measurement paths.

The direct frontend constructs definitions with an empty stock expansion
record because its compiler inputs exclude the stock frontend. The
provenance check catches a contradictory report. The separate Nix input
check verifies the dependency boundary. All 248 project source packages
and diagnostics matched byte for byte with the guard enabled. In a
separate fault injection build, each target accepted a clean entry and
rejected the three contaminated entries before writing Rust.
