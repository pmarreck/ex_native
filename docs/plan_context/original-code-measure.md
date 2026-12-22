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

`tests/original-code/measure.sh` summarizes all four measures and the
unmeasured definitions for every program the project check emits. New
project fixtures enter the summary automatically. The script fails if
a report lacks any required evidence field, and when a measure that has
reached zero across the corpus rises: any library function or adapted
adapter in any program. Injected definitions, observed macro expansions
and untraced functions have not reached zero, so they are reported but not
yet enforced. Controls in `tests/suite/project-artifacts.sh` show the
summary rejecting a library function and an adapted adapter and accepting an
injected definition. The Phoenix probe remains
outside the project summary.

The r479 project report covers 32 programs. It records zero library
functions or adapted adapters, six injected definitions, 77 observed
stock macro expansions, and 57 reached functions without a trace.

The collection gate checks 39 programs in each native build configuration
after their BEAM differential checks succeed. It requires a zero count
for each kind of original code and for unmeasured definitions. Its
controls reject reports with an observed stock macro, an adapted
definition, an injected definition, an unmeasured function or missing
evidence. See [the collection milestone](own-stdlib.md).

### Project enforcement on December 18, 2026

Extend original-code enforcement to the wider project corpus, resolve
unmeasured macro expressions in reached definitions, and ratchet injected
definitions and macro expansions once they reach zero; library functions and
adapted adapters fail the project summary since dfab644.
