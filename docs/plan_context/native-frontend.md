# ExNative's own frontend

[Decision 0010](../decisions/0010-independent-implementation.md) calls for a
frontend written in Rust: tokenizer, parser, a macro expander with our own
`Kernel`, and a compile-time evaluator for the macros of user code and
dependencies. The owner direction of 2026-12-06 makes it the main line of
work, with correctness before Phoenix: no framework qualification is
attempted until the language and OTP behavior below it are verified.

## Why it matters beyond independence

The original frontend runs Elixir's compiler and receives definitions after
Elixir has expanded them. By then an alias such as `Logger.Formatter` has
become a plain atom, so the analysis no longer knows that the source wrote it
as a module name. Our parser keeps that information, and later stages can use
it.

The Rust alias walker records module references in evaluated quote options
and dotted escapes. A nested quote owns its body. When `use` may have
introduced a binding, the expander can resolve it in the caller's
environment. Standalone files and Mix projects join those resolutions to
the source roles by file, line and column. Generated aliases have their
own hygiene metadata. If one source position expands to different modules,
the report leaves the resolution unconfirmed.

The separate `parserAliases` comparison checks the syntax walker directly
and consults the Rust expander for assumptions after `use`. Every test file
compiled by the oracle must match. The checked-in list also prevents a
previously verified file from disappearing from the comparison. All 18,400
traced references in 854 test files match pinned Elixir. Expanding
`use GenServer` confirms the last eleven sites in `tests/etf/peer.exs`.
The test comparison now requires independent confirmation after every
`use`. A control inserts an unknown provider on the same line and keeps
the original coordinates. The names still match by spelling, but
`--no-assumptions` must reject the unconfirmed references.

In the separate Phoenix
corpus the individual file comparison still misses the `Layouts` alias
injected by another module. The independent Mix regression covers that
pattern with the macro and caller in separate files. It does not establish
that the compiler can expand the complete Phoenix dependency graph.

Nested `defimpl` declarations retain the enclosing module as their default
target. The compiler collects struct fields before lowering callbacks, so
an implementation can construct its enclosing struct. The
`independent-impl.ex` fixture checks module identities, literal atom equality
and dispatch through `String.Chars`, `List.Chars` and `Inspect` on both targets.
The `List.Chars` check also exercises an effectful choice between a struct
and a binary, Unicode conversion, and identity for proper and improper lists.

## Steps

1. **Parser oracle harness (tests only).** For each corpus file, record what
   `Code.string_to_quoted/2` returns, with columns and token metadata, in a
   canonical serialized form. The corpus is Elixir's own library sources at the
   pinned version, the pinned packages already among the build inputs, such
   as Phoenix and Plug, and every Elixir file of the repository: our
   standard library and frontend, the test fixtures, the examples, the
   benchmarks, the Nix helpers and the expander's own Kernel
   (`crates`, since 2026-12-14). Each top-level folder holding one is a
   root (`parserCorpusRootPaths` in `flake.nix`), and evaluation fails when a
   tracked `.ex` or `.exs` file lies outside them, so a new file is compared
   from the start (2026-12-11). The Elixir the build generates for programs
   to compile (Elixir's extracted tests, joined fixtures, the Erlang
   translation's generated project, Phoenix's generated app) is a root too
   (`parserCorpusGenerated`), and the program builder refuses a fixture
   root that is neither a repository path nor one of these. The Elixir the
   shell scripts write is compared by a check of its own,
   `parserScriptCorpus`: `tests/parser/script-elixir.lua` takes each quoted
   heredoc that `cat` writes whole to a `.ex` or `.exs` file, and fails on
   other writes unless the comment identifies a captured group or says why the source is not
   compared (`# parser corpus: not compared, REASON`). Elixir that an Elixir
   script writes while a check runs is the part no check sees. A Nix
   check compares our parser's output with the recording and reports each
   mismatch by file, line, and first differing node. This recording runs only
   in tests. The default Linux AMD64 compiler uses the Rust frontend.
