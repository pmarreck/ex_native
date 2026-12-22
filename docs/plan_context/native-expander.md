# ExNative's own macro expander

Step 4 of [our own frontend](native-frontend.md), under
[decision 0010](../decisions/0010-independent-implementation.md): a macro
expander with our own `Kernel`, and a compile-time evaluator for the
macros of user code and dependencies. This note proposes how to build it
so that it reproduces Elixir exactly, as the parser does, and asks the
owner three questions that shape it (at the end). Drafted 2026-12-12.

## The target: what Elixir's expansion leaves

The frontend already consumes Elixir's expansion. For each module it
compiles it reads the debug info Elixir writes into the module's BEAM,
`{:debug_info_v1, :elixir_erl, {:elixir_v1, info, typespecs}}`
(`frontend/capture.exs`). `info.definitions` holds every function and
macro's clauses after expansion; the rest of `info` holds the module's
attributes, struct, behavior and `@impl` facts, deprecations, the
clauses known unreachable, and its file and position.

The expanded clauses show what an expander must reproduce. For

```elixir
defmacro twice(x), do: quote(do: unquote(x) + unquote(x))
def a(x) when is_integer(x), do: twice(x) |> Integer.to_string()
def c(map) do
  with {:ok, v} <- Map.fetch(map, :k), true <- v > 0 do
    if v > 10, do: :big, else: :small
  end
end
```

the debug info holds, among others:

- the pipe and the user macro expanded, with the macro's code carrying
  `context: Sample` and the imports it saw, `imports: [{1, Kernel},
  {2, Kernel}]`;
- `Integer.to_string/1` written as `:erlang.integer_to_binary/1`, one of
  the inline rewrites of `elixir_rewrite.erl`, and `>` and `+` as calls
  to `:erlang`;
- `if` lowered to `case` with `optimize_boolean: true` and
  `type_check: {:case, :if}`, and its clauses ordered `false` then
  `true`;
- every variable numbered, `{:v, [version: 1, line: 7, column: 16], nil}`,
  and the `with` and `case` themselves carrying the version counter;
- `with` kept as a special form.

Measured 2026-12-12: compiling the 337 programs under `tests/m2`,
`tests/m5` and `tests/stdlib` through the frontend's own
`ExNative.Frontend.Capture.compile/2`, with a compilation tracer taking
each module's bytecode as Elixir defines it (`{:on_module, bytecode, _}`),
gives 455 modules (450 distinct names) with 1,907 definitions. Two
recordings were byte for byte the same in deterministic external term
format, and each module's file is the program's relative path, so a
recording depends neither on the run nor on where the corpus lives. The
payload is therefore an oracle in the parser's sense: our expander must
produce the same `info` for each module.

## Elixir's expansion, by part

| part | where in Elixir | size |
| --- | --- | --- |
| special forms | `elixir_expand.erl` (and their documentation in `kernel/special_forms.ex`) | 1,353 lines |
| definitions and clauses | `elixir_def.erl`, `elixir_clauses.erl` | 517 and 620 lines |
| modules, attributes, compile order | `elixir_module.erl` | 677 lines |
| imports, requires, macro dispatch | `elixir_dispatch.erl`, `elixir_import.erl` | 447 and 335 lines |
| inline rewrites | `elixir_rewrite.erl` | 363 lines (161 entries) |
| `Kernel` | `kernel.ex` | 7,111 lines, 91 macros |

The special forms `elixir_expand.erl` handles are `=`, `^`, `_`, `|`,
`::`, `{}`, `%{}`, `%`, `<<>>`, `&`, `fn`, `case`, `cond`, `receive`,
`try`, `for`, `with`, `quote` and `unquote`, `alias`, `import`,
`require`, `super`, `__block__`, `__aliases__`, `__MODULE__`, `__DIR__`,
`__ENV__`, `__CALLER__`, `__STACKTRACE__` and `__cursor__`, besides
variables, literals, local and remote calls. Everything else a program
writes is a macro: `defmodule`, `def`, `if`, `|>` and the rest of
`Kernel`, and the macros of the standard library and of the program and
its dependencies, which run Elixir at compile time.

## Proposed stages

1. **The expansion oracle (tests only).** Record the payload of every
   module the corpus compiles: the programs above, ExNative's own
   standard library (`frontend/stdlib`), and the Mix projects the
   project scheduler compiles, through the frontend's own compile path
   with the tracer above. A check records twice and requires the two to
   be equal, and the recordings become the comparison's input, as the
   parser oracle's are.
   Since 2026-12-12 `expanderRecordings` records the programs and the
   standard library (`tests/expander/oracle.exs` and `record.sh`) as the
   packaged frontend compiles them, each program in a VM and working
   directory of its own: 338 recordings, 480 modules, 2,801 definitions.
   The frontend runs without the compiler, so it parses with Elixir's
   parser and the recordings do not change with ours. In the standard
   library's recordings the frontend's directory becomes `frontend`, as
   native stack frames name those files, and only `ExNative.Std` modules
   are kept, as compiling them also compiles a module of the frontend's
   own. A recording that still holds the path of the frontend, of the
   programs or of its working directory fails, and the `expanderOracle`
   check records everything again from a copy of the programs elsewhere
   and requires the same bytes. Controls: a program whose module body
   reads its working directory is refused, and one whose body draws a
   random number records differently in two runs.
   The same day the recordings took in the 20 fixture Mix projects that
   `projectScheduler` checks (under `tests/project`, `tests/stdlib` and
   `tests/scheduler`): each is built from a copy of its own by the
   frontend's project scheduler, dependencies first, and every module the
   build writes with Elixir's debug info is recorded, with the project's
   directory removed from its paths and the build path's written
   `_build/`; Erlang dependencies carry Erlang's debug info and are left
   to the Erlang frontend. A project that fails to compile, as two of the
   scheduler's fixtures do on purpose, records only that it failed.
   The Phoenix acceptance application joined them on 2026-12-12, once
   Elixir's expansion of it recorded the same in every run. Recorded
   twice in the sandbox before that, 4 of its 970 modules differed:
   - In three template modules, `__mix_recompile__?/0`, which
     `Phoenix.Template`'s `embed_templates` defines, compares an MD5 hash
     of the absolute paths of the templates, so it changes with where the
     application is built. Every project now builds under
     `$TMPDIR/expander-projects/NAME`, the same path in every sandbox.
   - In `Postgrex.ErrorCode`, the clauses of `name_to_code/1` came in
     another order. They are defined by iterating the map
     `Enum.group_by/2` returns, keyed by the error names as atoms, and on
     the pinned OTP a map's atom keys, in a small map or a large one,
     iterate in the order the atoms were created. Creating a project's
     atoms first, in order, as `tests/scheduler/atoms.exs` does for the
     scheduler's oracle, is not enough: 8 of the 257 names (`warning`,
     `internal_error` and others) exist before anything runs, created as
     the VM starts, in five different orders over 12 starts. The
     recordings therefore put the clauses of a definition that runs the
     same in any clause order in the order of their arguments: one whose
     clauses all match literal arguments alone, without guards, and
     never the same ones, so that any call matches at most one clause.
     Any other definition keeps Elixir's order, which may change what
     runs; controls run by the check show that a guard, a variable or a
     repeated literal keeps it, and mutants that never or always reorder
     fail them. Our expander will be compared in the same canonical form.
   Each project still builds twice, the second build creating the first
   one's atoms first, so that a macro iterating a map of atoms the
   project itself creates defines its clauses in one order. After the
   change the check's second recording and six rebuilds of the
   recordings were each the same as the first; before it, the third
   rebuild already differed.
