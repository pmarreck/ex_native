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
   port of original Elixir or Erlang code. The reached String Myers
   adapter reports `adapted:List`. The snippet check requires that
   marker, and the original-code report gives adapted adapters their
   own count.

`./test` reports the three totals and the most-reached sources. When ours
replaces a library module, (1) falls; when our frontend expands macros
with our own `Kernel`, (2) and (3) fall. The check fails once a total
that reached zero rises again.

## Status (2026-11-27)

Kinds 1, 2 and 4 are counted for every program the project check emits,
from the `original` field of the `reachability.json` that `emit-rust`
writes beside each one (`tests/original-code/measure.sh`), so new
fixtures are counted without being listed and a missing report fails
the check. Kind 3 and the Phoenix probe, whose analysis does not finish
yet, are open PLAN items; until they land, the report printed by `./test`
says what it does not cover.