2. **Tokenizer and parser.** Reproduce those trees exactly in both option
   sets: plain (line numbers only) and detailed (columns and token metadata
   such as `closing`, `do`, `end` and `end_of_expression`), which the current
   frontend uses and macros can observe. Behavior comes from Elixir's syntax
   documentation, its test suites, and the oracle. Under the owner direction
   of 2026-12-06 recorded in decision 0010, Elixir's tokenizer and parser
   source may serve as a specification of intent, rebuilt rather than
   translated, and the snippets and expected trees of Elixir's parser tests
   (`kernel/parser_test.exs`, `kernel/string_tokenizer_test.exs`, the Erlang
   `tokenizer_test.erl`, and the `string_to_quoted` tests in `code_test.exs`) are a specification and a
   second, snippet-level corpus for the oracle.
   Mutated copies of the corpus (`tests/parser/mutate.exs`, deleting,
   repeating or swapping lines and characters) carry the comparison beyond
   code as written, and each rule they reveal keeps a small file in
   `tests/parser/cases`, which the oracle records like any corpus file.
   Every input of two and three tokens from a core vocabulary of 57
   tokens (`tests/parser/enumerate.exs`) is compared too, with 200,000
   sequences of each length from four to six drawn from a fixed seed, and
   every input of two and three tokens from a full vocabulary that a check
   verifies reaches every terminal of the grammar and every operator and
   reserved word of the tokenizer, with every pair of operators and every
   operator and reserved word as a name; each run is one bundle file of
   inputs rather than a file per input. An input both reject is placed
   when the parser's syntax error sits at Elixir's line and column: the
   placed corpus files are listed in `tests/parser/placed-SET.txt` and
   must stay placed, and each enumeration run must place at least as many
   inputs as `tests/parser/enumeration-placed.txt` records. A placed input
   is also worded when the parser's error is Elixir's whole term, its
   metadata, message and token: every rejected corpus file is, and the
   files in `tests/parser/worded-SET.txt` must stay worded, and so is
   every rejected enumerated and derived input, each run held to the count
   `tests/parser/enumeration-worded.txt` records. Trees are
   compared only for input Elixir
   accepts: most of the corpus (2,572 of its 2,800 files) and of the
   mutated files, but only 9% of the enumerated inputs (751,704 of
   8,338,292); the rest test rejection. So the same check also runs three
   sets of 100,000 inputs drawn from Elixir's grammar
   (`tests/parser/derive.exs`, seeds 1 to 3, the grammar read as a
   specification), of which Elixir accepts 219,084. Each run prints how
   many inputs Elixir accepts and must keep at least as many as
   `tests/parser/enumeration-accepted.txt` records, so that inputs
   drifting toward invalid code cannot weaken the comparison unnoticed.
   Every production of the grammar is reached by an input Elixir accepts,
   in the corpus or the derived runs, except 14. The nine whose action
   reports an error are listed in `tests/parser/rejected-productions.txt`,
   and each is reached by an input Elixir rejects that the parser rejects
   with Elixir's whole error. `tests/parser/unreached-productions.txt`
   lists the other five with the reason no input reaches them: two the
   tokenizer never feeds (a newline after a dot, and one after `%{}`),
   and three whose terminals come only from the `existing_atoms_only`
   option, which the frontend does not set. The `parserReductions` check
   counts the rules the parser reduces by on each input
   (`parser-reductions`) and fails on any other unreached production, on
   an error production no worded rejection reaches, and on a listed one
   that an input reaches otherwise than its list says. When it came in
   (2026-12-11), seven productions that valid code reaches had no
   accepted input: a newline after a range's `//`, a step that is a call
   without parentheses, map pairs whose value is a call with a do block,
   and `__cursor__()` after a keyword list in three places. Three corpus
   cases reach them now, with Elixir's trees. The corpus and derived runs
   then reached eight of the nine error productions, and the parser gave
   all 81,191 of their rejections Elixir's whole error; a rejected corpus
   case reaches the ninth, keywords in parentheses after a space
   (`foo (a: 1)`).
   Since 2026-12-07 the parser runs on LALR(1) tables generated from
   Elixir's grammar ([decision 0013](../decisions/0013-grammar-derived-parser-tables.md)),
   with the grammar's actions adapted to Rust behind one exhaustive match
   (under Elixir's Apache 2.0 license, like the tables),
   so it stops where Elixir's automaton stops. The tokenizer reports
   what Elixir's rejects at Elixir's position: unterminated strings,
   heredocs and sigils at their opening delimiter, invalid escapes once
   the string is read, forbidden characters in text at the character,
   and characters that start no token where they stand. An identifier
   that mixes scripts is placed at its last character when Elixir can
   suggest a simpler spelling (its NFKC, or its confusable skeleton under
   UTS #39) and at its start otherwise, which a check confirms against
   Elixir for every character that may continue an identifier (101,145
   inputs). The parser places all 228 corpus files both reject and every
   one of the 7,667,504 enumerated and derived inputs both reject in each
   option set, with none elsewhere and none unsupported. Unsupported is to
   mean only a construct recognized but not yet built (owner direction of
   2026-12-07). Elixir's whole error, `{meta, message, token}`, is now
   compared too, and reproduced for yecc's "syntax error before:" errors
   ([Elixir's syntax error messages](parser-messages.md)).
   Running Elixir's tokenizer under `cover` over the corpus and the
   derived runs (2026-12-12) left 146 of its 758 executable lines unrun,
   and 18 of the 117 of `elixir_interpolation`, most for options the
   frontend does not set (cursor completion, existing atoms only, a static
   atom encoder, preserved comments). Probes of the others found three
   disagreements. Quoted atoms, keyword keys and function names whose
   escapes leave bytes that are not UTF-8, which Elixir rejects with the
   message of the `UnicodeConversionError` it raises (Erlang's `unicode`
   module calls the bytes incomplete or invalid by its own rule, and
   `inspect/1` prints at most 200 of them), were reported unsupported, or
   for function names parsed. A charlist's bytes were checked in the
   tokenizer rather than in the parser, losing the tokenizer's warnings.
   A sigil name that `sigil_` makes longer than an atom may be was
   accepted. All three now agree, with corpus cases. Corpus cases now
   reach every line only the probes had reached (a `?` before each
   control character Elixir warns about is generated, as the Prepend
   cases are), and the `parserTokenizerCoverage` check runs the oracle
   under `cover` (`tests/parser/oracle_cover.exs`) over the corpus and
   the derived runs: 742 of the 875 executable lines run, and
   `tests/parser/tokenizer-unrun.txt` names each of the other 133 with
   the reason no input reaches it (options the frontend does not set,
   the identifier tokenizer of Elixir's bootstrap, `Macro.unescape_string`
   with a map of its own, and branches earlier clauses leave no input
   for). The check fails on an unrun line the list does not name and on
   a named line that runs.
   The enumeration joins whole tokens and ends every input with a
   newline, so it never ended an input right after a token or held a
   character that makes none. Comparing every input of one and two
   characters, alone and after a few prefixes (2026-12-12), found three
   disagreements, and every input of three characters three more. A `?`
   that ends the input was reported unsupported, where Elixir reports an
   unexpected token. A keyword's `:` that ends it made a keyword, where
   Elixir needs whitespace after the `:` and rejects it alone. A
   delimiter left open before a comment that ends the input was missing
   after the comment, where Elixir's column stays at its `#`; after a dot
   and a comment, Elixir's column goes back to 1 (`tokenize_dot/6`); and
   after the name of an incomplete sigil, which Elixir drops, the input
   ended at the `~` rather than after the name. A carriage return after a
   sigil's name was a line break in a string, where Elixir rejects it as
   the delimiter before reading any text. All six now agree, and the
   character runs (`tests/parser/characters.lua`) hold them: every input
   of one, two and three characters of printable ASCII, tab, newline and
   carriage return (one character also after a few prefixes), each
   ending where its characters end and with a newline after them,
   1,902,768 inputs, which `parserEnumeration` compares in each option
   set with every rejection placed and worded and every tree Elixir's.
   Past three characters every input is too many, so a run of their own
   (`chars-sampled`) draws 100,000 strings of four to six of the same
   characters from seed 1, each ending both ways: of its 200,000 inputs
   Elixir rejects 151,106, each placed and worded, and accepts 48,894,
   each with Elixir's tree, and a probe of 500,000 more found no
   disagreement either. Under `:cover` the character runs alone run 537
   of the tokenizer's 875 executable lines and none that
   `tests/parser/tokenizer-unrun.txt` names, so adding them to the
   coverage check would leave its list as it stands; they stay out of it,
   where they would add about four and a half minutes of instrumented
   recording for no line the corpus and the derived runs leave unrun.
3. **Alias fact table.** See below.
4. **Expansion.** The macro expander, our own `Kernel`, and the compile-time
   evaluator follow as a separate milestone. Until they land, Elixir still
   expands programs. [Our own macro expander](native-expander.md) proposes
   its stages, starting from an oracle of Elixir's expansion, and asks the
   owner three questions.

## Parsing with our parser in the frontend

Until the expander exists, our parser can still take over parsing: the
frontend hands its tree to Elixir's compiler in place of the tree from
Elixir's parser, so that every build and check exercises the parser, not
just the corpus. The frontend parsed at these places:

- `Capture.compile` (`frontend/capture.exs`), for a single file, with
  columns and token metadata, then `Code.compile_quoted/2` (our parser
  since 2026-12-10, step 2 below);
- `OriginalMacroEvidence.from_project`
  (`frontend/original_macro_evidence.exs`), which parsed each project
  file again, with Elixir's parser and with columns and token metadata,
  to attribute the macro calls the compiler traced to the definitions as
  written. Since 2026-12-11 it reads instead what the parse that compiled
  the file recorded (`OriginalMacroEvidence.parsed/2`), and parses
  nothing (step 3 below);
- ExNative's own standard library (`frontend/stdlib.exs`) and native
  helpers (`frontend/exchange.exs`), which `Code.compile_file/1`
  compiled, parsing them with Elixir's parser. Since 2026-12-11
  `Parser.compile_file/1` parses them with our parser, in the compiler's
  parser options as Elixir's compiler does, and compiles the tree;
- `frontend/runtime_config.exs`, for a project's `config/runtime.exs`,
  in the plain option set (our parser since 2026-12-10);
- a Mix project's own files, which Mix compiles through
  `Kernel.ParallelCompiler`. Its workers call `:elixir_compiler.file/2`,
  which reads the file and runs Elixir's parser itself, with no option
  to supply a tree. `:elixir_compiler.quoted/3`, which compiles a tree, is
  exported, but the worker protocol around it (the callback after each
  file, the deadlock handling of `Kernel.ErrorHandler`) and Mix's
  manifests are not open to a substitute parser.

What the frontend needs from the parser beyond the tree:

- **Warnings.** `:elixir.string_to_quoted/5` emits the tokenizer's
  warnings (18 sites in `elixir_tokenizer.erl`: needless quotes around
  atoms, keywords and calls, single quotes around charlists, atoms,
  keywords, calls and heredocs, the deprecated operators `^^^`, `<|>` and
  `~~~`, character literals of control characters or with needless
  escapes, a name ending in `!` or `?` before `=`, the atom `::` written
  `:::`, `&&&`, `|||`, `^^^`, `+++` or `---` before its own character,
  and a heredoc line indented less than its closing delimiter, plus the
  Unicode lint of confusable identifiers) and the parser's seven kinds (trailing
  commas in call arguments, pipes into calls without parentheses,
  `not expr1 in expr2` and `!expr1 in expr2`, empty parentheses, a stab
  clause with nothing after `->`, a call without parentheses as a
  keyword's value, and an operator followed by a call without
  parentheses after a `do` block). The tokenizer's are emitted once
  tokenizing succeeds, even when parsing then fails; the parser's only
  when parsing succeeds; the lint comes after the tokenizer's others.
  Our parser reproduces them all: the tokenizer's in
  `crates/exnative-syntax/src/lexer/warnings.rs` and the scanner, the
  lint in `src/elixir_tokens/lint.rs`, over the tokens Elixir's parser
  sees (an identifier before `do` is not compared), and the grammar's
  in `src/lalr/warn.rs`, each where Elixir's code gives it, in Elixir's
  order. The oracle records each input's warnings as Elixir collects
  them, `{location, message}` pairs from the exported
  `:elixir.string_to_tokens/5` and `:elixir.tokens_to_quoted/3` (the
  steps of `Code.string_to_quoted/2`, so its trees are the same by
  construction), with each message as a binary, whether Elixir built it
  as a binary or a charlist. Every comparison, of the corpus and the
  mutated, enumerated and derived inputs, requires the parser's
  warnings to be Elixir's exactly (`src/warnings.rs`). A survey on
  2026-12-10 found warnings in only 16 of 1,632 corpus files, so the
  enumerated and derived inputs carry most of that comparison:
  in each option set it covers 1,219,971 of the 8,638,292 enumerated and
  derived inputs, besides 1,816 mutated inputs and 35 corpus files. The
  frontend emits them through Elixir's own `:elixir.emit_warnings/3`, so
  they read as Elixir's do.
- **Option sets.** The frontend parses a single file with columns and
  token metadata, but Elixir's compiler parses a project's files with
  columns alone, its default `parser_options`, and so will the project
  scheduler. Every comparison therefore runs in three option sets:
  `tokens`, `columns` and `plain`. Columns alone matched on the whole
  corpus when it was added (2026-12-10).
- **Errors.** When source is rejected, the frontend must report what
  Elixir reports: a `SyntaxError`, `TokenMissingError` or
  `MismatchedDelimiterError` with its code snippet. Our parser already
  returns Elixir's whole `{meta, message, token}` for every rejected
  corpus file, and `:elixir_errors.parse_error/5`, which
  `string_to_quoted!` calls with that triple, is exported, so the
  frontend raises the same exception from ours.
- **The encoding.** The tree crosses from the compiler to the VM in the
  external term format; `crates/exnative-syntax/src/etf.rs` reproduces
  `term_to_binary` byte for byte on the whole corpus.

Proposed order:

1. Reproduce and compare the parse warnings, as above (done
   2026-12-10).
2. Single files and `config/runtime.exs` (done 2026-12-10): the compiler
   links the parser and names itself to the frontend in `EXN_PARSER`; the
   frontend's `ExNative.Frontend.Parser` (`frontend/parser.exs`) runs
   `exn parsed` (`crates/exnative-cli/src/parsed.rs`) on the source and
   decodes the tree, the error or a refusal, with the warnings, in place of
   calling `Code.string_to_quoted!/2`. It emits the warnings through
   `:elixir.emit_warnings/3`, raises Elixir's exception from our error
   through `:elixir_errors.parse_error/5`, and reports source the parser
   does not handle as unsupported, never parsing it some other way. The
   term comes back in a file: under wine a Windows pipe delivered only its
   first 932 of 3,195 bytes, with exit status 0. A compiler run under an
   emulator, as the Linux arm64 check runs it, is told in `EXN_PARSER`
   which program runs it the same way; the compiler sets `EXN_PARSER` to
   itself only when it is unset. A
   process per parse costs milliseconds; the frontend asks for it, rather
   than the compiler parsing ahead, so that the project scheduler of step 3
   can ask for each file the same way. A frontend run without the compiler,
   as some test harnesses run it, has no `EXN_PARSER` and parses with
   Elixir's parser. A parser change now rebuilds the compiler and every
   check. Before the switch, the parser matched Elixir on all 1,102 of the
   project's own Elixir files (its test fixtures, examples and frontend),
   trees, errors and warnings, in both option sets, so no check changed;
   `tests/parser/frontend-parse.sh` checks the path itself. Since
   2026-12-12 it shows the parser `exn check` uses directly, rather than
   by an input the parser declines, which parity with Elixir leaves none
   of: a spy `elixir` (named in `EXN_ELIXIR`) records the `EXN_PARSER`
   the compiler gives its frontend, the compiler itself, and a spy parser
   records each parse the frontend runs through it. Until
   2026-12-11 one kind of input Elixir accepts was declined with columns:
   a Prepend character (such as U+0600), which joins the next character
   into its grapheme cluster, in a string before a delimiter, an escape or
   an interpolation. Generated cases of each literal and each such
   character (`tests/parser/prepend-cases.lua`) are now part of the
   corpus. They also found that a backslash the Prepend character takes
   into its cluster still escapes what follows, as Elixir unescapes a
   string's text only once it is read (`lexer/scan/text/swallowed.rs`),
   and that an escaped closing delimiter of an uppercase sigil lacked
   Elixir's deprecation warning.
3. Mix projects, with a scheduler of our own around
   `:elixir_compiler.quoted/3` (done 2026-12-10). Where it plugs in, from reading pinned
   Elixir 1.20.5 and its Mix: Mix's Elixir compiler
   (`Mix.Compilers.Elixir`, 1,100 lines of manifests, staleness and
   compile-time dependency tracking) hands its stale files to
   `Kernel.ParallelCompiler.compile_to_path/3`, its only call into the
   scheduler on the build path, for the root project and, in the same VM,
   for every Mix dependency. The scheduler's workers call
   `:elixir_compiler.file/2`, which reads the file, parses it with
   `elixir_config:get(parser_options)` and passes the forms to
   `:elixir_compiler.quoted/3`. So the frontend replaces
   `Kernel.ParallelCompiler` in its own VM, before Mix compiles, with
   delegates to `ExNative.Frontend.ParallelCompiler`, a scheduler of our
   own with the same public functions, whose worker parses with our
   parser (the same options; others are refused) and calls
   `:elixir_compiler.quoted/3`. The scheduler is Elixir's, adapted with
   its notice (`frontend/parallel_compiler*.exs`, listed in
   `tests/notices/adapted.txt`): a faithful port is what makes a byte
   for byte oracle possible. `install/0` fails if Elixir's module has a
   public function the delegates lack. Mix's manifests, incremental builds and
   compile-time dependency tracking stay as they are, and dependencies
   come with the root project at no extra cost; rewriting Mix's Elixir
   compiler instead would have redone all of that.

   The scheduler answers what Elixir's compiler sends while it compiles:
   `{:waiting, ...}` from `Kernel.ErrorHandler` (a worker needs a module
   or struct not yet defined, answered `:found`, `{:loading, pid}`,
   `:not_found` or `:deadlock`), `{:module_available, ...}` (acknowledged,
   releasing the workers waiting for the module, which is loaded first
   when written to disk), `{:file_ok, ...}`, `{:file_error, ...}` and
   `{:file_cancel, ...}`, `{:diagnostic, ...}` (each warning and error the
   compiler reports), `{:async, pid}` and `{:available, kind, on}` (from
   `Kernel.ParallelCompiler.async/1` and `pmap/2`), and the monitors of
   its own workers and loaders. It runs `Module.ParallelChecker`'s group
   pass, calls Mix's callbacks (`each_cycle`, `each_file`,
   `each_module`, `after_compile`, the long compilation and verification
   reports) and writes the beams. When every running worker waits, it
   releases them in Elixir's order (soft deadlocks, then hard, then
   modules nothing defines), so that a module nothing defines becomes the
   error Elixir reports.

   The oracle is direct (`tests/scheduler/oracle.sh`, the
   `projectScheduler` check). Every Mix project among the test fixtures,
   found by its `mix.exs`, the scheduler's own fixtures and the Phoenix
   acceptance application with its fetched dependencies (about 40 Mix and
   rebar3 projects compiled in one VM) are compiled from clean as `mix
   deps.compile` and `mix compile` would, configuration loaded: twice with
   Elixir's scheduler and parser and once with ours. Every beam in
   `_build`, root and dependencies, must agree with Elixir's wherever
   Elixir's two builds agree, with the same status and diagnostics. Three
   fixtures of its own (`tests/scheduler/`) cover struct, macro
   and `Code.ensure_compiled/1` waits, `pmap/2`, warnings from the parser,
   the expander and the group pass, a deadlock and a raise. With Phoenix,
   21 projects compiled to 1201 beams, all but 4 byte for byte the same as
   Elixir's and those 4 the same chunk by chunk.

   Elixir's own builds are not reproducible, and each measure the oracle
   takes answers a difference between two builds with Elixir's scheduler:
   `ERL_COMPILER_OPTIONS=deterministic`, without which the checker chunk
   is written in an order that follows when its atoms were created; a
   first build whose atoms every compared build creates first, in one
   order, since a map orders its atom keys by creation and macros that
   define functions from a map's entries (`Mint.HTTP2.Frame`, in a
   private application) otherwise define them in another order; and in
   `compare.exs`, debug info with the clauses of each definition, the
   pairs of each map literal and the counters of variables in a canonical
   order (`Postgrex.ErrorCode`, a `%Ecto.Query{}` expansion and
   `Ecto.Association.BelongsTo` differ there), and checker types allowed
   to differ in precision (Elixir infers a more precise type for
   `DBConnection.Query.Postgrex.TextQuery.encode/3` when the struct was
   compiled first). The atoms the VM creates as it starts come in an
   order that differs from one start to the next, even with one scheduler
   online, which is why the debug info still needs those forms. A chunk
   on which Elixir's two builds still differ is reported, not compared.
   Controls in each run check that the forms pass clauses and pairs a
   macro produced in another order and fail clauses whose order changes
   what runs, and a parser that drops columns, a scheduler that drops
   warnings and a deadlock report naming the wrong file each fail the
   check. A build that fails is no reference for warnings: Elixir stops
   the other files wherever they are, so which of their warnings it
   reports varies from run to run.

   Mix keeps its other compilers (Erlang sources, the application file,
   protocol consolidation). The scheduler is ours and gives way to our
   expander's own when that lands.

   A Mix project is parsed once, by our parser (2026-12-11).
   `OriginalMacroEvidence.from_project` needs of a file's tree only the
   source positions of its default arguments, lines and columns, which
   the tree parsed with columns alone gives as it does with token
   metadata. The scheduler's worker records them as it parses each file
   (`OriginalMacroEvidence.parsed/2`), while a compile is captured, and
   from_project reads them where it parsed the file again with Elixir's
   parser. Keeping the positions rather than the trees keeps the trees of
   a Phoenix application and its dependencies out of memory. A file no
   parse recorded, as one a cached build did not compile, leaves its
   modules unmeasured, as a cached beam does. The scheduler oracle
   compares the evidence of every module of its projects, Phoenix and its
   dependencies among them, with the evidence from a parse by Elixir's
   parser (`tests/scheduler/macro_evidence.exs`), and
   `tests/parser/frontend-parse.sh` checks that a default's macro call
   counts in the function the default makes and that a file compiled by
   Elixir's `Code.compile_file/1`, which records nothing, is unmeasured.

   The messages are internal to Elixir's compiler, between its expander
   and its scheduler, not between Mix and Elixir: Mix only calls
   `Kernel.ParallelCompiler`. We speak them only while we borrow Elixir's
   expander, and a later Elixir may change them. The scheduler runs only
   with the Elixir pinned beside it, so a change can arrive only with a
   move to a newer Elixir, which reruns the oracle, and the oracle's
   builds run under the idle limit, so that a changed protocol fails the
   checks loudly instead of hanging. The loop does not fail on a message
   it does not know: like Elixir's, it runs in the caller's process, Mix's,
   and leaves other messages in that mailbox (a first version failed on
   them, which an unrelated late reply would have turned into a failed
   build). It is written now against
   pinned Elixir 1.20, and the move to Elixir 1.21 updates it for any
   change to the protocol when that release lands, on a date nobody
   knows (owner decisions 2026-12-10: first to wait for 1.21, then at
   17:34 EST not to wait).