2. **Special forms and definitions.** An expander in Rust over our
   parser's trees: the special forms, variable versions and hygiene, the
   lexical environment (aliases, imports, requires), and collecting each
   module's definitions into `info`. A comparison tool reads the oracle
   and fails on a module whose `info` differs, keeping lists of the
   modules that match, as the parser's comparisons keep
   `matching-SET.txt`, with floors so that coverage only grows.
   Begun on 2026-12-13 in `crates/exnative-expander`, compared by the
   `expanderComparison` check (`crates/exnative-expander-tools`). It
   takes a file whose top level only defines modules, which Elixir
   expands on a fast path of its own (`elixir_compiler:expand_defmodule/2`,
   whose module annotation is the `defmodule` call's line and column), and
   module bodies of `def` and `defp` clauses. In them it expands blocks;
   matches, nested and parallel, with pins, `_` and repeated variables;
   variables and their versions, with what a call's arguments define
   readable after it; tuples and lists; aliases, `__MODULE__` and
   `__DIR__`; local calls; Kernel's functions and remote calls, with
   Elixir's inline and argument rewrites; anonymous calls; and guards,
   which may call only Erlang's guard functions. It orders definitions as
   `elixir_def:fetch_definitions/2` does, by name and arity reversed, and
   lists the private functions no public one reaches as the type checker
   does (`unreachable`). Anything else stops the module as unsupported,
   never guessed.
   Of the 464 modules recorded (the programs' 457 and the 7 of the
   expander's own cases, `tests/expander/cases`), 74 expand exactly as
   Elixir expands them and none differs. The 390 unsupported stop first
   at `for` (88), `fn` (56), scripts the frontend wraps in a module (55),
   bitstrings (44), captures (25), maps (24), module attributes (18) and
   structs (13), among others. `tests/expander/matching.txt` lists the 74,
   and the check requires exactly those, so that a module that stops
   matching or starts to fails until the list says so. The expander's
   tables are checked against their pinned sources as well: Kernel's
   functions and macros, Application's macros and the special forms
   against `__info__/1` (`tests/expander/kernel-info.exs`), the inline and
   rewrite rules against `elixir_rewrite.erl`, and the guard functions and
   operators against OTP's `erl_internal.erl`. Controls: nine mutants of
   the expander each fail the check: versions counted from 1,
   definitions in ascending order, no unreachable functions, a missing
   inline rule, the call's metadata on the dot of an imported call, a
   call's arguments' variables left unreadable after it, and a guard
   function, a Kernel function and an inline rule left out of their
   tables where no program reaches them. The cases exist so that rules
   the programs do not reach have a module to fail on: until
   `call-argument-variables.ex` called a remote function with two
   arguments, the sixth mutant passed.
   The constructs of `->` clauses followed the same day
   (`crates/exnative-expander/src/branches.rs`): `case`, `cond`,
   `receive` with `after`, and `fn`. Each clause's head is a pattern with
   its guard, or for `cond` and `after` an expression, and the variables a
   clause defines do not outlive it while the version counter keeps
   counting; the construct takes the counter after its clauses as its own
   version. With them 92 of the 465 modules match (the cases now hold
   eight) and none differs; the first unsupported forms are now `for`
   (91), scripts (55), bitstrings (54), captures (35), maps (31), `try`
   and function bodies with `rescue` (34), module attributes (18) and
   structs (17). Four more mutants fail the check: clause variables left
   in scope after their clause, a construct that takes no version, and
   `after` and `cond` read as patterns. Three fail only on
   `tests/expander/cases/branches.ex`.
   Comprehensions came next (`crates/exnative-expander/src/comprehensions.rs`):
   generators, whose enumerable cannot make readable what it binds, with
   patterns and guards; filters; the `into`, `uniq` and `reduce` options;
   the `into: []` Elixir writes out when the value is used; and a
   comprehension in statement position, even as `_ = for ...`, which
   collects nothing and loses a `uniq: true`. All 91 modules that stopped
   at `for` now pass it, though most stop further on; 95 of the 466 match,
   and none differs. Bitstrings, string interpolation among them, are the
   first unsupported form of 84 modules. Four mutants fail the check: no
   `into: []`, statements expanded as values, an enumerable's variables
   readable after it, and `uniq: true` kept in statement position; two of
   them only on `tests/expander/cases/comprehensions.ex`.
   Bitstrings followed (`crates/exnative-expander/src/bitstrings.rs`):
   each segment's type specification normalized as Elixir writes it
   (`integer-size(8)` and the like, with empty metadata), the inferred
   type of a segment without one, marked `inferred_bitstring_spec`, the
   alignment Elixir computes into the bitstring's metadata, nested
   bitstrings spliced where it allows, sizes a pattern reads from its
   earlier segments (under Elixir's `bitsize` prematch, which refuses a
   variable from outside the pattern unpinned), and the size it infers
   for a pinned binary. Interpolation calls `Kernel.to_string/1`, a
   macro, so interpolated strings wait for Kernel's macros. 115 of the
   467 modules match and none differs; function bodies with `rescue`,
   `catch`, `after` or `else` are now the first unsupported form of 85
   modules. Five mutants fail the check, three only on
   `tests/expander/cases/bitstrings.ex`.
   `try` followed, with function bodies that rescue, which Elixir writes
   as a `try` marked with the definition's kind: `rescue` in each form
   Elixir normalizes (a bare alias or list becomes `_ in [...]`, a single
   alias a list of one), `catch` with `:throw` as the kind it leaves out,
   `else`, and `do` and `after` bodies whose variables do not outlive
   them. `__STACKTRACE__` is readable only in `catch` and `rescue`. 210
   of the 468 modules match and none differs; scripts, maps, captures
   and structs are now the first unsupported forms. Four mutants fail
   the check, two only on `tests/expander/cases/try.ex`; one, which
   leaves `__STACKTRACE__` readable after a `rescue`, survives, because
   it only accepts programs Elixir rejects, and the comparison does not
   yet compare rejections.
   Maps followed (`crates/exnative-expander/src/maps.rs`): literals and
   updates, whose map and values expand together as one call's
   arguments, so a value cannot read a variable its map defines, with
   Elixir's checks of pairs and of pattern keys. 236 of the 469 modules
   match and none differs. Scripts, structs and captures are now the
   first unsupported forms. Two mutants fail the check: an update's map
   expanded apart from its values, and an update written without its
   inner list.
   Captures followed (`crates/exnative-expander/src/captures.rs`):
   `&fun/arity` and `&Mod.fun/arity` as Elixir writes them, inlined where
   Kernel's are; a capture whose arguments are `&1` to `&n` in order, as
   the function it names, unless that is a special form such as `{}`;
   and every other capture as the `fn` it stands for, whose arguments are
   variables numbered by the module's counter. Every macro expansion
   advances that counter, and the module body expands before its
   definitions run, so each `def` and `defp` advances it before any
   function body expands. Elixir's type checker reads `&fun/arity` as a
   local reference, so the unreachable list does too. 270 of the 470
   modules match and none differs. Five mutants fail the check, three
   only on `tests/expander/cases/captures.ex`.
   Structs came next, the part that needs no struct's definition: a
   struct in a pattern, named by an alias, a variable or a pinned
   variable, and a struct's update, whose keys Elixir checks against the
   struct only outside a function. A struct built outside a pattern takes
   the struct's default fields, which Elixir reads from the loaded
   module; that came after. 288 of the 471 modules matched and none
   differed.
   Two mutants fail the check, a `__struct__` key kept and a pinned name
   refused, both only on `tests/expander/cases/structs.ex`; a third, the
   name and map expanded apart rather than as one call's arguments,
   cannot fail: in a pattern Elixir expands arguments one after another,
   and elsewhere a struct's name is an atom.
   A struct built outside a pattern followed, for the structs of Elixir's
   application: `crates/exnative-expander/src/structs_table.rs` holds each
   one's fields, which are required, and their defaults, as pinned
   Elixir's `__struct__/0` and `__info__(:struct)` give them.
   `tests/expander/structs.exs` prints that file, and the comparison check
   fails unless the committed table is its output byte for byte, so a
   struct Elixir adds or changes cannot be missed. The expander puts the
   defaults of the fields not given before the given pairs, sorted and
   escaped as code (`elixir_quote:escape/3`: a map as `%{}`, a tuple of
   three or more as `{}`, a function as its `&` capture), as
   `elixir_map:load_struct/4` does, and rejects a key the struct lacks or
   a required one left out. A struct the module being defined declares,
   or another module of the program, needs `defstruct`, which is not
   supported yet. 324 of the 471 modules match and none differs. Four
   mutants fail the check: defaults unsorted or after the given pairs, a
   tuple of eight escaped as a tuple, and a function's capture without
   `no_parens`; one of them only on `tests/expander/cases/structs.ex`.
   Rejections came next, the other half of matching Elixir: rejecting
   what it rejects, with the errors it reports. Most of Elixir's
   expansion errors are a `file_error`, which stops the file at once. The
   rest are a `function_error` or a `module_error`: an undefined
   variable, `__STACKTRACE__` outside a rescue, a pin outside a match, a
   bitstring's types, a bodiless head's patterns. Elixir logs each,
   expands on with a stand-in, and fails the module at its end ("cannot
   compile module X (errors have been logged)"), which stops the file;
   outside a function or a module they are a `file_error`. A few stop
   the file with an exception instead: `__struct__/1` raising for a key
   the struct lacks or a required one left out, a module named `nil`, and
   Elixir's own code failing on what it did not expect. So for a file
   Elixir reports every recoverable error up to the end of the first
   module that fails, then a fatal one or the exception if one comes, and
   nothing of the modules after it. The expander does the same
   (`crates/exnative-expander/src/lib.rs`): each error takes the kind
   Elixir's call site gives it and the line and column of the metadata
   Elixir passes there, recoverable ones go into a list the environment
   shares, and a file's expansion is its modules or the errors and
   exception that reject it.
   `tests/expander/rejects` holds programs Elixir rejects, each in a
   directory named by the reason of its first error, `raises` for those
   that only raise and `multiple` for those with several. The oracle
   records Elixir's errors and exception for each (`oracle.exs reject`),
   and fails when Elixir compiles one. The comparison requires the
   expander to reject each with errors at the same lines and columns, in
   the same order, with the same exception and the reason its directory
   names; the cases it rejects so are exactly those
   `tests/expander/rejecting.txt` lists. Every reason the expander's
   source can reject for has a case, but for those
   `tests/expander/uncovered-reasons.txt` lists, each with why no source
   reaches it yet; the check fails when a reason has neither, when one
   is spelled other than as a literal at its call, and when a listed
   reason gains a case or leaves the source. The cases found six places
   where the expander differed: an anonymous call in a guard, `for`'s
   options, a repeated key's error, a bodiless head's patterns, a
   definition changing its kind, and a struct's keys. 86 cases match and
   324 of the 471 accepted modules still do. Ten mutants fail the check,
   among them every recoverable error made fatal, the modules after a
   failing one expanded, a fatal error dropping those logged, bodiless
   heads logged out of their names' order, and the `__STACKTRACE__`
   mutant that survived before.
   Elixir's wording of each error is not compared yet; positions and
   reasons are.
   Scripts came next (`crates/exnative-expander/src/scripts.rs`), as the
   frontend compiles them (`split_script_entry/2` in
   frontend/capture.exs): a file whose top level holds code beyond module
   declarations and lexical directives has its statements, directives
   included, wrapped as the body of `__exnative_script__/0` in a module
   named `ExNative.Script.S` and the uppercase hex SHA-256 of the file's
   path, unless its one statement calls a function of a module it
   declares, which then runs with no wrapper. The SHA-256 is the
   expander's own (`crates/exnative-expander/src/sha256.rs`, FIPS 180-4),
   checked by the standard's test vectors and by every script's
   recording, whose module name Erlang's `crypto` computed; a mutated
   round constant fails 78 comparisons. 349 of the 474 modules match and
   none differs. A script with a directive at its top level still waits
   for top-level directives, so the comparison cannot see the
   directives in a wrapper's body; a unit test does. Two cases cover the
   entry without a wrapper and a single call to a module the file does
   not declare.
   The directives `alias` and `require` came next
   (`crates/exnative-expander/src/directives.rs`), in module bodies,
   function bodies and at a file's top level, with their options, the
   multi-alias `alias Base.{A, B}`, and Elixir's errors for each. Their
   order is Elixir's: a file's top level expands whole before any module
   compiles (`elixir_compiler:compile/4`), and a module's body expands
   whole before its definitions run, so a directive's error stops the
   file before an earlier module's or definition's error is reported,
   and a top-level `require` of a module the file defines finds it not
   yet loaded. Each `defmodule` captures the aliases before it, and a
   module compiled off Elixir's fast path takes its alias's metadata
   (`Kernel.defmodule`'s `module_meta/1`). Whether a module can be
   required, the expander knows for Kernel and for the modules the file
   compiled before; a call to a required module whose macros it cannot
   know, one the expander did not expand, is not expanded, since it may
   be a macro's. A case for each construct that holds an alias shows how
   far it reaches; Elixir's rules held throughout. 358 of the 484
   modules match and none differs, and the 97 programs Elixir rejects
   are rejected as Elixir rejects them. Nine mutants fail the check:
   aliases not looked up, pushed twice, or recorded nowhere, the module
   body or the top level expanded and compiled in one pass, either
   module metadata always taken, requires or context modules not
   recorded, and loaded modules ignored.
   `import` followed (`crates/exnative-expander/src/imports.rs`): a
   module's functions and macros imported whole, by `:only` (a list,
   `:functions`, `:macros` or `:sigils`) or `:except`, which applies to
   what is already imported, never a name that begins with an underscore
   in a whole import nor a special form, and the module required. The
   modules it can import are Kernel and Bitwise, whose tables pinned
   Elixir's `__info__/1` checks like Kernel's, and those the file
   compiled before, whose public functions the expander knows. A local
   call or capture looks itself up in every import: a name two modules
   give is ambiguous, an error, and an imported function a function
   calls is recorded, so that a local definition of the same name and
   arity fails the module at its end, as Elixir's
   `ensure_no_local_conflict/3` does, Kernel's imports included, in the
   reverse order of the names, after the heads without bodies. 364 of the
   488 modules match and none differs, and the 103 programs Elixir
   rejects are rejected as Elixir rejects them. Six mutants fail the
   check: conflicts logged in name order, imports not recorded, the
   first of two imports taken, `:except` applied to the whole module,
   underscored names imported, and Bitwise unknown.
   Warnings followed. Every warning Elixir's expansion emits goes through
   `elixir_errors:file_warn/4`, which names the Erlang module that words
   it and the reason, then emits the diagnostic; the oracle traces both
   calls as it compiles each program and records each warning with that
   module, its reason, file, position, span, message and the function it
   is in (`ExpansionOracle.warnings/1`). Those of `Module.Types`, which
   checks a module after it expands, are not the expander's. The expander
   keeps a file's warnings in Elixir's order
   (`crates/exnative-expander/src/warnings.rs`), and the comparison
   requires them to be Elixir's wherever the expander emits their reason,
   for every program whose modules all match. The first reasons are the
   variables' (`crates/exnative-expander/src/unused.rs`): variables
   defined and never read, warned of at the end of a definition's body
   and of each clause, where a variable from before the clause that the
   clause read counts as read; underscored variables matched twice or
   read; and a size that reads a variable from before the match
   unpinned. Elixir walks its map of unused variables in term order up to
   32 keys and in hash order beyond, so a walk of more keys that warns
   more than once leaves the file's warnings unsupported, as does the
   span of a name that is not ASCII, whose end Elixir counts in grapheme
   clusters. Three reasons followed that need no tracking: `:uniq` given
   to a comprehension whose value is not used, a capture by arity whose
   module is neither an atom nor a variable, and a `__struct__` key given
   to a struct, which Elixir warns of with the file alone, outside any
   function. Then the unused directives, which Elixir's lexical tracker
   finds (`crates/exnative-expander/src/lexical.rs`): each `alias`,
   `require` and `import` registers itself unless `warn: false` says not
   or a macro wrote it; an alias is used by any lookup, an import by each
   call dispatched through it, Kernel's `def` and `defmodule` macros
   included, and a require by a reference to its module at compile time,
   a macro called or the module named or called outside a function. The
   tracker is the file's, not the scope's, so a later import of a module
   replaces the entry of an earlier one, and any later dispatch through it
   counts. At the file's end Elixir warns of the unused aliases, then
   imports, then requires, each sorted, with the file alone as their
   place. Of the 269 programs expanded whole, all 10 with warnings warn
   as Elixir does (tests/expander/warned.txt), and none warns otherwise.
   Eighteen mutants fail the check, among them reads not marked, clauses
   not passing reads up, pins ignored, the walk reversed, a struct key
   warned in its function, alias lookups or dispatches not marking use,
   imports merged rather than replaced, `def` not dispatched through
   Kernel's import, a runtime reference using a require, and `warn:
   false` ignored.
   The warnings of a program Elixir rejects are compared too, those it
   emitted before it stopped, once the expander rejects it as Elixir
   does. The comparison now wraps a rejected script's statements in a
   module as the frontend does, as it already did for the programs Elixir
   compiles; a new case is such a script, which warns of a complex module
   in a capture before it reads an undefined variable. Of the 107
   rejected programs, the 4 with warnings the expander emits warn as
   Elixir does, the other three of variables left unused in the
   definition that holds the error; a fifth warns of an unknown bitstring
   type, which the expander does not emit yet. A mutant that drops a
   failing module's warnings fails the check.
   Then the warnings of code out of place. A number, a string or a
   variable before the end of a block, whose value nothing uses, Elixir
   judges on the code before it expands; `0.0` in a pattern matches
   `+0.0` alone, where `+0.0` and `-0.0` are numbers a pattern takes
   unexpanded and so do not warn; and `elixir_def` warns of a clause
   apart from the others of its function, with the file alone, when the
   definition stored last is another: of another name, of the same name
   and another arity, or the same one when the clause is a head without a
   body. The definitions moved to `crates/exnative-expander/src/functions.rs`
   to keep `definitions.rs` small, with the one stored last beside them,
   and a new case, tests/expander/cases/warnings-blocks.ex, warns each
   way. Five mutants fail the check: a head warned of after any clause,
   the last definition never recorded, no warning for a literal or for a
   variable, and `0.0` left unwarned.
   Then six warnings of mistaken or deprecated code. As `elixir_expand`
   does, the expander warns of `True`, `False` or `Nil` as an alias,
   which names a module rather than the atom it reads as; as `elixir_fn`
   does, of a remote capture of arity 0 written with parentheses,
   `&Mod.fun()/0`; as `elixir_bitstring` does, of a bitstring type
   written with empty parentheses, and of a name that is no type written
   as a variable, which Elixir calls as a macro of no arguments before it
   rejects the name; and as `elixir_import` does, of a function an
   import's `:only` or `:except` lists twice, and of one its `:only`
   lists that the module does not export, in the order Elixir's fold
   leaves them, the last first. Elixir warns of an import's options
   whatever its `warn:` option says, which only the lexical tracker
   heeds. A new case, tests/expander/cases/warnings-deprecated.ex, warns
   each way but the unknown type, which the rejected program naming one
   already does. All 17 programs with warnings now warn as Elixir does,
   the 5 rejected ones included, and 372 of the 496 recorded modules
   match. Seven mutants fail the check: each of the six warnings left
   unemitted, and an import's options kept in their written order.
   Then the two warnings of `elixir_clauses` for `try`, which name the
   file alone: a `try` whose only clause besides `do` is `else`, which a
   `case` says plainly and Elixir means to reject in its next major
   version, and a `rescue` after a `catch`, warned of once, both named
   after the definition when the `try` is the one a definition's body
   makes. A new case, tests/expander/cases/warnings-try.ex, warns each
   way and has a `try` whose `rescue` comes first, which does not warn.
   All 18 programs with warnings warn as Elixir does, and 373 of the 497
   recorded modules match. Four mutants fail the check: each warning left
   unemitted, the warning named after `try` in a definition, and a
   `rescue` before a `catch` warned of instead.
   Then the local call that has neither a definition nor an import,
   which Elixir's type checker rejects once the module is expanded
   (`crates/exnative-expander/src/undefined.rs`): a module error at each
   such call, the module failing at its end. The checker visits the
   public definitions in order, a definition a call reaches when the call
   is visited, then the private ones nothing reached, last first; within
   a definition, the code in the order it runs. It visits a `case`'s
   subject again before each clause's body and once more at its end, and
   a `cond`'s condition again for what is true and, unless it is the
   last, what is false after it, logging the calls in them each time,
   while a `cond`, `fn`, `try`, `receive` or `for` visited again returns
   what it found. A `case` it visits again reuses what its types call
   for, so the expander declines such a `case` that holds an undefined
   call rather than guess. Six cases in
   tests/expander/rejects/undefined_function test the order, the
   repeats, the reach of private definitions and each construct, and all
   113 rejected programs are rejected as Elixir rejects them. Seven
   mutants fail the check: no check, the unreached private definitions
   in order, arguments before their call, no subject visited again
   before a clause, a condition visited once, `try`'s rescue before its
   else, and nothing returned from a visit before.
   Then the diagnostics of definitions and clause heads that need no
   macro. `elixir_def` rejects, before a definition's clauses expand and
   at its line and column, a function named by an alias and one that
   Elixir or Erlang defines in every module: `__info__/1`,
   `module_info/0` and `/1`, and `is_record/2`, which the Erlang
   compiler reserves. `elixir_clauses` warns, naming the file alone, of
   a clause head's guard that compares a list's `length/1` with 0 by
   `==` or `>`; a definition's guards reach that check as a list and
   never match it, so only the heads of `case`, `fn` and `receive`
   clauses warn (tests/expander/cases/warnings-guards.ex). The type
   checker warns of each private function no public one reaches as it
   comes to the private ones, the last name first, so one that only an
   unused function calls is unused too
   (tests/expander/cases/warnings-unused-def.ex). Its type checks warn
   through another path than `file_warn/4`, which the oracle records, so
   the warnings recorded for `Module.Types` are those of `infer/7`, and
   the comparison now compares them with the expansion's. A module that
   logged an error fails before the type checker runs and reports
   neither undefined calls nor unused functions, which the expander
   follows since (tests/expander/rejects/function_head/tainted.ex).
   All 23 programs with warnings warn as Elixir does, three earlier ones
   with unused private functions among them, 376 of the 500 recorded
   modules match, and all 119 rejected programs are rejected as Elixir
   rejects them. Five mutants fail the check: no unused warning, unused
   judged by what the walk has visited so far, the type checker run in a
   module that logged an error, no guard warning, and no check of a
   definition's name.
   Then a module Elixir reserves and an import of a special form.
   `elixir_module` rejects a module named `True`, `False`, `Nil`, `Any`,
   `BitString`, `PID`, `Reference`, `Elixir.Elixir` or `Elixir`, at the
   line of the module's metadata alone
   (tests/expander/rejects/module_reserved). `elixir_import` discards a
   function an import would bring in under a special form's name and
   arity, as the expander did, and warns of each at the import: the
   module's functions in order, then its macros, before the `:only`
   names it then finds undefined
   (tests/expander/cases/warnings-special-forms.ex). All 24 programs
   with warnings warn as Elixir does, 379 of the 503 recorded modules
   match, and all 121 rejected programs are rejected as Elixir rejects
   them. Four mutants fail the check: no reserved module; no special
   form warned of, caught by the unit test of the import's keys and,
   without it, by the comparison; and the undefined `:only` names warned
   of first.
   Then a pattern whose variables depend on themselves, which Elixir
   rejects once the pattern is expanded
   (`crates/exnative-expander/src/cycles.rs`). Each `=` in a pattern
   makes what one side defines depend on what the others define. A
   variable that comes to depend on itself, directly, through two sides
   that each tie it to the same variable, or around a cycle, rejects the
   file at the definition, the clause's arrow, the generator's `<-` or
   the match's `=`, showing the pattern as written; variables one side
   defines together, as in `{{a} = b} = c`, are skipped. Six programs in
   tests/expander/rejects/recursive test each place and each wording, one
   after a definition whose variables are defined together. Elixir
   writes a match on the right of `=` without parentheses, which the
   expander's printing of code now follows. All 127 rejected programs
   are rejected and worded as Elixir does, and 379 of the 503 recorded
   modules still match. Five mutants fail the check, each caught by the
   unit tests and, without them, by the comparison: no cycles stored,
   none checked in a definition, none in a match, a variable's
   dependence on itself found only through the edge it marks, and the
   variables defined together not skipped, which also fails three
   recorded modules.
   Then a module the file defined before, defined again, which Elixir
   warns of at the line of the module's metadata alone, in the module,
   saying the current version is defined in memory
   (tests/expander/cases/warnings-module-defined.ex, by an alias and by
   an Erlang atom). One of Elixir's own modules would be loaded from its
   file, whose path the expander cannot name, so such a program's
   warnings are left uncompared. Elixir records a module once for each
   definition, ordered by their payloads; the comparison now takes them
   together, a module matching when the expander's definitions are the
   recorded ones in any order, and counts it once. All 25 programs with
   warnings warn as Elixir does, 381 of the 505 recorded modules match,
   and all 127 rejected programs are rejected as Elixir rejects them.
   Two mutants fail the check: no warning, and the comparison keeping a
   module's last definition alone.
   The comparison takes ExNative's own standard library too
   (`--stdlib-source`, `expander-compare/stdlib.rs`), whose 25 modules
   the oracle records with the file each compiles from: each file expands
   as the frontend compiles it, without a script's wrapper and with no
   warning, and every file of `frontend/stdlib` must have a recording.
   Ten of them match since module attributes expand (below); the other
   15 files open with a top-level `Code.require_file` of the frontend's
   own conditionals, code at a file's top level, and use `Kernel`'s
   macros, which the evaluator's module bodies and macros must come
   first for (native-evaluator.md, steps 4 and 5). A library file parses
   as `ExNative.Frontend.Parser` parses it, with columns and without its
   tokens' metadata.
   Since 2026-12-15 22 of the 25 match: the expander requires the file
   a top-level `Code.require_file/2` names (`require_file.rs`,
   ExNative's own), read through a loader its caller gives it and
   compiled as Elixir compiles it, without its tokens' metadata, before
   the modules after the call, and the conditionals' `if`, `and` and
   `or`, which the library's modules import in place of Kernel's, run
   through the evaluator. The comparison lets it read
   `frontend/kernel_conditionals.exs` (`--require-source`). 541 of the
   570 recorded modules match. The comparison fails if the loader omits a required module, leaves
   it unavailable to imports or parses its source with token metadata.
   Unit tests distinguish `Code.require_file` from other calls and
   catch a path that retains `..`.
   Module attributes expand since 2026-12-14: `at_macro.rs` is ExNative's
   own `@/1`, written from its documentation and Elixir's behavior, and
   `attributes.rs` keeps the attributes as `Module` and `elixir_module`
   do. `@name value` expands its value as the module's body expands, and
   sets the attribute as the body runs, in order with the definitions,
   through ExNative's evaluator, whose host answers
   `Module.__get_attribute__/4` for a read outside a function. A read in a
   function is the value as `Macro.escape(value, generated: true)` builds
   it, at the read's line, and each `@` advances the module's counter, as
   a macro's expansion does. `@moduledoc`, and `@compile`, whose values
   become the payload's `compile_opts`, are handled; the other attributes
   Elixir reserves, typespecs among them, stop the expander, as does a
   value that names an alias, which Elixir traces at each read. An
   attribute set and not used since warns as Elixir warns
   (`unused_attribute`), the order of two or more left uncompared since
   Elixir's follows its hash of their names, and so does one read alone
   in a block (`useless_attr`). With them, 398 of the 534 recorded
   modules match: 10 of the standard library's, 3 of the corpus's, and
   the cases `tests/expander/cases/attributes.ex` and two programs that
   warn. Eleven mutants fail the check: an escape without `generated`, a
   read at no line, a map's pairs out of term order, a read that does not
   count, a read that does not use the attribute, a set again that keeps
   it used, an inline list kept in order, either warning dropped, the
   attributes set before any definition, and a library file parsed with
   its tokens' metadata. Two more match once the evaluator runs
   little-endian fields of any size, 16-bit floats, shifts and integer
   powers, which the corpus's attribute values use: 400 of 534.
   `quote` expands since 2026-12-14 (`quote.rs`, `quote/quoting.rs` and
   `quote/hygiene.rs`, adapted from `elixir_quote`, `elixir_expand`,
   `elixir_dispatch` and `elixir_aliases`): into the code that
   builds the quoted form, each node's metadata without its column and
   with the line its options ask for, variables in the quote's context,
   calls with the imports they saw, which counts as using them, aliases
   with the module the environment's aliases name, and `unquote` and
   `unquote_splicing` as calls to `:elixir_quote` that check the code
   they put in. Outside a pattern the result goes through
   `:elixir_quote.validate_quote/1`. An option known only as the code
   runs stops the expander, as does `unquote_splicing` alone, which
   Elixir raises for. A definition holds an unquote fragment only outside
   any quote: Elixir's `has_unquotes/1` also counts a dotted `unquote`
   within one, but escaping the definition then changes nothing. The
   case `tests/expander/cases/quote.ex` quotes 28 forms and expands as
   Elixir does, and Elixir's two errors for `quote`, a pattern's quote
   with `unquote` and `bind_quoted` that is not a keyword list, are
   rejected as Elixir rejects them: 402 of 536 modules match. Fourteen
   mutants fail the check: metadata that keeps its column, imports before
   the context, aliases never annotated, splices reversed, no
   `validate_quote`, `location: :keep` without the line, no `generated`,
   a binding that keeps its column, definition heads without their
   context, a fragment counted within a quote, no error for a pattern's
   `unquote`, quoted imports left unused, and variables without the
   quote's context.
   `defmacro` and `defmacrop` expand as `def` and `defp` do since
   2026-12-14, their clauses stored with their kind, and a private macro
   no call reaches warns as Elixir warns. Since 2026-12-14 the macros run
   where a call reaches them (`macros.rs`, adapted from elixir_dispatch,
   elixir_def and elixir_quote): the module's own, stored before the call,
   from a function other than the macro, and a required module's the file
   defined before. The evaluator runs the macro's clauses on the code of
   the call's arguments, with the modules the file defined before loaded
   for the functions it calls; its result takes the call's line, the
   caller module's next counter on its variables, aliases and directives,
   and `generated` where the call had it, which the arguments of a local
   or imported call stop, and expands in the caller's place. A call a
   macro quoted with its imports dispatches to the module it imported
   (`dispatch_quoted`): its function, inlined as Elixir inlines it, or
   its macro. A private macro a call ran counts as used. A macro the
   evaluator cannot run, or one that raises, stops the expander, as does
   a capture of a file module's macro or an unrequired call to one,
   which Elixir rejects or warns for: 414 of the 544 recorded modules
   match. Controls: variables of the macro's context left without the
   counter, the call's line not given, arguments that do not stop
   `generated`, `generated` not followed, a used private macro warned as
   unused, a quoted import not inlined or not dispatched, a function
   taken for a macro, and a counter that does not advance fail the
   check.
   An imported macro of a module the file defined before runs too since
   2026-12-15: until then `import` took only such a module's functions,
   so a call to one of its macros was rejected as an undefined function
   where Elixir compiles it. The import now takes the macros the
   module's payload holds as well, under `only` and `except` as
   Elixir's, and a call to one dispatches to it, traced as an imported
   macro is, and runs as a required module's does: 529 of the 570
   recorded modules match, with the new case
   `tests/expander/cases/imported-macros.ex`, which imports all of a
   module, one macro, its macros alone, and its own `if/2` in place of
   Kernel's, as ExNative's standard library imports its conditionals.
   The comparison fails if an import drops the module's macros,
   selects functions in their place, leaves the import marked unused
   or skips the macro call.
   ExNative's own Kernel (`crates/exnative-expander/kernel/kernel.ex`,
   since 2026-12-14) holds Kernel's macros as Elixir source, written from
   their documentation and the expansion the oracle records, not adapted
   from `kernel.ex`. The expander expands it once per thread as the
   module Kernel, without Kernel's imports as Elixir expands its own
   (`kernel_source.rs`), and a call to one of its macros, imported,
   quoted with its imports or remote, runs it as any macro runs. Its
   first, representative subset: `if`, `unless`, `!`, `&&`, `||`, `and`
   and `or` (in a body and in a guard, from `__CALLER__`'s context, which
   the evaluator now gives a macro), `|>`, `to_string`, `<>` with its
   chains, `in` over lists, ranges and variables, and `..` and `..//`.
   Each builds its code itself with the metadata Elixir's expansion
   records, and expands as many macros as Elixir's does, since each
   advances the module's counter: `in` over a range calls `Kernel.and`
   remotely, as the doubled `generated` Elixir records shows. A shape
   the oracle has not shown raises. The first subset stopped on a range
   bound that needed `Macro.expand/2` (added below), `in` over a stepped
   range, `!` of a call that may give a
   boolean, and `&&` or `||` in a guard. The expansion of `case` now
   follows Elixir's for a case a macro marks `optimize_boolean`, whose
   subject gives a boolean: only its `false` and `true` clauses stay
   (`booleans.rs`, adapted). 459 of the 545 recorded modules match.
   Controls: the falsy clause last, `optimize_boolean` or the generated
   guard left out, `||`'s second clause on `_`, `and`'s badbool clause
   dropped, `and` in a guard as `:erlang.and`, a list's `or` chain
   nested to the right, `in` over a range by an imported `and`, a chain
   of `<>` not flattened, a negated bound left as a call, `|>` into the
   last argument, `!` of a comparison with its clauses swapped, a
   one-element list as an `or`, `unless` as `if`, the boolean rewrite
   skipped or blind to comparisons, and a guard's context not given to
   `__CALLER__` fail the check.
   The Kernel then took `~c`, `~s` and `~w` of text without
   interpolation or escapes, as literals, `raise` of a string, a
   concatenation, a module or a variable (through
   `Kernel.Utils.raise/1`), `raise` of a module with its attributes,
   `is_struct/1` in a guard and in a body, `put_in/2` and `update_in/2`
   over map fields (by `Map.update!`) and over Access keys (the second
   element of `get_and_update`, a field there by `Map.get_and_update!`),
   and, under the allowance for counter values below, `..` over any
   operand but a module attribute, whose value Elixir's `..` reads to
   make a struct: 486 of the 549 recorded modules match. Controls: `~w`'s words left joined, `~c`'s
   text read as Latin-1, `~s` as a charlist, `raise/2` with `raise/1`'s
   error info, a variable raised as a `RuntimeError`, a string raised
   without error info, `is_struct`'s guard calls without the imports
   Kernel quoted them with, its body's case marked `optimize_boolean`,
   `update_in` over fields by a wrapped function, `put_in` over Access
   keys without `nil`, a field among Access keys by Access, and the
   second element not taken fail the check.
   Its lowercase sigils then read their text's escapes as Elixir's
   documentation lists them (`\xHH` a byte, `\uHHHH` and `\u{H...}` a
   code point, the letters of control characters, any other character
   as itself), in Kernel's own Elixir, and keep their interpolations:
   `~s` as a binary of its parts, `~c` through `List.to_charlist/1`. A
   line continuation and `\x{...}` stop until a case compares them. The
   uppercase sigils `~S`, `~C` and `~W` take their text as written, the
   words of `~w` and `~W` may be any characters but the ones Unicode
   counts as white space beyond ASCII's, and `match?/2` is a case with a
   generated catch-all: 491 of the 553 recorded modules match. Controls:
   a byte's digits swapped, `\t` read as a space, interpolated text left
   unread, `~c`'s interpolation through `List.to_string`, `~W`'s text
   unescaped, a braced code point read in decimal, and `match?`'s
   catch-all not generated or its wildcard out of Kernel's context fail
   the check.
   `~r` followed: plain text is a `Regex` struct whose pattern is PCRE2's
   exported form with its version and compiled code left empty, under
   the allowance for compiled regular expressions below; interpolated
   text is `Regex.compile!/2` of the parts and the modifiers. Each
   modifier's options go before the ones of the modifiers it follows,
   and `s` adds `{:newline, :anycrlf}` to `:dotall`.
   The evaluator took `:erlang.list_to_binary/1` and
   `iolist_to_binary/1` for the modifiers: 497 of the 554 recorded
   modules match. Controls: modifiers' options appended, `s` without
   its newline option, `:export` left out of the pattern's options,
   the interpolated form's modifiers left a charlist, and the struct's
   source left empty fail the check.
   `with` followed (`crates/exnative-expander/src/with.rs`, adapted from
   `elixir_clauses`): each clause `pattern <- expression` expands its
   expression, whose own bindings are not readable after it, then its
   pattern as a clause's head, whose bindings the later clauses and `do`
   see; an expression alone expands where it is. `do` warns of the
   clauses' variables that nothing reads, and `else` expands its clauses
   from the variables before `with`, with Elixir's warning, naming the
   file alone, when every pattern is a variable alone and so always
   matches. `with` takes the version counter after them all: 515 of the
   559 recorded modules match, and programs that read an expression's
   binding in `do` or a clause's in `else` are rejected as Elixir
   rejects them. The comparison catches a reversed pattern test, a missing warning
   for an unreachable `else`, a missing version and moving `else` before `do`.
   It rejects a binding that escapes its right-hand expression or a
   clause variable visible in `else`. A separate case shadows an alias
   in `do`. Expanding `else` in that environment resolves `Selected`
   to `Inner.Value` where Elixir resolves it to `Outer.Value`.
   The coverage also runs from Elixir's side
   (`expander-compare/inventory.rs`), since a reason the expander never
   built had nothing asking for a case. Pinned Elixir's source words 198
   diagnostics for its expansion: the reasons of the `format_error`
   clauses of its Erlang modules, except the tokenizer's, which the
   parser's comparison covers, and of the diagnostic clauses of
   `Module.Types`, its type checker's modules and `Module.Behaviour`. The
   expander gives 127 of them, and `tests/expander/unbuilt-diagnostics.txt`
   says why not for the other 71. The comparison fails when Elixir words
   a diagnostic that is neither, or when a line names one the expander
   gives or Elixir does not. An error names no module, so where several
   of Elixir's modules give its reason the list names each but the one
   the expander builds, or `SHARED_ERRORS` names the ones it builds:
   `undefined_function`, for `elixir_expand`'s local call outside a
   function and the type checker's. Of the 71:
   - 42 need what the expander stops on: Kernel's macros, the module
     attributes it declines, `super`, a module inside another and code
     in a module's body;
   - 24 are the type checker's;
   - 1 is not built yet: the type checker's unused clause of a private
     function, which its types decide;
   - 4 are worded by a `format_error/1` clause alone, which no code of
     pinned Elixir raises.

   Seven controls on the list and three mutants of the scan fail the
   check.
   Not compared yet: the projects' recordings, whose sources come once
   the expander reads them as the frontend does;
   and warnings that Kernel's macros emit through `IO.warn/2`, which come
   with Kernel.
3. **The compile-time evaluator.** Running macro bodies and the code in
   module bodies (attribute values, module-level `for`, calls to
   `Module`), which needs the functions those call at compile time.
4. **Our `Kernel`.** Its 91 macros (question 1).
5. **Library and dependency macros**: Logger, our standard library's
   own macros, then the dependencies Phoenix needs.

Until a module expands as Elixir expands it, the frontend keeps using
Elixir's expansion for it. Our expansion can run beside Elixir's and be
compared before it replaces it, as our parser did before it took over
parsing.

## Owner decisions

- **Differences Elixir itself makes between runs (2026-12-12).** On the
  Phoenix finding the owner directed: "as we find these, whose
  differences do make sense, we should allow those slippages." Where
  Elixir's own expansion of the same source varies from run to run, the
  oracle and the comparison accept that variation instead of demanding
  one exact form, but only for a variation that cannot change what the
  code does. Each such allowance is named, says why the variation cannot
  matter, and has controls showing it hides no other difference. An input
  that can be held fixed is held fixed instead, as every project's build
  path is for the template hashes. The first allowance is the clause
  order of a definition whose clauses all match literal arguments alone,
  without guards, and never the same ones (`ExpansionOracle.canonical/1`
  in `tests/expander/oracle.exs`, with `canonical-controls.exs`), for
  `Postgrex.ErrorCode.name_to_code/1`. The parser stays held to identical
  trees (the owner decision of 2026-12-06): its oracle does not vary.
- **The allowance for counter values (2026-12-15).** Told that matching
  Elixir's trees exactly made ExNative's Kernel call macros exactly as
  often and in the order Elixir's does, since each expansion takes the
  module's next counter, the owner directed: "Allowance for counter
  values. This also allows our implementation to (hopefully, possibly,
  productively) diverge." A counter, `counter: {Module, n}` in a node's
  metadata, only tells the names a macro brings apart from others:
  Elixir compares counters for equality, never for order. The comparison
  (`expander-compare/difference.rs`) therefore accepts the expander's
  counters where they rename Elixir's one to one within a module's
  payload, of the same module, and nowhere but in metadata. Controls:
  counters compared exactly fail `tests/expander/cases/kernel-counters.ex`
  and a corpus module, and the tool's unit tests fail when two of
  Elixir's counters may become one of ours, one may become two, or one
  may change module. Elixir's other bookkeeping, such as a `generated`
  key it writes twice, is still compared as it is.
- **The allowance for compiled regular expressions (2026-12-15).** An
  agent decision under the owner's direction to use Elixir's behavior
  as an oracle "but not as a perfect one for our rather different
  scope", reported to the owner. Elixir compiles a `~r` of plain text
  as it expands it and stores PCRE2's exported pattern,
  `:re.import({:re_exported_pattern, version, source, options, code})`,
  whose version and code are PCRE2's bytes. ExNative's exchange
  (`frontend/exchange.exs`) reads such a pattern by its
  source and options alone. Within that call the comparison
  (`expander-compare/difference.rs`) accepts any binaries for the
  version and the code, and compares the source and options, and the
  struct's own `source` and `opts`, as they are. Controls: without the
  allowance `tests/expander/cases/kernel-regex.ex` and the corpus's
  regular expressions fail, and the tool's unit tests fail when the
  allowance also takes the source or takes a pattern outside
  `:re.import`. For `/E` the comparison requires exact exported bytes.
  The frontend pins the [PCRE2 10.50 fork](../dependencies.md#compiler-and-test-inputs)
  for validation. The build checks the version and the fork’s DFA query
  and compiles patterns with explicit byte lengths in `tests/expander/pcre2.c`.
  The query distinguishes the fork from the upstream release. A valid
  `~r` pattern may still need backtracking. The Kernel evaluator calls
  the full PCRE2 compiler through `regex.rs` with the pattern's byte
  length and translated options. A malformed literal or unknown modifier
  raises `Regex.CompileError`. The rejection oracle compares the exception
  module and all logged errors. It does not compare a raised exception's
  own message. Interpolation defers both checks until runtime.
  The deprecated `/r` expands like `/U`. Its deprecation comes from Regex
  itself, outside the expansion warnings the oracle traces.
  Five rejection fixtures cover an unclosed group, an unknown modifier,
  a code point outside byte mode, one beyond Unicode and an invalid
  exported pattern. The positive fixture includes backreferences and a
  comment whose open parenthesis would fail without extended mode.
  OTP uses PCRE2 10.47, so version-specific syntax can differ.

## Questions for the owner, answered 2026-12-13

1. **Kernel in Rust, or in Elixir run by our evaluator?** Elixir's own
   `Kernel` is Elixir source whose macros are mostly `quote` templates,
   and the metadata those templates leave (`context: Kernel`, the
   imports they saw) is part of what must match. Adapting `kernel.ex`
   (Apache 2.0, as the grammar's actions are adapted) into our own
   `Kernel` source and running it with our evaluator reproduces those
   templates by construction, and needs the evaluator first. Writing the
   91 macros in Rust gives results sooner but must reproduce each
   template's metadata by hand. Recommendation: Elixir source run by our
   evaluator, with the evaluator built before `Kernel`.
2. **How the evaluator runs code: an interpreter over expanded trees, or
   our native pipeline?** An interpreter in the compiler, like Erlang's
   `erl_eval`, which Elixir's own evaluation (`elixir.erl`) runs after
   translating to Erlang, needs no build per macro and runs at the start
   of compilation. Compiling macros natively would
   reuse the code generator but adds a build to every compilation that
   defines a macro. Recommendation: an interpreter.
3. **Where the expander runs.** In the compiler, in Rust, with the BEAM
   frontend kept only for what it still does after expansion (the
   translation to the exchange) until that moves too. Recommendation:
   yes, and in the meantime run beside Elixir's expansion, comparing,
   before replacing it module by module.

**Answers (owner, 2026-12-13).** Yes to all three: the evaluator first,
an interpreter, and the expander in the compiler beside Elixir's
expansion until each module matches. `Kernel`'s macros are implemented
independently, not adapted from `kernel.ex`, and a representative subset
must match the oracle before the rest. The grammar's licensing exception
is not to be extended silently.

**Answered: the expander's own adaptation (owner, 2026-12-14).** The
expander is itself adapted from Elixir's expansion modules: 27 of
Elixir's source files and OTP's `erl_internal.erl`, each listed in
`tests/notices/adapted.txt` with its notices. Decision 0010 allowed
adapted code only for the grammar's actions (decision 0013). On
2026-12-13 the owner was asked to choose between three courses: record
it as an extension of decision 0013's adapted code, with `def` and
`defp` rewritten independently; rewrite the expander independently; or
record what is pushed and write the rest independently. The owner chose
the first. Decision 0013 records it (The expander), decision 0010 points
to it, and the README names the adapted files. Expansion code adapted
later is marked and listed as it lands. Kernel's macros, starting with
`def` and `defp`, and the evaluator are written independently.

`defmodule`, `def` and `defp`, the Kernel macros the expander handles
itself, then left the adapted code for ExNative's own
`crates/exnative-expander/src/kernel_macros.rs`, written from their
documentation and the behavior the oracle records. A `def` or `defp`
call is a dispatch of Kernel's macro, which counts on the module's
counter and captures the environment; the clause it defines is stored
when the module body runs, at the call's line. Outside `quote`, an
`unquote` in a definition is a fragment. The expander can resolve a
literal atom in place of the function name, as in
`def unquote(:in)(value, queue)`. It keeps the arguments, any guard
and the head's metadata. Dynamic fragments now run as part of
[the module body](native-evaluator.md). Off Elixir's fast path, `defmodule`
dispatches through Kernel's import and gives the module its alias's
metadata. `kernel.ex` left the notices of `definitions.rs` and
`functions.rs`, and the expander's results did not change.

Resolving literal names lets `ExNative.Std.Erlang.Queue` expand.
Together with `tests/expander/cases/unquoted-name.ex`, which exercises
plain and guarded definitions, that brings the comparison to 543 of
571 recorded modules, including 23 of the 25 library modules.
The unit test fails if the expander skips guarded heads or stores
the definition under `unquote` instead of the literal atom.

### Expanding an argument while a macro runs

`Macro.expand(expr, __CALLER__)` uses the lexical environment captured
at the call site. The evaluator saves and restores both the caller and
the callback when a macro invokes another macro. The expander follows
the root of the expression through aliases, `__MODULE__`, attribute
reads in functions, and local, imported and required macros. It leaves
the children of a function call alone. `macros-run.ex` distinguishes
an attribute passed through a local macro from the same syntax under
`length/1`. A modified caller environment remains unsupported. A chain
of 256 root expansions or more than 64 nested callbacks stops.

Kernel expands range operands before choosing between a literal range
and a call to `Range.new`. A range pattern can bind its bounds and
step. A zero step raises `ArgumentError`. Membership handles lists from
attributes, both directions of a range and a single point. A call on
the left of a range test in a function body is evaluated once.
`raise @message` expands a string attribute before building the
exception. These cases bring in `ExNative.Std.Config`, the OTP lists
suite and three Unicode corpus modules, taking the comparison to
548 of 571 recorded modules, 24 of 25 library modules and 141
rejections.

Default arguments, `arg \\ default`, are ExNative's own too
(`defaults.rs`, 2026-12-15), written from their documentation and the
definitions the oracle records. The whole definition takes `defaults: n`
in its metadata, and each arity the defaults leave out is a definition
of one clause in `:elixir_def`'s context: it takes the arguments given
as generated variables, the leftmost defaults first, and calls the whole
definition through `super`, the rest of the defaults expanded where the
definition is, its metadata naming the definition and the `\\` of the
first default it fills. Reachability follows that `super`, and a
private definition with defaults warns by the fewest arguments a call
gives it, as the type checker does (`unused_args`, in its three
wordings). Controls: the rightmost defaults given first, `defaults` or
`:elixir_def`'s context left out of the metadata, the `\\` of the last
default filled, `super` not followed for reachability, and the unused
defaults not warned of fail the check.

Then the diagnostics of defaults beside other definitions and clauses,
from `elixir_def`'s checks: a definition of an arity that another
definition's defaults fill, or defaults that fill the arity of another
definition with defaults, rejects the file (`defs_with_defaults`), where
the expander had taken the first as one more clause of the definition
the defaults made; defaults in two clauses of one definition reject it
(`duplicate_defaults`); and a clause with a body and without defaults
right after one with both warns (`mixed_defaults`), as do defaults after
clauses without them, which then stop the expander. Each message names
the line of the definition's first clause. The comparison catches missed conflicts in both directions and
duplicate defaults accepted across clauses. It also catches an
omitted source line, repeated warnings after the first clause
without defaults and a warning for a head without a body.

`defstruct` is ExNative's own as well (`defstruct.rs`, 2026-12-15),
written from its documentation and what the oracle records. Its fields
expand with the module's body and run through the evaluator as the body
runs, as an attribute's value does. The module then defines
`__struct__/0`, the struct of the defaults escaped in a map's order of
its keys, and `__struct__/1`, which reduces the given pairs into it,
generated at line 0 in `Kernel.Utils`'s context; both are in Kernel's
context at the call's line, stored apart from the definition stored
last, so clauses on either side of `defstruct` do not warn. The
payload's `struct` lists each field, its default and whether it is
required, in the order given. A struct built later in the module, or
in a module the file defines after it, takes its defaults from there,
and Elixir's own structs from `structs_table.rs`. Required keys
(`@enforce_keys`), whose `__struct__/1` checks them, stop the
expander, as do fields Elixir rejects and structs of more than 31
fields, whose map is in its hash's order. Controls: the defaults
unsorted, unescaped in `__struct__/0` or in a struct built from them,
the fields required, `__struct__`'s Kernel context left out, its
function's version or its argument's metadata changed, and the
payload's fields reversed fail the check, and the case's clauses split
by `defstruct` warned of when its definitions were stored as the last.

`@enforce_keys` followed (`enforce_keys.rs`, ExNative's own, written
from Elixir's documentation and what the oracle records). `defstruct`
reads the attribute, a list of keys or one key alone, which uses it,
and marks each key required in the payload's `struct`; its
`__struct__/1` takes each given key off the required ones, in the
order the attribute gives them, as it puts the pairs, then raises an
`ArgumentError` naming the keys left, generated as Elixir's is. A
struct the file defines, built without a key it requires, is rejected
as Elixir rejects it; a key that is not an atom, not a field or given
twice still stops the expander, as Elixir raises for it. 524 of the
565 recorded modules match. Unit tests catch lost requirements, reordered keys and a single
atom ignored as a key. They also catch a supplied key left in the
list of missing keys. The comparison catches a spurious unused
attribute warning, incorrect line or version metadata, and a
generated body that omits the check.

### Protocol implementations

The top level accepts a single explicit target for `String.Chars`,
`Enumerable` and `Collectable`. ExNative's `definitions/protocol.rs`
resolves both names in the caller's aliases and gives the implementation
module the line of the `defimpl` call. Its body follows the same path as
a module body, with `@for` and `@protocol` bound. Nodes without their own
line inherit the call's line. The debug info includes the protocol
attributes and both clauses and type signatures of `__impl__/1`.
The remaining forms, including target lists, still stop.

The comparison covers an aliased target, a collector with anonymous
function clauses and a user-defined enumerable. Nine previously
unsupported modules and two new ones match, for 559 of 573. The tenth
module in those files, `NativeRegexFixture`, also needs `~R` and explicit
export of a compiled pattern.

### 2026-12-16. Function specifications and compile options

The debug information now includes specifications for public and
reachable private functions. Alternatives keep source order within
a name and arity. A remote type takes its position from the dot.
The tests distinguish literal pairs and lists without positions from
annotated tuple and list constructors, and required from optional map
keys. The expander still declines constrained specifications and
specifications for macros.

Resolving the module in a no_warn_undefined option lets OptionParser
expand. All 25 modules in ExNative's standard library match pinned
Elixir. The registry cleanup and contract fixtures match too. Including
the new test module, 563 of 574 recorded modules now match.

### 2026-12-16. Exception definitions

A literal field list in defexception now generates a struct, a list
constructor and, when it has a message field, a binary constructor and
a message callback. A definition in the module can replace a callback.
The comparison includes the callback metadata even after replacement.
A unit test checks the exact counter in a subsequent conditional for
both defstruct and defexception. The actor message failure program and
two new modules bring the total to 567 of 576.

### 2026-12-16. Binary generators

The arrow inside a bitstring generator takes the entire preceding
sequence of segments as its pattern. All segments require a size,
including a trailing binary. The comparison now checks Elixir's
diagnostic for an unsized generator and the wording of all 142
rejected programs. The evaluator handles the resulting generator
in the same loop over qualifiers as list and map generators.

### 2026-12-16. Values used by macros

The native bit field fixture builds bitstrings while iterating ranges
and passes them to Macro.escape/1. The evaluator can now do that, and
a range held by an attribute escapes as a map. Both the bit field
fixture and the list differential suite now match, for 569 of 576.

### 2026-12-16. The standard library at compile time

With the independent library loaded, the large integer arithmetic
and integer differential programs expand. All 25 library modules
continue to match in isolation. Of 576 recorded modules, 571 match.

### 2026-12-16. Mixed paths

For update_in with both fields and brackets, each field calls
Map.get_and_update! and each bracket calls Access.get_and_update.
Only the outer call extracts the updated data. For get_and_update_in
the callback is used directly at the last key and the result keeps
both values. The native access paths module now matches, for 572
of 576 modules.

### 2026-12-16. Evaluating source during macro expansion

Code.eval_string/1 inside a macro parses the text in a fresh environment
and evaluates it through the independent interpreter. The expansion
can use the compiled standard library. Ordinary caller variables and
the caller's file loader are unavailable. The evaluator returns the
value and final visible bindings, with the latest version of a rebound
variable. Diagnostics during expansion and bindings requiring hash
order remain unsupported. Runtime evaluation still fails the closed
world check in decision 0011. The recorded runtime code fixture now
expands and 573 of 576 modules match.

### 2026-12-16. The lexical environment

An expression can now read __ENV__ or one of its fields. The set of
fields comes from the pinned Macro.Env struct. The comparison covers
an alias, a selective import, requires, function, line, file and the
variable versions visible before a surrounding assignment completes.
Files containing only modules compile each in a fresh context. When
top-level statements precede them, module names accumulate newest
first. A hygienic counter for a variable in the environment still
stops expansion. Two new modules and the standard library differential
driver match, for 576 of 578.

### Calendar and word sigils, 2026-12-16

Kernel expands ISO dates, times, naive datetimes and UTC datetimes to
struct literals. The evaluator checks the Gregorian month length and leap
year, retains the fractional precision up to six digits, and requires an
explicit zero offset for UTC. It leaves other calendars unsupported.
Five rejection cases exercise malformed dates, times and offsets.

The calendar program in `m5/chardata.ex` also uses interpolated word
sigils. Once the date expressions expanded, those calls were the next
unsupported expressions in the same module. Kernel now emits a runtime
`String.split/1` and maps a conversion over the result for charlists or
atoms. The focused fixture exercises the default and all three modifiers.

### Raw regular expressions and explicit exports, 2026-12-16

`~R` preserves backslashes and interpolation syntax as pattern text.
All literal patterns go through the fork first. For `/E`, OTP exposes
the serialized program itself. A separate wrapper linked with the
runtime version serializes the same pattern and options. Its PCRE2
symbols are private and it frees its own allocations. The version
header includes a big-endian CRC32 and the caller's Unicode flag.
An inline `(*UTF)` leaves that flag clear. Tests compare every byte
for plain, raw and Unicode patterns, repeated export modifiers and
an escaped NUL. All 579 modules in the 400 recorded programs match.

### Missing require, 2026-12-16

A public macro in a module the caller has not required expands as a
function call. The checker can warn after expansion, when all compile
options are known. Its diagnostics never reach the ordered expansion
warning trace. The oracle now saves them separately from the compiler's
diagnostic list. It sorts them by location so checker scheduling cannot
change the comparison. The comparison includes the message, line,
column and span, and checks for missing and extra warnings.

The fixture covers a macro defined earlier in the file, a standard
library macro, a captured function and suppression. All 583 modules in
401 recorded programs now match, as do the 148 rejections. These
numbers describe the recorded corpus. They leave upstream library
and project coverage to measure.

### Protocol targets, 2026-12-16

A `defimpl` can name a list of targets. Resolve each alias and store a
separate implementation with its own `@for`, `__MODULE__` and reflection
functions. These generated modules do not extend the lexical list in
`__ENV__.context_modules`. A following module still sees only the
surrounding module declarations. The protocol fixture checks that
distinction inside and after a pair of implementations, and covers
`List.Chars` and `Inspect`. All 595 recorded modules match.

### Value macros, 2026-12-16

`kernel_source.rs` combines the expressions in `kernel/kernel.ex` and
`kernel/sigils.ex` in one module. The same parser, expander and evaluator
process both groups. The fixture compares calls through `then`, the
order of hygienic bindings in `tap`, charlist conversion, the full range
and two predicates inside and outside guards. The assignments in the
pinned expansion of `tap` carry line 1404 from its definition. A change
to that location on a compiler upgrade will change the comparison.
All 596 recorded modules match.

### Mix projects, 2026-12-16

The comparison now uses the scheduler's non-Phoenix project inputs,
including the assembled environment-lifecycle fixture. The oracle
records debug information for the 18 projects that compile. The other
two, deadlock and raise, exercise scheduler failures and produce no
modules. For each recorded source the expander reads the same project
tree and determines its application root by walking up to the nearest
`mix.exs`. That distinction matters for path dependencies. A helper's
`file` can be `packages/helper/lib/helper.ex` while its `relative_file`
is `lib/helper.ex`. Both fields must match.

The first run matches 49 of 61 modules across those projects. Each
match is required by `tests/expander/matching.txt`. The remaining twelve
stop at unsupported forms. The project recordings contain compiled
module payloads. The standalone warning and rejection checks continue
to use their own compiler traces. The Phoenix project remains outside
this step.

### Behaviour metadata and exceptions, 2026-12-16

The compiler persists behaviours in declaration order and reads
`@behaviour` newest first. An `@impl` marks the next definition with
its full arity, count of defaults, source path and line. Retain both
the generated exception callbacks and annotations on user clauses.
A literal struct passed to `raise/1` goes through `Kernel.Utils.raise/1`.
The fixtures compare multiple behaviours and true, false and named
annotations. This covers eight more project modules, bringing the
project comparison to 57 of 61.

### Dependencies between files, 2026-12-16

`Project::prepare` makes definitions available from sources that
expand successfully, then processes blocked sources with those modules
available. Stop when a pass resolves no new source. No reference
payload enters the module table. Each source still sees its own
definitions in source order. The scheduler fixture requires a macro
and uses a struct defined in later files. The attribute containing
the struct can escape as a map when the module is loaded and exports
no custom escape function. The comparison now matches 58 of 61
project modules.

### Project configuration, 2026-12-16

The expander reads each project's `config/config.exs` with its own
parser and evaluates `config/2` and `config/3` after `import Config`.
The Mix fixtures build in the default `dev` environment. The test
also evaluates a conditional in `test` and checks that separate
reads share no application state. A local counter supplies hygiene
for configuration macros outside a module.

`Application.compile_env` in a module body looks up an atom key in
these settings and preserves the distinction between a missing key
and a false value. Merges, dynamic application names, nested key
paths and arbitrary Mix configuration scripts remain outside this
subset. All 61 modules from the 18 successful Mix builds now match,
as do all 599 modules from the standalone programs and library.
The two deliberately failing projects still check scheduler errors.

### Reading and popping paths, 2026-12-16

`get_in/1` emits calls to `Access.get` for bracketed keys. A field
emits a case with distinct branches for a map with the key, nil and
a missing key. `pop_in/1` threads the outer access mode through to
the innermost pop. A missing child can pop a bracketed key, while a
field retains its nil value. Both macros reject paths with no keys,
and popping a final field raises `ArgumentError`. All 661 recorded
module payloads and all 151 rejections now match.

### Struct and exception predicates, 2026-12-16

In an expression, `is_struct/2` checks the name once and pins that
name in a map pattern. A non-atom name raises `ArgumentError`.
In a guard the expansion uses only guard operations. The exception
predicates check for the additional `__exception__` key. The oracle
checks both forms with literal and variable names, including the
generated metadata on the nested cases. All 662 modules match.

### Guard definitions, 2026-12-16

`defguard` and `defguardp` produce ordinary macros. The expander
checks the test in guard context, assigning versions from right to
left. It then defines the macro with the original argument order.
Inside a guard it substitutes the arguments directly. Outside a guard
it binds each used argument once, in declaration order, before testing
the resulting values. The temporary bindings for checking the guard
carry generated metadata so that only the source declaration warns
about unused parameters.

The comparison includes `tests/m3/guards.ex`, the public and private
macros in `tests/expander/cases/guard-macros.ex`, a call with a side
effect, and four invalid definitions. All 664 module payloads and 155
rejections match. The later guard tests below cover default values
and repeated parameter names.

### Pattern matching programs, 2026-12-16

All 47 modules in the 39 programs under `tests/m3` now match the
oracle. Including the new nested-module fixture brings the total to
714 matching modules. The comparison caught three missing behaviors.

* A simple relative `defmodule` inside another module creates a child
  under the parent's name and implicitly aliases it in the parent.
  The child compiles in its own environment. The parent, siblings and
  later modules in the file can use the child's struct and exports.
* A module-level `for` can make bindings before a final definition.
  Unquotes in the definition read the bindings of that iteration.
* A local call passed to `raise` produces its value at run time. The
  expansion preserves the call for `Kernel.Utils.raise/1`.

Nested names with multiple segments and computed names remain outside
this subset.

### Native and actor programs, 2026-12-16

Adding the programs from milestones 4 and 6 through 10 brought in 152
modules. All 866 recorded payloads match. One program redefines
`Enumerable.Range`. The comparison supplies the pinned Elixir
application's `ebin` directory as diagnostic context. The expander
builds the module's file name and emits the complete warning, without
reading the file. Definitions from the same compilation keep the
in-memory warning. All 37 programs that warn now match, including
the redefinition's path, position and wording.

### SDK examples, 2026-12-16

The `.ex` files under `tests/m1` add 24 modules and one program with
duplicate defaults. The comparison checks the rejection at the fixture's
own path, including the first error's reason. The SDK macros use the
parser's NFC normalization and the expander's SHA-256 implementation on
binary inputs. The resulting digest goes through ExNative's own
`Base.encode16/2`. The uppercase sigil uses the default uppercase mapping
on valid UTF-8. These operations do not implement general Erlang chardata,
other hash algorithms or locale options.

The comparison now covers all 890 recorded modules and 156 rejections.

### Generated definitions, 2026-12-16

The lexical fixture in m0 requires a macro that returns a single
definition. The module body expands the remote macro before dispatching
the resulting form. Its function head carries both the call site's line
and the defining macro's context. Dropping the context changes the
recorded definition even though its function still works.

The comparison includes the original undefined call in m0/invalid.ex
and checks the error even though the entry point never calls that
function. With m0 through m10 included, the comparison covers 895
modules and 157 rejections.

### Variables and list patterns in upstream tests

On 2026-12-16 all 913 modules and 160 expected rejections matched
the pinned expander. The comparison covers reading the latest binding
in a lexical context, pinning those variables in matches, and keeping
`var!` references separate across contexts. It also covers the position
of the cons in a list prefix match, empty and chained prefixes, the
errors for variable and improper prefixes, and the size requirement
inside a nested generator. Integer parity uses the same guard expansion
as a project definition. These tests also exercise quoted aliases
inside a second quote where the caller has a conflicting alias.

On 2026-12-17 the comparison reached 917 modules across 557 standalone
programs, the library and 20 project inputs, plus 160 expected rejections.
The new cases construct and match `Logger.Formatter` structs and query
exports before capturing a callback on a runtime-selected module.

The Erlang manifest project brings the comparison to 918 matching
modules across the same 557 standalone programs, the library and
21 project inputs. All 160 expected rejections match, including
diagnostic wording. The manifest uses the pinned compiler only in
the reference check.

The hibernation contract adds three verified modules. The comparison
now covers 921 modules across 558 standalone programs, the library and
21 projects. All 62 project modules match. The rejection checks still
compare 160 programs, including their diagnostic wording.

The core application resource fixture brings the total to 922 modules
across 559 standalone programs, the library and 21 project inputs.
All 922 match, including all 62 project modules. All 160 rejection cases
match the reference messages. The parser comparison covers 3,800 files
in each of its three modes, including 301 syntax errors.

The expander used to rebuild the complete definitions payload after
each definition. Ordinary declarations now share the live definitions
table. Executing a local macro can still request a snapshot. A test
counts payload construction for modules with 1, 16 and 64 ordinary
definitions. Each builds one final payload, independent of the number
of declarations. The old code already built two for a single definition.

The macro runtime error fixture raises during expansion of a call from
another module. Pinned Elixir reports an exception without a compiler
error. The Rust expander returns the same exception class and separately
retains its message and invocation position for the CLI. All 161 negative
programs match, including the two milestone cases. The comparison still
covers 922 expanded modules. Evaluated module output is informational and
does not increase the warning count.

### Module directives generated by macros

ExNative's Kernel expands `use/1` and `use/2` to ordered pairs of
`require` and `__using__/1` calls. The evaluator passes the original option
syntax and can invoke a selected helper through `apply/3`. It uses normal
remote dispatch, including the visibility check for private functions.
The expander processes returned blocks in the caller's lexical environment.
An alias created inside the expansion is also available to quoted names
with the same invocation counter.

The two `independent-use` examples add eight modules to the comparison
with pinned Elixir. One calls a helper that returns an alias and a function.
A later caller alias shadows the first one. The direct call, forwarded
argument and equality test retain distinct source roles. The other uses
an aliased prefix and two grouped targets. Both native and actor outputs
matched the reference for both programs. The comparison now covers 930
modules across 561 standalone programs, the library and 21 project inputs.

### Guard defaults and overlapping clauses, 2026-12-17

The expander validates the variables in a guard head and keeps the
original defaults for definition storage. Repeated parameters must
match the same quoted argument. Two copies of a side effect passed to
a repeated parameter run twice outside a guard. A single argument used
in two tests runs once. The native and actor targets for
`tests/m0/independent-guards.ex` check both counts against pinned Elixir.

A lower-arity clause can precede a generated wrapper of the same kind.
A later clause can introduce defaults while retaining the first clause's
location and emitting the mixed-defaults warning. The negative tests cover
changing kind, conflicts between defaults, invalid guard heads and a
repeated parameter that fails to match at a macro invocation. Invalid
option keys to `if` and `unless` raise `ArgumentError` at the call.
ExNative's separate requirement for an explicit `else` still applies.

The pinned comparison matches 938 expanded modules and 166 rejected
programs. The direct tests also check the option errors' full primary
message and position. For a failure inside a helper or a forwarding
clause, the evaluator can name the underlying definition where Elixir
reports an interpreted function. The rendered argument list and stack
trace can differ. An unconditional earlier clause can also trigger a
later checker warning for an unreachable wrapper that Rust still lacks.

### Replacing definitions by name and arity, 2026-12-17

For a literal list passed to Kernel's `defoverridable`, the expander
sets aside each named definition. A replacement starts with a fresh
set of clauses and may change visibility. At module completion it
restores any untouched implementation with `from_super: false`.
A macro that is set aside is unavailable to a local call until replaced
or restored. An earlier local call to a macro defined later also fails.

Setting aside a definition removes its old default argument count from
the conflict check. The lower arities already generated still forward
to the replacement. Before this fix the compiler rejected the new
`bounds/3` in `tests/expander/cases/overridable.ex` for conflicting with
`bounds/2`. The test calls the retained one-argument wrapper, which
forwards through the new two-argument wrapper to the three-argument
definition. It also calls a private replacement with two clauses and a
restored macro from another module.

The comparison matches 943 modules, all 171 rejection cases and 37
programs with warnings. The new rejections cover a missing definition,
both changes between a macro and a function, and calls made before
a macro is available. The native and actor project checks compare
`OverrideRunner.main/0` with the pinned compiler. Computed declaration
lists, declarations by behaviour and explicit `super` calls remain
unsupported at this stage.

### Explicit super calls and captures, 2026-12-17

An override carries a version number for each name and arity. The first
`super` call or capture materializes the previous version as a private
definition. Other calls from the same version share it. A later override
can call this implementation in turn. The definition table is specific
to one module, including when source modules are nested. Macro captures
and calls with reordered arguments use closures.

The oracle matches 947 modules, 176 rejected programs and 37 programs
with warnings. The new cases check two successive replacements, restored
overrides, private definitions inside closures, macro captures and
argument order. Missing targets, wrong arity, a guard and a call outside
a function have rejection controls. A separate CLI test checks the
top-level script diagnostic without exposing the generated entry name.
`tests/expander/cases/super.ex` also runs as a native and actor program.

## GenServer and before-compile macros, 2026-12-17

Rust expands an independent GenServer macro. Its callbacks can be
overridden individually. The before-compile hook supplies an init/1
when the user omits it. The comparison matches 955 recorded modules,
177 rejections and 38 programs with warnings. The two-hook example
checks that a later macro sees the definitions emitted by the first.

`tests/m0/independent-server.ex` replaces every generated callback and
compares the complete caller expansion against pinned Elixir. Generated
defaults have different bodies and source locations. The separate
`tests/project/gen-server/defaults.ex` exercises them through child
specifications, code changes, termination and a running actor. Arbitrary
child options still need coverage.

The generated callbacks look up the current registration at the time of
the call. The [missing callback test](../../tests/project/gen-server/missing-callbacks.ex)
checks both error messages before registration, while registered and
after unregistering. The [unexpected message test](../../tests/project/gen-server/unexpected.ex)
uses a primary Logger filter to verify the report label, domain, error
tag and message for both named and unnamed servers. The filter invokes
the report callback and checks its format and arguments. A subsequent
call verifies that the worker retained its state.

## Declaring overridable OTP callbacks

Rust resolves the alias at the declaration site. During module evaluation it
checks the accumulated behaviour attributes and intersects the public OTP
callback signatures with the definitions already stored. An optional
callback that was never defined does not acquire an implementation.
The existing super and restoration machinery handles the selected functions.

The two override fixtures cover an alias for GenServer, the Erlang atom
gen_server, Application and Supervisor. Both clients build from source
without pre-expanded definitions. The built-in callback lists cover the
three OTP interfaces and their Erlang counterparts.

## Computing override declarations

The expander expands each declaration in the lexical environment of the
call and evaluates it alongside attribute reads and module assignments.
The override-values fixture selects the first implementation through a
module attribute, then uses a concatenated list to override it again
along with another function. Both native and actor clients exercise super.
The missing-behaviour fixture checks the error for a known callback
interface used without a preceding behaviour attribute.

The preceding OTP comparison on December 18 matched all 961 modules,
all 177 rejections and all 38 programs that warned. The parser resolved
all 18,692 references across the 878 test inputs in that snapshot.

## Source-defined behaviours

A behaviour module stores callback signatures in the same abstract type
format as function specs. Overloads share one key. Each optional callback
is marked at its first signature. Compiling a later module consults that
payload first. This avoids treating a source module named after a built-in
behaviour as the built-in. The override-source client exercises both a
required callback and an optional one while omitting another optional
implementation. It also checks that an ordinary spec can coexist with
callback signatures. Computed optional lists and types outside the current
spec vocabulary still stop expansion.

The evaluator and backend now generate behaviour_info/1 from these
signatures as they load the module. It answers callbacks and
optional_callbacks through ordinary function clauses. Like the function
generated by Erlang it stays out of the source definitions and the
Elixir import list. In override-info the implementation asks for its
optional keys at compile time, then a client reads both sets at runtime.
Two signatures for compute/1 give one key.

## OTP callback lists

OTP overrides, evaluated queries and runtime queries with dynamic
selectors use the same callback lists. Elixir's GenServer requires init/1
and supplies defaults for calls and casts. The Erlang behaviour requires
init/1, handle_call/3 and handle_cast/2. Their callback order also differs.
The override-contracts client prints both lists for each of GenServer,
Application and Supervisor and their Erlang equivalents. It reads optional
keys both in a module attribute and inside the client. The comparison
runs the same source separately on pinned Elixir and OTP.

## Macro callbacks

A macro callback has two signatures. Its exported name begins with
MACRO- and its arity includes the caller. In the definition table it
keeps its source name and arity. The compiler groups signatures by
source key before adding the caller to each alternative. The mixed
twice/1 declarations in override-macro reproduce this grouping on
Elixir 1.20.5. The fixture overrides a macro and a function, invokes
both through super and prints the public and optional callback lists.

On December 18 the source behaviour comparison matched all 966 modules
and all 178 rejections, including exact wording for the missing behaviour
attribute. The two negative expressions in the unit test also check
the reason and source position of an undefined variable and function.

The override-query client also captures the Erlang function and supplies
both selectors through a parameter. The linker supplies the same clauses
as the evaluator for each OTP interface requested by a call or capture.
A separate Rust test defines a local GenServer behaviour. Both an
evaluated list and a behaviour declaration select its adjust/1 callback,
even though the OTP contract contains no such function.

The native target checks process-service calls before entering their
definitions. The first native comparison exposed that the check also
blocked GenServer.behaviour_info/1. The classifier now distinguishes
that arity from operations like GenServer.call/3. The earlier source
shadowing test also runs the overridden function in the Rust evaluator.

### Unreachable clauses, 2026-12-18

The checker examines the final definitions, including generated wrappers,
after override resolution. It ignores unreachable private functions.
A repeated variable constrains a match, while distinct variables, separate
underscores and aliases of unconstrained variables leave it unrestricted.
An ordinary guard can leave later clauses reachable. An explicit
`@compile :nowarn_nomatch` suppresses the Erlang warning.

The pinned comparison matches 976 modules and 178 rejected programs.
The hidden-clauses fixture checks seven messages including a macro,
a zero-argument wrapper and two ordinary clauses after the same catch-all.
The comparison sorts checker messages by position separately from the
ordered expansion warnings. It compares the complete message, position,
span and multiplicity. Identical partial patterns and type-based
redundancy diagnostics have different messages and remain open.

### Partial patterns and nested handlers, 2026-12-18

The independent checker now compares the surviving fields of a pattern
after matching literal values and constructors. A repeated variable adds
an equality condition. A guarded wildcard splits a run of literal patterns
without covering later clauses. Equal list, tuple, map and binary patterns
can hide a later match. A branch that covers all remaining fields reports
the first clause it hides.

In a try expression the rescue and catch heads share a dispatch. A plain
rescue covers errors, including a later error catch. Selecting exception
types leaves other errors reachable. The oracle exposed four missing
warnings across three preexisting inputs when the original implementation
only checked definition heads. The comparison now includes case, receive
and anonymous function arrows. The partial-patterns fixture has twenty
checker messages. The location is the definition name or the arrow token.

The focused comparison matches 916 modules across 580 standalone programs
and the library, all 178 rejections and the warnings of 758 programs.
The separate project comparison adds 62 modules. Elixir type-based
redundancy reports are still distinct. Complex overlapping maps and
bitstrings need additional cases.

### Definition locations in quoted code

The independent-location fixture compares both the caller's definition
line and the kept file and line inside the macro. It also checks the
generated flag on a separate definition and executes both definitions
in native and actor programs. The pinned expansion comparison matches
980 modules across 581 standalone programs, the library and 21 projects,
all 178 rejected programs and the warnings across 759 inputs. The
executable fixture prints {5, 5, 7} in both profiles.

### Application callbacks

The evaluator runs Application.__using__/1 from independent macro
source through the ordinary use and require path. The default stop/1
returns :ok and an override can call super. Both profiles match the
pinned callback results for application-defaults.ex. A direct expansion
probe shows why this is a behavior comparison. The kept file and line
identify the independent application.ex definition, while the pinned
compiler identifies its own source. The independent-location comparison
still checks metadata exactly for common input. Starting an application
tree requires additional runtime support.

### Child specification macros

Agent, Task, Supervisor and DynamicSupervisor now provide __using__/1
through independent source modules. The test compares child IDs, start
tuples, Task restart policy, supervisor type, shutdown and an override
using super in native and actor programs. The GenServer startup and
registration comparisons still match across one, two and four workers.

A source module with the helper's name reproduced a dispatch bug in the
first implementation. Only the bundled providers receive the private
helper in their evaluator. A lowering test gives the namesake a raising
body and checks the option's single compile-time output across two calls.
Full supervisor initialization and computed option lists need further work.

### Supervisor child specification overrides

Supervisor.child_spec/2 accepts a map, a literal module or a pair with
the callback module and its input. Literal overrides on a map keep its
known fields, so the startup planner can see the start tuple and policy.
The full program evaluates child inputs and override expressions in order.
Computed lists use a source helper. The child-specifications fixture checks
whole maps, duplicate keys, argument effects before the callback and an
invalid key with a later effect. All five constituent programs matched
pinned Elixir natively and with one, two and four actor workers. The
computed-options startup case also matched across all three worker counts.
Bound module pairs and errors for missing callbacks still need coverage.

### Unreachable arrows

HiddenBranches adds twelve checker diagnostics from case, anonymous
functions, receive, catch and try else. A single catch pattern matches
throws, so a following exit or error remains reachable. The oracle checks
these diagnostics separately from the ordered file warnings. This program
has zero file warnings and twelve checker warnings. It belongs in the
matching module list. The initial comparison matched 981 module payloads
and all checker messages but failed the sort and file-warning manifests.

The corrected hidden-branches comparison matches 981 of 981 modules,
178 rejections and 760 warning comparisons. Keyword.put during bootstrap
also confirms the three references after use Agent without assumptions.

### Child callback errors

An absent Elixir module and a known module without a public child_spec/1
raise distinct ArgumentErrors when supplied directly. The compiler reads
the actual expanded exports and evaluates both the child argument and
the overrides before the error helper. The two diagnostics and the
successful saved and forwarded module calls match pinned Elixir in both
profiles. Errors through arbitrary forwarding functions, late module
selection and missing Erlang modules need further comparisons.

### Environment in guarded definitions

The stored definition identifies the caller and records the kept origin.
Use that origin for __ENV__.file inside the function. Check the shape of
the location before interpreting either the header or a quoted node.
The guarded example previously printed the caller file and line 6.
It now prints the specified provider file and line 6 under both targets.
The full expansion comparison matches 984 modules across 583 standalone
programs, the library and 21 projects, plus all 178 rejections and the
warning comparisons on 761 programs.

### Special forms and definitions on December 18, 2026

Stage 2 of the expander, special forms and definitions in Rust
(crates/exnative-expander), compared module by module with the oracle by the
expanderComparison check: on 2026-12-18, 984 of the 984 recorded modules
(including all 25 in ExNative's standard library) expand exactly as Elixir
does and none differs, scripts and the directives alias, require and import
included, and the 178 programs Elixir rejects (tests/expander/rejects and the
two milestone cases) are rejected with Elixir's errors at the same positions,
every recoverable one up to the end of the first failing module, then a fatal
one or the exception, each in Elixir's words (tests/expander/worded.txt), and
Elixir's modules are known by their functions and macros (modules_table.rs,
generated from pinned Elixir); a program's warnings are Elixir's wherever the
expander emits their reason, so far those for variables, unused aliases,
imports and requires, a comprehension's unused :uniq, a complex module in a
capture, a struct's __struct__ key, code whose value nothing uses, a 0.0
pattern, a clause apart from its function, True, False or Nil as an alias,
deprecated parentheses, an unknown bitstring type and an import's repeated or
undefined functions, a try of do and else alone and a rescue after a catch,
an else of a with whose clauses always match, defaults beside other clauses
of their function, a list's length compared with 0 in a clause's guard, a
private function nothing reaches, an import of a special form and a module
defined again, every warning the recorded programs carry, those of the
programs it rejects as Elixir does included (tests/expander/warned.txt).
Calls to a macro without require match the checker's warnings including
no_warn_undefined suppression. The project oracle compares 62 of 62 modules
from successful non-Phoenix Mix builds. The comparison also covers the .ex
fixtures from m0 through m10. The checker reports clauses hidden by an
unconditional clause, including generated default wrappers. The focused
comparison also covers identical partial patterns and nested rescue, catch,
case, receive and anonymous function clauses. Definition metadata from quote
location: :keep and generated: true also matches. Guarded definitions use the
provider file and line inside the body. Unconditional arrow warnings
distinguish bare catch reasons from catches of every class. Extend it to
type-based redundancy reports and keep expanding library coverage before
Phoenix

### Kernel expansion on December 18, 2026

Then ExNative's own Kernel, as Elixir source run by the evaluator, its macros
implemented independently of kernel.ex, with a representative subset matching
the oracle before the rest (owner's answer 2026-12-13); the subset (if,
unless, !, &&, ||, and, or, |>, to_string, <>, in, .., ..//) matches since
2026-12-14, ~c, ~s and ~w of plain text, raise, is_struct/1, put_in/2 and
update_in/2 since 2026-12-15, then the escapes and interpolations of
lowercase sigils, ~S, ~C, ~W, match?/2 and ~r, defstruct (ExNative's own, in
the expander) and @enforce_keys since 2026-12-15, the rest to follow by the
modules they stop: remaining defimpl forms (explicit targets and target lists
for String.Chars, List.Chars, Inspect, Collectable and Enumerable since
2026-12-16, nested implementations with implicit targets, __MODULE__ and
inline bodies since 2026-12-17). Literal defexception and mixed update_in and
get_and_update_in paths match since 2026-12-16. ISO date and time sigils and
interpolated ~w match since 2026-12-16. Raw ~R patterns and explicit /E
exports also match. The full range, tap, then, to_charlist, is_nil and
is_non_struct_map now match too. get_in/1 and pop_in/1 now cover field and
Access paths, including the three recorded invalid forms. Structs by name and
exceptions with or without a name match in guards and expressions. Public and
private guard macros match in guards and expressions, including defaults,
repeated parameters and the guards from tests/m3. The evaluator runs
generated forwarding clauses in source order alongside explicit clauses.
Invalid option keys for if and unless raise ArgumentError at the call. The
expander evaluates defoverridable lists in source order and selects earlier
implementations of callbacks declared by OTP or an earlier source module.
Function and macro callback signatures are grouped by their source key.
Generated behaviour_info/1 supplies those keys to compile-time and runtime
callers. It can replace or restore functions and macros. Explicit super calls
and captures reach previous implementations of functions and macros. The
evaluator runs before-compile macros in registration order. Application
supplies an overridable stop callback. Agent, Task, Supervisor and
DynamicSupervisor supply overridable child specifications. GenServer
generates overridable callbacks and captures child options at compile time,
including computed keywords and module attributes. The default handle_info
callback emits a structured Logger report. Declarations by behaviour support
GenServer, Supervisor, Application and their Erlang counterparts.
Supervisor.init and DynamicSupervisor.init compute flags without an actor.
Literal child lists in Supervisor.init preserve callback order after all
argument expressions. Direct and forwarded child module calls distinguish
missing Elixir modules from missing public callbacks at runtime. Extend these
to user-defined callbacks and general child specifications. Integer parity,
binding/0 and binding/1, explicit contexts with var! and list prefix patterns
also match. Kernel.use/1 and use/2 now expand local source macros, including
grouped targets and helpers chosen by apply/3

### Kernel.reraise from source

The independently implemented Kernel shares exception construction
between `raise/1` and `reraise/2`. The latter and `reraise/3` emit a
call to `:erlang.raise/3` with the supplied stack expression. The
expanded trees match pinned Elixir for a variable, text, interpolation,
a module, an exception struct, keyword attributes and the current
rescue stack. The same fixture checks the existing raise forms. The
expansion check covers 984 modules. Execution is a separate check.

The independent native and actor programs retain the first source
frame when a rescue reraises the exception, supplies a replacement
message or changes the class to ArgumentError. The backend constructs
RuntimeError and ArgumentError values, recognizes exception structs
and reuses the current stack when replacing a cause. Inspecting an
ArgumentError message borrows the caught error so the same handler
can still read its stack. Fabricated and stale stacks remain unsupported.
The Kernel.Utils helper accepts binary messages and typed exception
structs. A module supplied as a variable still needs separate resolution.

The independent Kernel source now expands `alias!/1`. In one quoted
expression, the ordinary alias resolves to the macro author's module
and the escaped alias resolves to the caller's module. The test
checks both remote calls and the corresponding atoms, an ordinary
data atom and a path starting with `__MODULE__`. The expanded trees
match pinned Elixir for all four modules. Both native and actor runs
have the same output with one, two and four workers.

`destructure/2` counts the pattern slots during expansion. The
generated assignment calls a native helper that takes exactly that
many items and supplies nil for missing values. A zero-length pattern
still evaluates its argument once. The new case checks that effect,
the value of the assignment, excess values, short and empty lists,
nil input and a nested tuple pattern. All 989 expanded modules and
178 rejection diagnostics match the reference. Both targets match
its output with one, two and four workers.

The old spelling `to_char_list/1` expands through `Kernel.to_charlist/1`.
Both unqualified and remote calls report the pinned deprecation message,
once per old call. A direct compiler test checks their source positions
and the absence of a warning on the new spelling. The expanded module
and both executables agree with pinned Elixir, including the non-ASCII
code point. The comparison now covers 990 matching modules.

### Debugging a value

Kernel.dbg/0, /1 and /2 expand from source. For a value report, keep
the options before the expression and evaluate each once. Only the
escaped copy goes through the quoted printer. The backend recognizes
the matching hygienic bindings and Macro.__dbg__/3 call together. It
prints the report and returns the original value. This also handles
the binding() inserted by dbg/0.

The native and actor probes compare the bytes of nested IO.inspect
calls, a limited list, a UTF-8 string, a hidden location and a report
with colors disabled. Pinned Elixir still emits control sequences by
default on a pipe. The path in the heading is relative to the build
directory when the input lives under it.

This covers value reports inside functions. Module-level output,
reports with intermediate steps such as pipelines and branches,
computed option lists and custom syntax colors need more work.

### Kernel macro inventory for the supported corpus

The pinned Kernel has 76 macro name and arity pairs. The expander
handles 18 declaration and attribute forms directly. The other 58
expand from independently written source in the compile-time evaluator.
A test compares the source exports and the explicit list of direct
forms with the pinned inventory. A separate instrumented comparison
observed all 58 source macros expanding successfully in the corpus.
The instrumented build supplies no input to production builds.

For defdelegate/2 the public head retains defaults. The forwarded call
uses only the bound arguments, with the first occurrence of each option
winning. Both targets exercise alias resolution, renamed calls, a
qualified Kernel invocation and an Erlang destination. Missing and
false targets, direct recursion and guards have pinned error messages.
Computed options and the deprecated append_first option remain outside
the supported forms.

The comparison matched 993 expanded modules, including 62 across 21
projects, and all 182 rejection messages. The inventory counts macro
entry points. Additional argument shapes still need independent checks.

### Type-based redundancy reports

A previous clause can cover a type even when the Erlang pattern
compiler gives no warning. Conversely, matching a literal integer
does not cover its whole type. The Rust expander now tracks both
facts separately. A type report and an unreachable-pattern report
can occur at the same position. The comparison retains both.

The pinned 1.20.5 checker visits definitions in descending name and
arity order. It retains variable versions bound by open list patterns
while checking guards on later definitions in the same module. The
type-coverage fixture distinguishes a guard on such a version, a guard
on a different argument and a definition checked before the list.
This behavior affects diagnostics only.

Enabling the full redundancy message in the oracle exposed 38 missing
reports in six programs before the change. All now match by text,
line, column, span and multiplicity. The comparison covers definitions,
macros, case, receive, anonymous functions, catch and try-else, with
variable provenance on guarded list lengths and shorthand catches.
It matches 995 modules and all 182 rejection messages. The inventory
now covers 135 of 198 diagnostic reasons. The remaining reasons are
listed in tests/expander/unbuilt-diagnostics.txt.

This covers the observed redundancy reports. It does not infer every
guard, union or bitstring type. Exhausting the type of a case subject
has its own diagnostic. The checker leaves that separate.

### Function names after template evaluation

A generated definition can itself be named unquote or unquote_splicing.
The expander used to interpret the stored function name as another
fragment, rejecting the URI decoder before lowering. Once the template
has run, inspect the arguments and guards for remaining fragments
without evaluating the name again. The expanded guarded and unguarded
definitions match pinned Elixir. All 996 modules and 182 rejections
still agree.

### Repeated literal keys in maps

Compare expanded literal keys by their external term encoding. A repeated
key in a map pattern still stops expansion. An expression or map update
warns at the map and continues. Each repetition warns again. Variables
do not count as literal keys, and an integer is distinct from the float
with the same numeric value.

The position fixture formerly accounted for the only missing warning.
The new map fixture covers a third occurrence, a binary key in an
update, a tuple key, two distinct numeric keys and a repeated variable.
The separate comparison against pinned Elixir 1.20.5 matches all 776
programs, including the exact warnings for 41. It matches 1,002 module
expansions and all 182 rejection messages as well.