Our parser is then the only parser on the compile path, for single files
and projects alike. A disagreement with Elixir's parser is a parser bug,
which the corpus comparison and `exn parse --compare` find, not a check
run on every user build (owner direction 2026-12-10: be bold in the
steps and precise in the landings). Elixir's behavior is the reference,
not the definition of ExNative's scope: where that scope calls for a
different answer, the departure is made deliberately, recorded with its
reason where it is made, and accounted for by name in the comparison.

Trying the parser on a file needs none of this. `exn parse FILE`
(`crates/exnative-cli/src/parse_command.rs`) prints the parser's tree,
error and warnings; its `--compare` runs the compiler's pinned Elixir, as
the frontend does, with the oracle's options and reports the first
difference, and `tests/parser/exn-parse.sh` checks it, including each
kind of disagreement. It was the parser crate's own `exn-parse` program
until the compiler linked the parser.

## Alias fact table

Every alias names one atom across the whole program, and the program is
closed, so each alias atom can carry one record of facts gathered from every
file:

- where `defmodule` (or `defprotocol` and `defimpl`) defines it;
- where it is used as a module: a remote call target, a struct, a behaviour,
  or the target of `use`, `import`, `require`, or `alias`;
- where it is used as a name: a `name:` option, a `{:via, ...}` or
  `{:global, ...}` tuple, a Registry key, or a child specification `id:`;
- where it appears in `config.exs` or `runtime.exs`, with its key path.

Record facts for the expanded atom: resolve lexical `alias` directives,
`as:`, multi-alias forms, and `__MODULE__` first. Key each fact by source
span. Before our expander exists, the facts join with the current frontend's
expanded nodes by span, which the exchange already carries for every node.

Facts classify atoms and explain diagnostics. They do not by themselves fail a
build. Alias syntax does not prove a module: Phoenix configuration routinely
writes registered names in alias syntax, such as `pubsub_server:
MyApp.PubSub`, and a configuration value can be an alias used only in
comparisons. A build error such as EXN-CONFIG-MODULE needs proof that the value
reaches a use as a module, which the value flow of
[singleton atom types](singleton-atoms.md) provides. A heuristic alone produces
a warning that names the source line.

Provenance stays beside the types, not in them. Two identical atoms must have
equal types so that joins and interning stay simple. The fact table answers
where an atom was written; the type answers which atoms a value can be.

A prototype of the join (December 6, with the parser that landed in 52e3ec5) ran the current frontend on 60 of
our test programs and matched the module of each call and struct node in the
exchange with the parser's fact at the same site: the exchange records a
remote call at the position of its call, as the compiler's tracer does, and
the facts record that site. Of the 951 facts that met a node, 902 named the
same module. The other 49 are rewrites of what was written: 45 of Elixir's
inline rewrites (`Integer.to_string/1` becomes `:erlang.integer_to_binary/1`,
`Map.get/2` becomes `:maps.get/2`; `elixir_rewrite.erl` lists them in a
form a check can read) and 4 calls of `Range.new/3`, which the `..//` macro
expands to and which take the line and column of the `Enum` call around
them, with no end position of their own. Twenty facts met no node (calls inlined or folded
away), and most nodes had no fact: operators, imported calls and the bodies of
macros. The exchange writes call modules without `Elixir.` and struct
modules with it.

The table and the join are now in the parser crate
(`crates/exnative-syntax/src/aliases/table.rs` and `join.rs`), and the
`parserAliasJoin` check runs them on every program under `tests/m2`,
`tests/m5` and `tests/stdlib`. The frontend's output for those programs
is a separate derivation, `parserAliasJoinFrames`, which a parser change
reuses; the join itself takes under a second. On December 8 it joined
336 programs, 4,020 file references (436 distinct files, all parsed) and
98,949 facts with 394,411 call and struct nodes: 34,615 confirmed, 6,237
rewritten, 8 generated at a confirmed site, and no conflict. The other
353,551 nodes have no fact at their site (Erlang modules, imported calls,
operators, access), and 35,174 call and struct facts met no node. The
rewrites are the 161 entries of `elixir_rewrite.erl` in its three forms
(`?inline`, the direct `inner_inline(ex_to_erl, ...)` clauses, and the
arity-changing `?rewrite`), read as written, plus the frontend's one
lowering, nested `Map.update!/3` into `exnative_bif.map_update_path/4`,
which the check names and must see used. A rewrite is matched by the
written module and the Erlang module, function and arity it became, not
by the written function, which the facts do not record. Three Erlang
calls are reached from two modules (`Port` and `Process` both rewrite
into `:erlang.monitor/2` and `:erlang.demonitor/1,2`), so at those sites
the join cannot tell a fact naming one from a fact naming the other. Only a program's own files
give nodes an end position; library files give none, so a node without
one is taken as generated only at a site another node confirms. As a
control, a parser that ignores `alias` directives gets 3,882 conflicts.

The compiler links the parser. Commit `5131709b` switched single files
and runtime configuration to it, `ea18cb0a` switched Mix compilation and
`1766d902` arranged to parse each file once. The optional Mix
compiler passes that AST to Elixir for compilation. Independent builds
need a separate test from parser and expander comparisons. They must
produce an executable from source without access to Elixir or a saved
frontend frame.

## Parser mutations, 2026-12-16

Character seeds 1441 through 1560 and line seeds 681 through 740 each
produced 4,006 mutated files from the tests and Phoenix corpora. All
three option sets matched Elixir across 2,163,240 comparisons, including
the complete error terms in 612,465 rejections. Warnings matched too.
The next seeds are 1561 for characters and 741 for lines.

The regular `parserMutations` check keeps its fixed seeds 1 through 10
for both kinds of mutation. For each seed and option set, the oracle
writes the list of files it rejects. The check passes that list to
`parser-compare --worded` so every rejection must have Elixir's
metadata, message and token. The list changes with the corpus.

## From Rust expansion to a native program, 2026-12-16

The default Linux AMD64 compiler and the GNU package `independent`
compile without an Elixir frontend. In this build `capture` calls `direct::compile`. It parses
once and collects alias facts from that tree before expansion can
turn aliases into atoms. It then translates the Rust expander's
definitions into the analyzer's ordinary function and expression
structures in memory. No saved frame or BEAM debug information is an
input. There is no second attempt with Elixir after an error.

A source alias is a confirmed call only where expansion leaves a call
to the same atom at that site. A call rewritten to an Erlang primitive
can therefore lack confirmation. The report keeps the original role.
It does not infer the eventual use of a configuration value from the
capitalization of an atom. Tracking that flow through branches, arguments
and returns is still work for the semantic type analysis.

The `independentFrontend` check rejects an Elixir or Erlang runtime in
the compiler's dependency closure. It builds and runs the emitted Cargo
packages in isolation, including a call to a function generated by a
macro. The expansion oracle runs separately. The new example brings the
comparison to 898 modules and 157 expected rejections. A comparison of
expanded definitions alone says nothing about how many of them the
independent compiler can translate and run.

The container fixture adds a seventh executable and the 899th expanded
module. It preserves the old map across an update, binds a head and tail,
and compares proper and improper lists and numerically equal values of
different types. Large integer literals use the compile-time evaluator's
decimal conversion. The analyzer receives every float's exact bits.

### Standalone programs and the compiler build

The independent check now builds and runs 15 programs, two of them
actors. The actor cases verify message selection, a timeout with an empty
mailbox, and PID identity across suspension. The Rust frontend expands
the project's device and IO request helper sources for actor output.
The native cases cover guarded recursion, captures, rebinding, nested
closures, handlers, conditionals, comprehensions and bitstrings. The
handler program takes four paths through the same cleanup block.

A runtime dependency check alone missed a build-time use of Elixir to
produce Unicode tables. The compiler now builds seven tables directly
from the Unicode data pinned for the two language releases. The
`unicodeTables` check compares the files byte for byte with the separate
VM-based generator and checks that its dependency graph includes Elixir
and Erlang. The `independentFrontend` check walks the build inputs of
the GNU and musl compiler builds and checks the GNU runtime closure.

### Application builds using direct expansion

The regular Nix builds use the independent compiler for the six basic
programs, values and arithmetic, patterns, tail calls, binary and Unicode
operations, comprehensions, pruning, actors, local processes, supervision
and ETF workers. The checks run pinned Elixir separately to compare
results. The fixture families and individual application roots in
`flake.nix` specify the programs covered by this test.
The compiler dependency check includes the application derivations so
that adding a VM to their build inputs fails even if the resulting
executable is self-contained.

Some tests generate and compile programs inside their own build.
They have no separate program derivation to audit. The dependency
check also walks every `exnative-independent-source-*` test build.
That includes the standalone, project and enumerable runners. A fixture
puts a recorded expansion below a source test to verify rejection.
The pinned reference stays on a separate branch of the build graph.

The defaults wrapper comes from the Rust expander. Its reachability
report has no injected stock definition and no stock attribute macros.
The M1 check requires these fields to be empty and checks the Elixir
frontend's exact provenance for the same wrapper. It compares the rest
of the two graphs for equality. There is no automatic second attempt
on either path. The Linux AMD64 package selected by `nix build` and
`./build` uses the Rust frontend. The earlier frontend remains available
through `nix build .#mix-compiler` and the portable SDKs.

### Expanding the standalone compiler

The independent check compiles and runs the programs in
`tests/m0/independent.sh`, `tests/m0/independent-projects.sh`, and
`tests/m0/independent-enumerable.sh`. To build one group while iterating,
use one of the following commands on Linux AMD64. The full check requires
all three and compares the standalone and cross-project outputs.

```sh
nix build .#legacyPackages.x86_64-linux.independentStandalone
nix build .#legacyPackages.x86_64-linux.independentProjects
nix build .#legacyPackages.x86_64-linux.independentEnumerable
```

The separate expansion comparison covers 917 modules from 557 standalone
programs, the standard library and 20 project inputs. It also checks 160
expected rejections. A matching expansion alone does not establish that
a program compiles to a working executable.

The Rust compiler expands its bundled standard-library sources and
makes their functions available to macros. In the SDK greeting example,
a macro normalizes a string, calculates its SHA-256 digest, and calls
the project's own Base.encode16/2. The executable prints the normalized
string and the digest. Runtime library coverage is a separate task.

Run `exn explain-reachability tests/m0/independent-receivers.ex --native`
with the independent package to see the argument positions used for
module dispatch. See [module arguments](singleton-atoms.md#receiver-arguments-in-the-independent-compiler)
for the scope of the evidence. The independent check also exercises
struct tags, field evaluation order, literal bitstrings in map keys and
contract errors with related source locations.

### Scripts and Mix projects

The independent compiler builds both script forms. A final remote call
can select the entry. A sequence of expressions runs inside a generated
function whose module name depends on the relative file name. The
expansion oracle now records both fixtures.

For a project, the compiler reads or evaluates `project/0`,
follows local path dependencies and parses the selected source directories
in deterministic order. Project preparation resolves forward references
before lowering. A dependency's `main/0` cannot take the root application's
entry.

For `config/runtime.exs` the compiler builds a native initializer. It
evaluates configuration values in source order before writing settings.
The check runs a single binary twice with different environments. Its
greeting and port must follow the launch environment. Its choice of
development and host settings must follow the build environment.
Applications and keys can come from finite choices, including local
variables. A destination the compiler cannot bound stops compilation.
See the runtime configuration examples below for the branch checks.

The independent check rebuilds `tests/project/simple` for two environments,
edits the transitive dependency and moves the root source directory. Its
four runs print 41, 49, 61 and 61, the outputs checked separately by
`tests/project/simple.sh` against Mix. Another test distributes the
definitions from `independent-receivers.ex` across all three applications.
The compiler resolves the two receiver arguments in the root application
and preserves the identical atom passed as ordinary data.

### Linking and atoms

The independent compiler expands the application's sources before
selecting runtime definitions. A project declaration shadows the library
module, including when the project declaration exports nothing. An
adapter may need a helper written in Elixir. A helper may itself call
the library or request another adapter. The linker follows both kinds of
requests until no work remains, compiling each selected helper once.
The application alias report excludes the private implementation calls.

Two different questions come up when lowering atoms.

* Could this name resolve to a module? Source definitions and library
  declarations answer that question for undefined-function diagnostics.
  A literal atom or an unconfirmed alias occurrence does not declare a
  module. The direct compiler does not enumerate an installed VM's code
  path. In particular, names supplied only by an external OTP installation
  may still produce different missing-function diagnostics.
* Does the atom already exist? Definition names and literal atoms in
  patterns and bodies count even if the function is never called.
  Collect these before pruning. Do not intern the contents of strings
  or the spelling of local variables.

The distinction is observable. In the `stdlibNative` check,
`ListAtomStaticSeeds.main/0` looks up a module name, an unused export,
an atom in that export's body, a pattern atom and an atom in a nested
pair. The same source also checks creating an atom at runtime and
looking it up from another actor. The reference and native executables
run separately. An `exn check` success alone does not exercise these
lookups.

### Standard library and prerequisite programs

The 61 entries in the standard-library comparison now build with the
Rust frontend. The reference programs still run separately under pinned
Elixir. The stock MapPath build is a negative control for the provenance
check. It must fail that check even when its output matches.

The named prerequisite applications cover 162 native and 25 actor entry
points. All 187 passed an independent source check. This measures whether
the compiler accepts the source. It cannot verify a program's output,
errors or side effects. Separate executable checks exercise the calendar,
filesystem, string, binary and device implementations. The input audit in
`independentFrontend` checks the derivations for the application builds.

For example, checking permissions can change a symbolic link's access
time. The file metadata comparison gives each call a separate link and
reads its timestamp just before running each program. The test verifies
the time in the API's units and time zone, then compares all remaining
fields between the reference and native programs. It checks UTC and a
zone with daylight saving time.

### Linux AMD64 compiler and project resources

The default package and the archive installed by `./build` use the musl
compiler with direct expansion. Its regular expression validator links
PCRE2 10.50. An isolated exporter retains the runtime's PCRE2 10.47
serialization. The build input audit covers the labeled musl compiler,
the two GNU compiler builds and 63 checked-in entry points under
`tests/upstream`. The separate `upstream` check runs the behavioral
comparisons.

The Rust project loader reads `application/0` options, including
`env`, `mod`, `extra_applications` and `included_applications`. It builds
the module list from expanded definitions. Dependencies may declare a
resource without providing source files. Applications included in a
parent are loaded with it. Starting the parent starts its required
dependencies first. Project configuration persists across reloads.
The Logger resource describes the public modules in the pinned version.
Only supported operations have native implementations.

Run the focused comparison with

```sh
nix build .#legacyPackages.x86_64-linux.applicationComparison
```

Two derivations run `tests/m0/independent-applications.sh`. The Rust
build has no Mix, Elixir or Erlang on its search path. The other build
uses pinned Mix and Elixir. On 2026-12-17 the comparison checked 42
application outputs and 10 outputs from failing Erlang calls.

- Dependency startup and application metadata
- Native and actor configuration after unload and reload
- Native and actor source frames for caught errors, throws and exits
- Concurrent startup and rollback
- Logger metadata and project overrides
- Two Logger start and stop cycles with the default handler disabled
- Two routing choices at startup, each in native and actor mode
- Six mixed Elixir and Erlang entry points on both targets

The application tests use `EXN_ALLOW_MISSING_ELSE=1` for existing
Elixir projects with implicit fallbacks. Ordinary compilation retains the
explicit fallback requirement.

### Test programs from upstream source

The Rust extractor builds 13 more programs from pinned upstream tests.
It parses the selection, original test modules and documentation with
the Rust parser. The input also includes the assertion macros in
`tests/upstream/assertions.ex`. It never runs ExUnit or reads the
reference extractor, its generated programs or its case lists. The
independent build uses the original test expressions, including process
dictionary reads and the module attributes used by Map tests.

Run the focused comparison with

```sh
nix build .#legacyPackages.x86_64-linux.upstreamDirectComparison
```

The separate reference derivation runs the pinned ExUnit suites. The
comparison checks the entire set of suite names and the sequence of
case names printed by each native program. Any failed assertion stops
the program. The 479 selected cases include 101 for Keyword, 74 for
Integer, 67 for Map, 57 for Inspect and 41 for comprehensions. The
remaining 139 cover Bitwise, Range, Regex, List, String, Kernel, sigils
and with. The parser comparison also covers both sets of generated
sources. The ordinary `upstream` check requires the comparison.

### Additional parser checks

On 2026-12-16 character seeds 1561 through 1580 and line seeds 741
through 750 each produced 4,122 mutated files. The three parser modes
matched pinned Elixir on 370,980 inputs, including the complete terms
for all 105,588 errors. Warning lists agreed in all three modes.

### Erlang dependencies in local projects

The Rust reader in `crates/exnative-syntax/src/erlang.rs` loads `.erl`
files from `src/` in the root project and its local dependencies. It
checks exported definitions, local calls, records and module identity
before reachability analysis. It supplies quoted terms directly to the
Rust expander. An Erlang match on a previously bound name tests its
value. An Erlang `if` that runs out of guard clauses raises `:if_clause`.
The explicit fallback rule applies to Elixir source.

`applicationComparison` runs six entries from `tests/project/erlangdep`
on each target. They cover the Erlang helper, module dispatch, process
dictionary state, exception handling, an Elixir macro and library calls.
`tests/m0/independent-erlang.sh` also compares ten failures. Both targets
must exit with status 1 and empty standard output. The error report
before stack frames must agree with pinned Mix, including the arguments
to `:erl_helper.classify/1`. A separate check of the two independent
builds on 2026-12-16 found 1,351 input derivations and no Elixir,
Erlang, reference frontend, recorded expansions or oracle derivations.

Erlang macros expand in source order before parsing. Definitions may
overload a name by arity. A replacement uses the definitions visible
at the invocation and preserves the caller’s module and line number.
The tests exercise unparenthesized arguments, nested calls, definitions
in conditional branches, `-undef` and guarded record headers.

The project reader resolves literal `.hrl` paths from the including
file, application root or include directory. It resolves `-include_lib`
from the selected local application graph. It rejects links, paths
outside the application, unknown applications and excessive nesting.
The reader supports `-ifdef` and `-ifndef`, plus `-if` and `-elif` with
literal booleans and comparisons of unsigned decimal integers.
`?OTP_RELEASE` uses the target OTP major version. Unsupported guard
expressions stop compilation. A skipped branch never evaluates a test
or loads a header.

Adjacent string literals form a single character list. Ordinary
strings decode common escapes. Multiline strings preserve backslashes
and strip the closing delimiter’s indentation. A comparison checks
the character values and the physical line following the string.

### Erlang function and process fixtures

Run the independent source comparison with

```sh
nix build .#legacyPackages.x86_64-linux.erlangSourceComparison
```

Both builds consume `translation_basics.erl` and `translation_effects.erl`
from `tests/erlang`. The Rust build uses no translated Core Erlang,
compiled modules or recorded results. The other build runs pinned Mix.
The comparison includes all five exports from the first file and all 18
of 18 from the second.

- Both targets execute the record fold, captured guards, pins, multiple
  bindings shared by case branches and a noncapturing recursive fun.
- The fixtures compare complete maps by equality and exercise bitstring
  patterns, binary generators, nested list generators and dynamic apply.
- A caught throw returns the value. A caught exit returns an exit tuple.
  A caught error retains the stack in its reason. Native programs and
  actors build these source frames. The application comparison also
  checks the module, function, arity, file type and line of the top frame.
- Actor examples exercise sends, selective receive, an after-only wait
  and a mailbox drain.

The echo worker receives a pair and sends the caller a pair containing
a tagged reply. The shared mailbox can then include that reply in
the next analysis pass. An unfiltered receive that projects a field
containing its previous union inside a shared tuple gets a recursive
name. Only the boundary between passes can change its body. The
original union remains available to unrelated expressions. The actor
comparison checks integer, atom and nested tuple payloads. Direct
inspection of the heterogeneous map from `map_ops/2` remains unsupported.

The `rethrow/1` fixture checks normal return, throw, exit and error. The
Rust reader binds the stack variable in the catch clause. Analysis follows
the binding and the caught class within the handler. For `erlang:raise/3`
with the current trace, the generated program evaluates the new reason
and replaces the cause on the original source failure. A second fixture
checks that all three classes report `bindings:fail/1` after the reason
changes in a wrapper. Both targets reject an invented stack or a binding
from an enclosing catch. Arbitrary user-supplied stacks remain unsupported.

### Evaluating project callbacks

For the supported `use Mix.Project` form, the project graph handles
registration. The compiler reads literal options directly. When the
options require computation it expands the project module in Rust and
runs `project/0` and the optional `application/0` in an isolated Rust
evaluator. It supports private helpers, ordinary module attributes and
the build queries `Mix.env()` and `Mix.target()`. Custom attribute names
can supply project settings, paths, dependency options and application
options. Only single-value assignments qualify. Compiler directives,
hooks and other reserved attributes remain excluded. Both paths validate
the same set of options.
Unknown hooks, unsupported expressions and unknown options stop the
build. This mechanism does not run arbitrary Mix plugins.

The project test changes the source directory through a private helper.
With user-defined attributes in the manifest, the independent program
printed 61 in development and 74 in test. Separate pinned Mix builds
produced the same results.
The separate application comparison asks Mix for the defaults, version
and dependency result of the same project in development and test.
The Rust builds run without a VM or a recorded answer. The root manifest
and build-time configuration follow the same explicit alternative rule
as application source. Dependencies are exempt.

Local path dependencies accept a single atom or a list for each of
`only:` and `targets:`. Both filters must match the parent project.
The compiler validates the options before it opens any child manifest.
Children inherit the target and evaluate their callbacks in `:prod`
unless the dependency specifies `env:`. The same rules apply recursively.

The application comparison checks the dependency list and callback
values in development and test on the host and in test on a second
target. All six native and actor outputs matched a separate Mix run.
A missing nested dependency exercises selection before file access.

A selected local dependency with `runtime: false` still supplies its
modules, application identity and defaults. It does not become a startup
prerequisite through that edge. The root selects its own optional
dependencies. A transitive optional edge does not select a project on
its own. Its name remains in the declaring application’s resource even
when absent. Startup uses the selected projects after the entire graph
has been read, including siblings declared later.

Six native and actor comparisons check these settings and application
resources. Three additional actor runs compare the order returned by
`Application.ensure_all_started/1`. On the test host an optional
dependency selected later by the root starts before its dependent.
On the other target it stays out of the startup order.

The compiler checks `elixir:` against its target language version with
the Version implementation from the ExNative standard library, expanded
and evaluated in Rust. Project code cannot replace that implementation.
Invalid requirements fail the build. An incompatible root requirement
fails, while an incompatible dependency emits a warning that
`--warnings-as-errors` can promote to an error. The requirement parser
can report deprecated operators without giving project callbacks IO
access.

A separate comparison with Mix 1.20.5 agreed on all nine root checks,
including compound ranges, invalid syntax and both forms of the
pessimistic operator. The application comparison also exercises a
requirement computed with `Version.match?/2`.

### Configuration values and their source locations

The root manifest can select its build file with a relative
`config_path:`, including one returned by a helper. The compiler looks
for `runtime.exs` beside that file. Only the exact default spelling
`config/config.exs` may be absent. Pinned Mix and the Rust compiler
agreed on an omitted path, the default string, a relative path with
a leading `./` and a custom path. The latter two failed when missing.
The native and actor comparison places different values at the default
paths and checks that the selected files determine both settings.
Source reports and fallback diagnostics use the selected file paths.

The Rust compiler evaluates local bindings in source order and merges
nested keyword settings across calls to Config. A later write to one
field can leave a sibling in place. Maps replace the prior value.
For a module selected through a configuration read, the reachability
report identifies the assignment that supplied it. In the selector
tests, a handler, its superseded value and a label can all have the
same atom. Only the surviving handler is marked as a receiver.

`import_config` evaluates the path with the current file’s bindings,
environment and target. The compiler resolves the path relative to the
importing file and requires it to stay inside the project. Each imported
file has its own lexical scope. Settings merge at the call site, so an
assignment after the import can replace one made inside it. The loader
checks every file for explicit fallbacks and rejects repeated imports,
including cycles. It uses an explicit stack. A chain of 1,000 imports
reached the last file’s module reference and a back edge to the root
produced a diagnostic.

The application comparison selects the environment file and then a
target file in the parent directory. Six native and actor runs matched
pinned Mix. A separate source check uses the same module at the same
line and column in two files and checks which file supplied the handler
before and after an overriding write. These imports are for build-time
configuration only.

A build-time `if` or `unless` can select configuration statements and
imports. The evaluator suspends the current branch across a file import.
When the branch ends, its local bindings go out of scope and its writes
remain. The compiler records source locations as statements run, using
the evaluated application and key to identify each destination. Three
profiles select different sites for the same receiver atom. The tests
verify which file and line supplied it, including an override after an
import. The calculated project matched pinned Mix on all six native and
actor entry runs and three application startups.

The same loader handles `case` and `cond`. Case heads use the evaluator's
pattern matcher and guards. A pin reads the outer value. A variable
introduced by the pattern stays inside its clause. The source check
shadows a handler with an equal atom, then verifies that only the
selected receiver has the module role, even across an import. The Mix
comparison exercises a guarded clause, a fallback binding and a default
clause, plus a separate `cond` with a different result for each profile.

The application comparison runs Mix and the independent compiler in
separate derivations. Both native and actor programs read nested
compile-time settings with atom and binary keys. The examples distinguish
an explicit nil from a missing path. They also compare the environment
and target seen in config.exs and runtime.exs for development and test
on the host, and for test with a different target. A separate launcher
changes MIX_ENV, MIX_TARGET and a value read by System.get_env between
runs of one executable. Only the last value should change.

### Callback capture and inspection

A successful `:erlang.function_exported/3` branch can capture a function
on the checked receiver with `:erlang.make_fun/3`. The name, arity and
binding must agree. The standalone test selects two different modules
at runtime and takes the fallback when a third module is absent. It also
checks that changing each of those three inputs independently fails.

Local function inspection prints `#Function<arity>`, including inside
lists and tuples. This native description omits VM identifiers and
captured values. Remote captures retain their module and function names.

A `%Stream{}` prints as in Elixir, with its first source and one function for
each stage: `#Stream<[enum: [1, 2], funs: [#Function<1>]]>`. Streams that are
functions in Elixir, such as those of `Stream.iterate/2`, print as
`#Function<2>`. A stream of `Stream.chunk_every/2` and the other `chunk`
functions cannot be printed yet, because its value does not keep the source.

### Forwarding application names and keys

The Rust frontend marks parameters that supply an application name or
a key to an environment read. The compiler tracks finite choices at
each call. If one variable supplies both arguments, only the matching
pairs are possible. Reordering the arguments in an intermediate helper
preserves that relationship. Two independently selected variables with
the same choices can also reach the other pairs.

The project check uses two applications and two keys. The matching
pairs return working modules. The other two cells contain names of
missing modules. A separate call reads one of those names as data.
The shared-variable program prints the expected results for both
selections. The independent-variable control fails with
`EXN-CONFIG-MODULE`. The application comparison checks reads through
helpers in native and actor programs, including evaluation of an eager
default for a key that exists.

### Checked calls and analysis work

A true branch of `function_exported?/3` or `:erlang.function_exported/3`
can call the checked function on the same receiver. The check applies to
that variable, name and arity for the duration of the branch. The test
runs both providers and a missing module. Only the two successful calls
evaluate the argument. Five negative cases change the receiver, function
or arity, call from the fallback or call after the case.

The export check and ordinary case handling share one lowered subject.
The nested-case regression test counts visits on the compiler thread.
Before the fix, six cases nested in subject position caused 63 visits.
The corrected analysis makes six in one pass.

### Auditing generated applications, 2026-12-17

Ordinary Nix application targets select the Rust compiler by default.
This includes the Windows ARM64 guest that the Wine check runs. Only
the two stock map expansion controls explicitly select the comparison
compiler. The controls exercise the same detector in both build profiles.

The declared checks collect every reachable `exnative-generated-*.drv`.
[The input audit](../../nix/generated-inputs.sh) requires each of the
two exact control derivations to reach the compiled Elixir frontend.
It then follows every other generator's build inputs. A reference
compiler, VM, parser oracle, expansion recording or evaluator recording
in that graph fails the check. The original Erlang differential exposed
both Elixir and Erlang through the generation of its input expressions.
After separating those [source inputs](erlang-native-coverage.md), all
1,624 other generators passed. Changing the application default retained
the same 1,626 generator derivations.

The audit covers Nix application generators. Scripts that drive the
compiler directly need their own isolated builds and output comparisons.
The independent frontend check includes those Rust builds as separate
roots, keeping the reference executions outside the audited graph.

### Project compilation and reference execution

With the external tool path disabled, the Rust compiler emitted all 226
project source entries, 50 native and 176 actor, using the default branch
policy. Each report had empty original function and macro maps and no
unmeasured macro functions. The separate `projectSourceComparison` check
compares standard output and error streams with pinned Elixir. The
guard, override and super examples
run as native and actor programs. The GenServer example compares child specifications and
callbacks on both targets. The actor checks run with one, two and four workers.
They include GenServer startup, initialization timeouts, continuations, deferred replies, stop
behavior, reply layouts, generated callback errors, unexpected message
reports and mixed Erlang and Elixir clients. A separate
Erlang source check starts a server from a project module written in
Erlang. [Protocol coverage](otp-behaviours.md#local-gen_server-clients-and-callbacks)

Static module use can originate in a raw atom passed to a helper or
export query. Such a receiver selects the appropriate library module.
An equal atom in the payload remains data. The standalone receiver
fixture and its three-application split exercise the same source,
including both map equality results. The dependency split must preserve
the receiver role across calls.

The expander records when `defexception` provides the default constructor
outside the quoted payload. Rust can then lower known, distinct keyword
fields as a struct while preserving their evaluation order. A source
override of `exception/1` still receives the call. The project checks
cover a default message, a custom message, rescue, monitor delivery and
an unknown exception tag that must remain a compile error.

### Generated parser inputs

A quoted heredoc gives the parser comparison the literal source. Other
scripts vary the input between calls, for example by changing a capture
arity or a configuration selector. Their Rust-only builds save the
actual input bytes under a content hash in a second Nix output.
`parserScriptCorpus` consumes those files alongside the literal
heredocs. Each `# parser corpus: captured NAME` requires a nonempty
group. A missing group or a write with no declared coverage still fails
the check. The initial comparison included 44 distinct variants from
20 writes, in addition to 160 heredocs. All three parser modes agreed
with pinned Elixir on those 204 inputs, including seven syntax errors.

The supervisor variants now come from one derivation shared by the
actor checks and parser corpus. This keeps parser checks independent
of project compilation. The directory tests also save each appended
module, both configuration writes and the final configuration file.
The parser matched pinned Elixir on 315 files in each mode. Seven
inputs produced syntax errors at the same line and column.

### Linux SDK build inputs

All 85 project checks passed in the default and preferSafe profiles.
The two Linux SDKs now use the same Rust frontend as the development
compiler. Each links the pinned PCRE2 10.50 validator and the isolated
runtime serializer for its own architecture. The version 1 manifest
omits the three VM paths. The Rust frontend can still read older
version 1 manifests.

The original SDK derivation graphs contained Elixir 1.20.5 and Erlang
28.5.0.8 on both architectures. Neither compiler or VM appears in the
new graphs. The independent frontend check traverses both packages,
their compilers and the portable fixture. Building each package also
checks the installed tree for VM directories and BEAM files. The
portable float overflow comparison gets its reference Elixir executable
separately from the SDK.

### Portable compiler checks

The relocated Linux AMD64 and emulated ARM64 SDKs each built and ran
native and actor applications in an isolated filesystem. Both portable
profiles retained all 29 commands. The eleven compiler invocations in
the default profile used 165,533,016,187 retired instructions in total,
down from 336,602,539,898 on the same machine. Ten of those commands
previously started a VM. The manifest error check exits before compilation.

The WASI source application build compares the guest's reachability
report and entire emitted Cargo package with the independent host compiler.
Neither build uses an EXNF frame. The separate comparison with Elixir
also tests explicit frame input. A legacy frame has no alias metadata,
so its report retains the legacy fields. The direct source path must
preserve the filename and position of a syntax error through lowering.

The WASI compiler links two static regex libraries. The validator comes
from the 10.50 fork. For exported patterns the runtime serializer uses
10.47. The WASI build prefixes the runtime's defined PCRE2 symbols before
compiling the export wrapper and rejects any that remain unprefixed.

### Actor frame names and locations

An invalid timeout in a direct receive can report a non-tail call in
the message arm. For literal atom arms with a single such call to
`IO.puts/1`, the Rust frontend keeps the call location. A tail call
alone retains the definition location. The process tests compare both
variants, the wrapped receiver and the multiple-arm case with Elixir.

The frame names for a directly constructed tuple of three closures end
in 2, 1, 0. Binding the closures first in a block gives them names in
binding order. The compiler records the stack names separately so the
order of effects and captures stays the same. The actor tests check
names, captured values and source locations, including closures on the
same line. They also distinguish two equal-arity `with` helpers at the
same macro call site.

The two ambiguous helper reports and two invalid timeout reports now
include full stack frames. Their instruction baselines use the medians
of seven runs per profile. The comparison covers all eleven frame cases
with one, two and four workers, with both compiler preferences.

The preference and runtime code checks use the same standalone compiler
as the ordinary applications. The dependency audit includes those two
checks. Calendar checks also invoke the standalone compiler. The tail
call test uses the generated programs and the Elixir reference directly.

### CLI comparison commands

The bit segment, pruning, process, supervision, networking, ETF and
snippet checks use the standalone compiler. The separate Elixir
commands still supply expected results. Both profiles retain 1,658
measured commands in the same order. Twelve compiler calls no longer
report VM reductions. On the same Linux AMD64 host the default build
used 31,701,900,438 retired instructions for these calls, down from
62,124,269,736. Only the twelve command baselines and their former
reduction rows changed. The work limits and backstops are unchanged.

A projected Enumerable delegation with a protected reducer introduces
callbacks for the source and cleanup. Resolve those callbacks while the
original function still owns them. The regression lowers a second module
and checks both stack names on the bridge, which used to leave the next
module with indexes into an empty vector.

### Interpolated atom word sigils

The Rust frontend recognizes the expanded map of the unary
binary_to_atom capture over String.split/1. It keeps the input to
the split as one expression for the backend's finite-domain analysis.
The original expression still runs with its bindings and effects.
Unrestricted command-line input fails with EXN-TYPE-UNRESOLVED.
The string and charlist forms do not require a finite atom domain.

### Diagnostics from source

The expander keeps an undefined function's identifier width along with
its line and column. The CLI highlights the call even inside an
unreachable function. A macro that raises a RuntimeError with a binary
message supplies its exception class, message and invocation location.
The evaluator handles the error_info option that Kernel.raise/1 passes
to erlang.error/3. It reports binary IO.write/1 and IO.puts/1 output
from module code in evaluation order as EXN-FRONTEND-OUTPUT. This
informational diagnostic leaves stdout available for command results
and does not increase the count for --warnings-as-errors.

The independent compiler follows direct calls within a module from
an arithmetic operation back to its callers. Public and private
helpers can reorder the operands. Only a literal passed to a parameter
that reaches the operation can trigger this warning. The analyzer
can also report a separate warning at the operation itself.

An independent check against pinned Elixir 1.20.5 inspected the ExCk
signatures of four exported functions. A two-argument division helper
requires two integers. Forwarding the second parameter to that helper
requires an integer there. Swapping the arguments one call earlier
moves the requirement to the first parameter. The one-argument
overload accepts any term. Both compilers warned at the same call
and accepted the corrected program. The Rust compiler derives these
requirements from source without loading ExCk.

The reachability command has the source occurrence table in addition
to the emitted program graph. The CLI checks validate the table and
require exact agreement for every field in the graph. The pinned
compiler's default argument wrapper and attribute expansion counts
are checked in a separate reference. The watchdog test deliberately
uses a compiler that starts an external frontend so it can inspect the
parent and child processes together.

The arithmetic, value, case, comprehension and C interface tests keep
1,639 measured commands. Their 64 compiler calls took 172,923,225,542
retired instructions in the default profile, down from 329,216,615,495.
The basic CLI tests use the static Linux compiler so short invocations
remain comparable. Both compiler profiles keep all 79 CLI commands.
The static independent binary has 9,659 dynamic relocations on Linux
AMD64, up from 5,167. Across 25 short commands such as help and
configuration lookup, startup adds 62,976 to 66,222 retired instructions
in the two profiles. Each command keeps the same relative work limits.

### Choosing the destination in runtime.exs

Both forms of `config` accept an application selected from a finite set
of atoms. The three-argument form can select its key independently.
The loader evaluates the application, key and values once in source
order, then applies only the selected writes. If one variable supplies
both application and key, each possible destination has equal names.
A write to a different pair cannot turn an ordinary atom into a module
reference. The compiler rejects destinations it cannot bound.

The independent project check runs one executable with two application
choices and two keys. A missing module at any possible receiver fails
compilation, even if the compiler's environment selects a different
application. A second executable checks the shared variable and a
keyword write with observable output. The six runs matched the output of
Elixir 1.20.5 with the two files read and merged by `Config.Reader`.

### Branches in runtime configuration

A startup branch selected by `config_env()` or `config_target()` still
has its own lexical scope. The generated loader returns its settings
through one case clause, so local rebindings and alias directives cannot
change later statements. Build and startup configuration both use the
source alias table for the module named at each position. The regression
covers grouped aliases and an alias rebound inside a selected branch.
Both native and actor executables matched pinned `Config.Reader` and
reported the outer handler as the receiver and the inner value as data.

A `case` or `cond` can choose an application, a key or a module. It can
also contain a sequence of configuration statements. At startup the
loader evaluates the subject once, runs the selected body in source
order and merges only the settings it wrote. Each arm returns its
writes in the same key order. An omitted setting preserves its previous
value, even if another arm would assign a module there.

The compiler combines the possible module names from the result of
each arm. It tracks local assignments up to the final expression and
discards those bindings on leaving the arm. A pattern variable hides
an outer variable of the same name. A guarded pattern cannot use the
outer binding to prove that an arbitrary input names a compiled module.
When the subject constructs a tuple, proper list or map with literal
atom keys, nested bindings can carry the alias site from the matching
value. Both sides of an assignment pattern see the same subject. The
compiler treats computed map keys conservatively because they can
replace an earlier field. A native and an actor program verify both
startup choices and the binding after the case against Config.Reader.

Four native programs run with three startup inputs each. Their output
matched separate runs using Elixir 1.20.5 and `Config.Reader`. The tests
check the source sites of possible receivers and reject both a missing
receiver in a different arm and a pattern with an unknown module name.

### Windows AMD64 source compiler and SDK

The Windows compiler uses the Rust frontend. It embeds the library
sources and links the validator from the pinned PCRE2 10.50 fork.
The compiler's serializer uses PCRE2 10.47 with prefixed symbols so
the validator and serializer cannot resolve to each other. Generated
applications link the ordinary 10.47 archive. The SDK also ships the
Ryu archive and its license texts and provenance.

The old compiler alone failed the Unicode macro check under Wine with
`EXN-INVOCATION` because it searched for an external frontend. The new
compiler checked and emitted the macro with only the moved executable.
The SDK ran the native fixture in debug and release modes and exercised
actor startup, worker selection, shared TCP and passive UDP. A separate
Windows OTP fixture supplied the reference outputs. The native program
also matched when the SDK used the independently built GNU linker and
import tool.

The independent frontend check walks the compiler, SDK and SDK program
test derivations. Package checks reject VM directories and BEAM files.
The extracted toolchain manifest has no frontend, Elixir or Erlang path.
This evidence is from Wine. The archived native Windows results in the
platform guide describe earlier releases.

### macOS ARM64 source compiler and SDK

The macOS compiler reads source with the embedded Rust frontend.
The SDK and development toolchain omit the VM, the Elixir installation
and external frontend sources. The runtime serializer and pinned
validator use separate PCRE2 symbols. The isolation check accounts for
the leading underscore in Mach-O symbols before comparing their names.

On Apple ARM64 hardware the compiler and native probe passed ad hoc
signature checks. The relocated SDK expanded and ran the Unicode macro,
passed the argument and runtime tests, and built the UDP actor application
with the development linker. With a kernel send limit of 9,216 bytes a
9,217-byte send returned `{:error, :emsgsize}`. The following send reached
its receiver. A separate macOS reference run using pinned
Elixir and OTP produced identical output.

The SDK check compares its compiler notice directory with the generated
notice set. The independent build check covers the macOS SDK, compiler,
development toolchain and both native SDK tests. The final comparison
depends on the reference runtime separately.

### Supervisor child callback roles

The direct compiler joins the first item of a child pair to its source
alias at the call or assignment. A forwarding parameter has the module
role only where the callback uses it. The same atom in the argument and
ID remains data. Reading the second element of a saved pair preserves
effects from its original binding. Before this change the saved pair
passed checking and raised FunctionClauseError at runtime. The bound
child fixture matches pinned Elixir in native and actor programs,
including a single print while constructing the pair and the original
value after the call.

### Supervisor initialization flags

Supervisor.init/2 and DynamicSupervisor.init/1 can build the callback
return value in both executable profiles. Checked ordinary and dynamic
defaults, custom restart limits, automatic shutdown, additional arguments,
first matching strategy and the missing strategy exception. A module using
Supervisor can return a map child unchanged. Calling DynamicSupervisor.init
requires no actor. DynamicSupervisor.start_link remains a process operation.
These checks cover callback output. Starting a module-based supervision
tree still requires a separate integration check.

Static child modules in Supervisor.init/2 are captured as public
child_spec/1 functions paired with their original inputs. All input
effects and option expressions precede invocation. A nil strategy raises
before any child callback. Mixed map and module children keep their list
positions. Both tests match in native and actor programs. Arbitrary
runtime lists of module names still need a dispatch table.

### Alias coverage through the relative timer comparison

The parserAliases check matched all 993 test files against the pinned
compiler. It resolved all 20,222 traced references without assuming
anything about aliases introduced by use. It confirmed 18,366 call
and struct sites and 1,635 definitions.

The separate Phoenix comparison matched 732 of 753 files. Of 19,637
traced references, 19,636 resolved, including 5,440 that assumed use
introduced no alias. One reference depended on an alias introduced
by use. Those results leave 21 files to reconcile.

### Recursive catch payloads

A call under its own handler can return for the first time through
that handler. During lowering, use the last complete pass for a call
whose body is still being analyzed. Track each specialization by its
source function, arguments and module information. Recheck provisional
return types after completing the body. A pass that still needs a
provisional value cannot supply the final program.

Each protected expression shares one traversal across its handlers.
An exhaustive catch handles its own class of transfers inside the
protected body. Its handler can raise or throw again. Guards can leave
values for an outer handler. When a rethrow encloses the previous
payload in a tuple or list, a named union represents that recursion.
Error dispatch still needs the original concrete variants to unpack
the runtime error.

The recursive-catch fixture compares direct calls and a three-function
cycle with pinned Elixir. The cycle returns normally as well as through
a handler, with atom, integer and tuple arguments. Nested handlers cover
a guarded throw, a re-raised error and an unreachable function that must
stay out of both reachability reports. The Unicode walk compares the
handler around each grapheme call with one enclosing the recursive
step too. The 93 original specializations remain. Two more handle the joint input layouts. All 38 lines of the original output are preserved. Both
fixtures matched on native and actor targets, including actor runs
with one, two and four workers.

The two supervisor comparisons added after the 204-entry check cover
multiple returned child specifications, rollback, and the distinction
between a startup argument layout and a child ID.

### Mixed rescue bindings

The mixed-rescue comparison raises an explicit exception struct and
a native error in the same function. For six classes the struct carries
an atom and the native reason carries an integer. The handler inspects
the term and the message for each. Six more classes exercise custom
and native messages, including the error from an invalid regex.

All 24 results matched pinned Elixir on the native target and on the
actor target with one, two and four workers. Separate uncaught probes
matched the exit status and message before the stack trace for an
explicit RuntimeError and a MatchError with an atom term.

The alias check with this fixture matched all 1,003 test files. It
resolved 20,456 references without assumptions about use, confirmed
18,521 call and struct sites and confirmed 1,664 definitions.

The boolean-rescue fixture checks BadBooleanError and CondClauseError.
The named rescue sees the exception fields and message. A raw catch
still sees either the explicit struct or the Erlang reason. The custom
operators include nil and an atom containing a quote. Both targets
matched the separate Elixir run with all worker counts. Uncaught
structs also matched the reference exit status and message before
the stack trace. The alias check resolved all 20,472 references in
1,004 files with no assumptions about use.

### Selecting exception reasons at runtime

The rescue-order comparison puts ErlangError before named exceptions
and also reverses the order for BadMapError. A raw Erlang reason
selects the first eligible clause. An explicit exception struct keeps
its class even when its fields would match a normalized error.
The selected-exception comparison mixes two exception structs with a
tuple, an atom and an integer from one call. The trace verifies a single
evaluation per rescue or catch. A map with an unknown exception module
in one branch must still fail compilation. Both programs matched pinned
Elixir on the native target and on actors with one, two and four workers.
The alias comparison matched all 1,006 test files with 20,512 resolved
references, 18,552 confirmed call and struct sites, 1,667 confirmed
definitions and no assumptions about use.

### Binding a raw Erlang failure in rescue

The bound-erlang comparison checks which normalized struct reaches
an ErlangError handler. Raw and explicit failures of the same class
can select different clauses. A helper returning either a tuple or
an exception shows that a missing field raises KeyError on the path
that actually reads it. The ordinary missing-field diagnostic still
rejects the NativeRecord control on both targets.

All 18 output lines matched pinned Elixir with the native executable
and actors using one, two and four workers. The reference compiler
warns about reading term in an ErlangError clause. At runtime the raw
badmatch in that example binds MatchError, which has that field.
The alias comparison resolved all 20,552 references in 1,008 files
without assumptions about use, including 18,574 confirmed call and
struct sites and 1,672 confirmed definitions.

### Undefined function rescue bindings

The mixed-undefined comparison passes an explicit UndefinedFunctionError
and two native failures to the same rescue binding. The missing call
uses the atom :Example while the module Example exports echo/1. A raw
:undef identifies the enclosing function. Explicit structs retain their
original fields, including a custom message. The default message also
covers a missing function or arity, an undefined import, a private export
and a quoted function name. The eight results matched pinned Elixir on
native and actor targets with one, two and four actor workers. The alias
comparison resolved 20,568 references in 1,010 files without assuming
anything about aliases introduced by use.

An unregistered external call such as :missing_example.echo(1) still
gets EXN-CALL. A missing native adapter for a real function must remain
a diagnostic. Handling more missing calls requires separating those
cases. Uncaught exception blame remains separate from rescue.

### Protocol errors in resource consumers

A resource returning an invalid atom as its next batch previously
raised FunctionClauseError during Enum.to_list/1. The Enumerable code
now runs the finalizer on the successor state and reports the same
Protocol.UndefinedError as the specialized Enum.take/2 path. The
specialized path reconstructs the exception struct for catch as well
as rescue. An earlier ErlangError clause cannot intercept it.

The mixed-protocol comparison checks both paths, all four Enumerable
callbacks and an explicit struct with a nonempty description. The
seven pairs of observations and the cleanup events match pinned
Elixir on native and actor targets with one, two and four workers.
The built-in message supports scalar values. Custom Inspect callbacks,
consolidated protocol inventories and multiline pretty printing still
need separate coverage.

### Source protocols

The Rust expander reads plain callback heads and a literal
`@fallback_to_any` from `defprotocol`. It builds guarded functions
for the implementations in the compilation, including target lists
and an implementation nested in a struct module. A map with an atom
struct tag uses that tag before the Map implementation. Tags such as
`Parcel` and `:Parcel` can name the same implementation module.
The callback receives the original value, and `__impl__(:for)`
retains the declared target atom.

A first version selected the right implementation at runtime but
gave a later attribute a stale dispatcher. In a four-file project
a second caller even retained an early nil after the first caller
had the right result. Project discovery now makes the protocol
available to implementation declarations before exposing dispatch
to compile-time callers. Regression tests check the saved values,
including a transitive caller, in four source layouts. A separate
test checks both the lookup and the declared target for `:Integer`.

The standalone comparison exercises fallback, struct and built-in
dispatch, protocol and implementation metadata, callback reflection,
a compile-time call and two rescued exceptions with their messages.
It matched pinned Elixir on the native target and the actor target
with one, two and four workers. The same output matched in a
three-file Mix project with the protocol file ordered first and last.
All 246 project entries matched the separate reference on both output
streams. The 52 native programs ran once each and the 194 actor
programs ran with one, two and four workers. The alias comparison resolved all 20,842
traced references in 1,031 test files.

Protocols report their unconsolidated state. Computed declarations,
explicit types in protocol bodies and consolidation remain outside
this subset. The analyzer can warn about arithmetic in a numeric
implementation when the caller also supplies atom-tagged maps.

### Independent compilation on December 18, 2026

Top priority. Make the Rust frontend the normal compiler for the supported
source corpus before qualifying Phoenix. The default Linux AMD64 compiler now
reads standalone modules, scripts and Mix projects with configured Erlang
source roots and local dependencies selected by environment and target with
separate build and startup requirements, evaluated manifest helpers and
ordinary user-defined attributes, Elixir version requirements, build-time
imports selected by if, unless, case and cond, computed configuration
destinations, scoped configuration aliases and project-selected configuration
paths, nested compile_env reads and application resources in Rust. The build
graph check covers 1,626 independent generators and 20 source test builds
across both profiles. It verifies both explicit
stock map controls separately. All 246 project entries matched the separate
pinned reference under the default branch policy with external tools
unavailable during Rust compilation and execution. All 85 project checks
passed in both profiles. The Linux AMD64, Linux ARM64 and macOS ARM64 SDK
build graphs exclude Elixir and Erlang. Native macOS linking and UDP actor
execution passed on Apple hardware. The Windows AMD64 compiler and SDK also
use the Rust frontend. Native and actor applications match a separate Windows
reference under Wine. The WASI compiler reads source directly and keeps
explicit frame input for compatibility. Thirteen CLI groups use the
independent compiler for all 106 compiler calls in both profiles. The
external process watchdog and the default argument reference explicitly
retain the comparison compiler. Keep comparing executable behavior with
pinned Elixir. The ordinary builds now use Rust for the numeric, value,
pattern, tail, binary, comprehension, pruning, actor, process, supervisor,
networking and ETF programs, all 61 standard-library entries, the named
prerequisite applications, both exception targets in all four build profiles,
63 checked-in upstream comparison programs and 13 suites generated directly
from pinned source. All 479 selected cases match the independent ExUnit
reference. Source protocols now dispatch over known implementations on both
targets and in compile-time attributes. Finish the remaining OTP
applications, general Mix callbacks, general runtime configuration and
support for computed protocol declarations and consolidation. Preserve module
roles separately from literal atom identity. The Rust parser and expander
match all 20,842 traced references in the 1,031 test files through the source
protocol comparison, including evaluated quote options, dotted escapes and
aliases injected by use. Expanding use GenServer confirms the last eleven
references in the ETF oracle worker. The test comparison now rejects any
assumption about aliases after use. Interpolated atom words now require a
finite domain in the Rust frontend. Both profiles match the bounded cases and
reject unrestricted input. Keep Elixir, Erlang, BEAM files, pre-expanded
frames and recordings out of all independent build inputs.

### Erlang sources on December 18, 2026

Extend the Rust Erlang reader to third-party dependencies such as cowboy,
ranch and telemetry. The local erlangdep fixture now matches pinned Mix on
both targets for six successful entries and five failures. All five
translation_basics exports and all 18 translation_effects exports have
comparison cases.

The independent Erlang comparison now includes all seven unchanged modules
from Telemetry 1.4.3. The archive version and checksum come from the
Phoenix acceptance lockfile. Fetching the archive directly keeps Mix and
the VM out of the source build. Both targets and pinned OTP check
`telemetry_app:stop/1` and the full return value of `telemetry_sup:init/1`,
including restart limits and the child specification. They also compare
`telemetry_pt:persist/1` and successful and missing lookups with
`telemetry_pt:list_for_event/2`. The Rust test supplies the pinned Logger
header in a local compile-only dependency. The reference resolves it
through the matching OTP installation. These calls leave application
startup untested. The actor comparison starts the handler separately.

On Linux AMD64 the independent Erlang build reached 1,353 derivations.
The input audit found no VM, Elixir compiler or recorded frontend data.
All nine output files matched the pinned reference byte for byte. They
include the actor server and failure cases at one, two and four workers.

The public API and test helper now pass the multiline string scanner.
Five modules reach `kernel/include/logger.hrl`. Ordinary builds have
no implicit OTP library path. In an isolated experiment the project
reader loaded the header from the pinned kernel source as a local
dependency. All five modules passed its repeated include guard and
the OTP release test in `telemetry.hrl`. Further work remains.

- `telemetry_pt` runs on both targets. The reader handles the typed
  fields in `telemetry.hrl`, record field access and field indices.
- `telemetry_ets` runs public prefix lookups on the actor target.
- `telemetry_test` runs its message handler on the actor target.
- `telemetry_handler_table` passes source checks. Both targets run
  its `code_change/3` callback and compare the result with OTP.
- `telemetry` preserves its `-import_lib` attribute and accepts documentation
  metadata maps alongside descriptions. Both targets compare the attribute
  list and the message and arguments returned by `report_cb/1` with OTP.
  A separate guard checks `is_function/2` with matching and mismatched
  function arities and an ordinary atom.

The two-profile project comparison covered 248 entries in each profile
after preserving forwarded function names in configured callbacks.
Registry dispatch and Logger translator calls need both parts of the
module and function pair. Only the module contributes a receiver.

### Erlang record fields

The source reader recognizes selected built-in and remote zero-argument
types and singleton atom alternatives. These annotations do not affect
the tuple representation. A field without a default starts as
`undefined`. A field index counts from two because the first tuple
element holds the tag. Both targets match pinned OTP on the indices,
field values, and the `badrecord` reason for a wrong tag or tuple size.

### Telemetry prefix lookups

The actor comparison calls `telemetry_ets:list_by_prefix/2` on the
unchanged pinned source. It checks empty, partial, exact, mismatched
and overlong prefixes and a deleted table. The reachability report
requires the private pattern builder and the `ets.match_object/2`
adapter. A separate probe exported only the pattern builder for
observation on both targets. The empty prefix yields
`{:handler, :_, :_, :_, :_}`. A two-element prefix replaces the third
field with `[:alpha, :beta | :_]`.

A bare underscore supplies an expression for every omitted field.
Three calls to `make_ref/0` must yield distinct references. A field
named `'_'` is legal. OTP rejects combining it with a bare wildcard
in either order. A Dialyzer warning suppression checks its target
without making an unused function reachable.

The ETS comparison covers duplicate rows, exact numeric equality,
improper lists, repeated variables and invalid map keys in both
safety profiles. A missing table takes precedence over a malformed
pattern. The current implementation scans the table, even for a
known key. Public handler registration and deletion,
Cowboy and Ranch still need end-to-end checks.

### Erlang function attributes

The reader validates literal inline hints and Dialyzer suppressions
against local definitions. It accepts individual signatures, tuples
and lists. Unknown options such as parse transforms stop compilation.
The supported specification grammar checks arity, record names,
duplicate declarations and singleton type variables. Remote type
names do not add calls or code dependencies. These checks cover a
subset of the syntax. They do not perform Dialyzer's type analysis.

### Telemetry handler callbacks

The production source comparison includes the unmodified handler
module. A separate Erlang fixture creates a literal remote capture of
`telemetry_pt:list_for_event/2` and invokes it on a persistent table.
Both native and actor targets must reach the callback, the fixture
and the captured function. Neither may use original functions, original
macro expansions or unmeasured macro functions.

The actor target starts the pinned handler with `start_link/0`. Its
registered PID owns the table in the persistent entry. The event name
is the third field and the initial lookup is empty. Stopping the server
removes the name, the table and the persistent entry. The test checks
all three immediately after `:gen_server.stop/1` returns.

A second table exercises `telemetry_ets:insert/5` and `delete/2` directly.
One ID registers two event names. The comparison checks both lookups,
rejection of a duplicate ID, removal of both records and the error on
repeated deletion.

The GenServer test registers an external capture through the pinned
handler. It retrieves the callback and its configuration, invokes the
callback and compares both the result and the received event with
OTP. Deletion must leave the next lookup empty. Public `attach/4`
and `detach/1` register and remove the same kind of callback. The
comparison checks duplicate IDs and deletion of an absent handler.

### Event delivery

All seven pinned Telemetry modules pass the Rust project reader with a
declared kernel header. The actor comparison runs the original
`telemetry_test:handle_event/4`. It checks both the return value of
send and the delivered tuple against the event, fresh reference,
measurements and metadata. It also requires the function in the
reachability report.

The reader validates literal documentation attributes, nonempty list
types and strict boolean operators in the registration function.
Strict `and`, `or` and `xor` retain their Erlang operation. Executing
the registration guard and calling `telemetry:attach_many/4` still
need backend and source checks.

### Caller metadata in OTP logger macros

Both targets match the pinned `logger.hrl` expansion for
`record_fill:location/2`. Mix supplies `extra/record_fill.erl` and
line 8. The original comparison exposed an absolute build path in
the filename. The project loader now passes the source path relative
to its application while resolving includes from the canonical path.
A header macro uses its invocation site. Direct use inside a header
takes the resolved identity of that header.

The preprocessor expands ordinary macros in the function head before
counting parameters. A nested anonymous function retains the enclosing
named function. The reader still rejects quoted function heads and
`-file` overrides. The source-only API needs a filename for `?FILE`.

### Telemetry type declarations

The reader checks local zero-parameter types and type exports. It
resolves forward and recursive references at the end of the module.
The comparison fixture declares a map containing a callback function,
a nonempty list type and forward references in the shared header.
OTP permits type declarations after a function but rejects late type
exports. Undefined names and duplicate declarations fail the check.

### Erlang module attributes

Pinned OTP retains `-import_lib` as a data attribute even when no file
exists at that path. Only `-include_lib` requests a header. The Rust
reader keeps source order, repeated keys and list values. A scalar
argument appears in a singleton list. The compiler also preserves
behaviour entries, explicit versions and Dialyzer warning options.
Inline compiler options do not appear in the result.

Both targets compare `module_info(:attributes)` on literal Erlang
receivers and its literal `apply/3` form. The early query path leaves
computed arguments alone. Arbitrary runtime reflection and a complete
Erlang attribute grammar remain outside this check.

When no version is declared, OTP prepends a version derived from
compiled BEAM code. ExNative uses a 128-bit integer derived from the
translated module forms. It computes the version on the first query
and reuses it thereafter. The comparison checks the integer and its
position and compares explicit versions and all other values exactly.

### A receiver read from a tuple

A named call establishes which variable supplies the receiver. If
the variable has one exact atom value, the compiler can resolve the
call without reinterpreting any other occurrence of that atom.
The list of compiled modules cannot establish that fact. When a
computed receiver has a single exact value, the compiler still
evaluates the receiver before the arguments.

In the independent Erlang comparison a persistent entry contains
the same atom twice. The first field supplies the receiver for
`id/1`. The second comes back as ordinary data. Adding a later
write with another possible receiver makes the compiler reject
the ambiguous call on the next pass.

### Matching function information

For an external capture, the second field of the pair returned by
`erlang:fun_info(Function, type)` is always `external`. The compiler
can exclude a conflicting tuple pattern when every returning clause
constructs the same literal in that field. It keeps the subject
evaluation. The comparison checks the side effect exactly once and
exercises both local and external results when either is possible.

An external callback never enters the local-function logging branch
in `attach_many/4`. A failing callback in `execute/3` can reach
`logger:macro_log/4`.

### Strict Erlang booleans

The compiler evaluates both operands of `and`, `or` and `xor` in
source order before checking their values. The comparisons exercise
all four boolean pairs. They also check message order, an invalid
operand in a guard, caught `badarg` reasons for invalid arguments
including unary `not`, and an exception raised by the right operand
when the left value is already invalid.

Short-circuiting `andalso` and `orelse` have separate error semantics.
Pinned OTP raises `{badarg, Value}` for an invalid left operand.
The Rust reader lowers an ordinary expression to a case with a
private binding for the left value. The matching branch alone
evaluates the right operand. Guards keep their guard form. The
comparison covers the raw reason with an integer and an atom,
non-boolean results, an uncalled raising operand and a guarded
function with a fallback clause.

### Public event delivery and Logger macros

The pinned library registers an external capture through `attach/4`
and delivers a measurement and metadata through `execute/3`. The
comparison requires the handler to send the exact event, reference,
measurement and metadata. After `detach/1` the same call leaves the
mailbox empty.

The logging macro checks the level before it constructs arguments.
The Logger helper delivers the admitted event to filters and handlers
without another threshold check. Primary metadata overrides location
defaults, process metadata overrides primary metadata and explicit
caller metadata takes precedence. The module-level comparisons cover
structured maps, list reports, text, format arguments and metadata at
one, two and four workers in both runtime profiles.

The failure case registers an observer for the failure event, a
callback that raises an Erlang error, and a Logger handler. The
observer must receive the original event name, handler ID, class
and reason with integer system and monotonic times. The Logger
handler checks the domain and report callback. A second attempt
to detach the broken handler must report that it is already gone.

### Independent compiler acceptance on December 19, 2026

Both Linux AMD64 runtime profiles passed the independent frontend
comparison for 262 source programs, 60 native and 202 actor. The
Rust compiler read source under the default branch policy. Every
project report had empty original functions, original macro expansions
and unmeasured macro functions. The executables ran with an empty
environment apart from the worker count and an unavailable command
path. All 262 stdout and 262 stderr files matched the separate
Elixir 1.20.5 and OTP 28.5.0.8 reference in each profile. Actor
programs also reproduced both streams with two and four workers.

The supervised recovery fixture previously silenced its reference
process only. Both executions now set the primary Logger level inside
the same source program. A separate comparison checks that enabling
reports still produces the expected crash messages and state.

The input audit followed 1,626 application generators and 22 source
test builds. Neither the runtime nor the compiler requires Elixir,
Erlang, pre-expanded frames or recorded oracle results for these
builds. Two explicit control builds still depend on the reference
compiler and must trigger the detector. The normal compiler and SDK
roots passed the independent closure check.

Reproduce with the Nix checks `independentFrontend`,
`preferSafe-independentFrontend` and `declaredChecks`. This result
covers the supported source corpus. The explicit Mix compiler remains
available for projects with unsupported build steps. Further work on
module selection, Logger and individual library APIs continues
separately.

### Qualified arithmetic calls

When the expanded receiver names the current module, check an
exported callee using the same argument positions as a local call.
A call on another module with the same name and arity must remain
independent. The pinned Elixir 1.20.5 comparison checks a qualified
call at column 16, signed floats, valid integers, and an unrelated
module. The Rust regression checks the overload separately.

### Rust trait checks for actor programs

The generated types for nested exit reasons and boxed GenServer
futures can exceed rustc's default recursion limit while it checks
`Send` and `Sync`. For example, the Logger restoration program
needs a synchronized application registry containing an exit reason
whose alternatives can themselves contain nested terms. These checks
happen at compile time. They do not set the actor's runtime stack size.

Actor crates now request a recursion limit of 256. The independent
build helper treats `recursion_depth_exceeding_limit` as an error and
keeps any library search paths that the fixture supplied. The suite
checks that the flag applies only to the build invocation.

On December 20 the stricter build failed on the previous generated
global system upgrade and Logger restoration programs. With the
higher limit, the 19 affected GenServer examples and Logger restoration
matched the pinned reference at one, two and four workers. The
comparison includes both output streams for the GenServer programs.

### Benchmark compiler selection

The default `./bm` launcher uses the same compiler as `nix build`.
The comparison driver still runs under Elixir and compiles the
reference programs separately. The previous launcher used the Mix
compiler to build the ExNative programs too. Its compiler inputs
did not include the pinned math sources needed for the trigonometry
workload.

On Linux AMD64 the packaged compiler emitted all 21 native and two
actor workloads in isolated processes. Each could see the executable,
one source file and scratch space. Only the trigonometry case also
received the pinned math sources. Their reachability reports had no
original functions, original macro expansions or unmeasured macro
functions. A separate `./bm --samples 1 --cores 1` comparison checked
the warmup and final checksums for the fast executable, Elixir source
and precompiled BEAM in all 23 cases. This checks correctness only.

### Explicit compiler selection in Nix

The Nix compiler constructor requires an explicit frontend choice.
`mixCompilerFor` supplies the legacy compiler for the explicit Mix
package and the tests that exercise the reference frontend. The
normal package, portable compilers and independent source checks
request the Rust frontend.

Removing the frontend choice from the normal compiler used to yield
a derivation with `EXN_ELIXIR` pointing at Elixir 1.20.5. The same
edit now fails evaluation with a missing argument. With every
caller specifying its choice, the refactoring preserved all 439
Linux check derivations, 74 Linux packages and 15 macOS packages.
This comparison checked which builds Nix selected. Executing the
platform checks requires their respective hosts.
