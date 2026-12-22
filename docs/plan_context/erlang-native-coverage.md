# Native coverage of translated Erlang

The Erlang translation oracle (`tests/erlang/oracle.exs`) translates OTP
and fixture modules, compiles the translations as Elixir, and runs them on
BEAM against the originals. Its agreement on more than 1,600 calls shows
that the translation is faithful. It does not show that ExNative's native
backend can compile the translated code: the oracle never builds a native
program, so built-in functions, charlists, processes, and error handling
in those modules are untested natively.

The native comparison starts with 1,574 Elixir call expressions in
`tests/erlang/inputs`. The files hold source arguments and function
names. `tests/erlang/native-source.sh` assembles the 160 entries without
executing any call. Named callbacks come from `tests/erlang/case_funs.ex`.
An independent reference build uses `tests/erlang/native_oracle.exs`
to select deterministic, returning calls on BEAM. It compares the entire
assembled project with the Rust input before comparing executable output.
That check detects any missing or altered input, including calls outside
the current native manifest.

`tests/erlang/native_survey.sh` checks each entry natively on its own and
reports the first error diagnostic of each that does not compile. The
entries that compile are listed in `tests/erlang/native-manifest.txt`. The
`erlangNative` check builds them into one native program with Nix and
compares its output with the same program on BEAM byte for byte, so an
entry that stops compiling or prints differently fails the suite. Adding
entries as coverage grows is a manifest change; a floor on the entry count
keeps the manifest from being emptied to pass.

## First survey (2026-11-27)

Of 157 functions with 1,565 returning calls, 62 compiled natively on their
own:

| Module | Native | Functions |
|---|---:|---:|
| `lists` | 27 | 37 |
| `calendar` | 9 | 10 |
| `orddict` | 8 | 10 |
| `proplists` | 6 | 12 |
| `translation_effects` | 6 | 15 |
| `base64` | 2 | 6 |
| `gb_trees` | 2 | 3 |
| `sets` | 1 | 12 |
| `translation_basics` | 1 | 5 |
| `queue` | 0 | 15 |
| `string` | 0 | 23 |
| `uri_string` | 0 | 9 |

Building the 62 together and comparing with BEAM found a native inspection
bug: keyword lists whose keys may also be other terms, as `proplists`
returns, printed as lists of tuples. With that fixed, the outputs match.

The first error of each remaining function, by kind:

- `erlang:error/1,2` reasons that Elixir converts to other exceptions, and
  `erlang:error/2` with an argument list, which OTP uses for `badarg`: 28.
- Grapheme segmentation through `unicode_util`, whose recursive returns
  need declared types, and `unicode:characters_to_list/1,2`: 14, which is
  why `string` has none.
- Built-in functions without native definitions: `maps:keys/1`,
  `maps:remove/2`, `erlang:binary_to_list/1`, and `erlang:apply/3`: 11.
- Map keys that are not scalars or fixed tuples of scalars, ordered
  comparison of non-scalar alternatives, and arithmetic on operands not
  proven to be integers: about 15.
- Other recursive returns that need declared types, `erlang:self/0`
  outside the actor target, and `__STACKTRACE__`: the rest.

## Pinned public stdlib inventory

`nix build .#checks.x86_64-linux.stdlibInventory` derives the public callable
inventory from the OTP 28.5.0.8 `stdlib` 7.3.0.3 application manifest and EEP-48
documentation and checks it against the installed BEAM export tables. The
required `stdlibDifferential` check depends on this inventory. It has 1,589
public function arities from 71 of the application's 96 modules, including
public exported forwarding functions and documented equivalents. The output
records every packaged export and its documentation status. The denominator
excludes 419 explicitly hidden exports, 224 exports from documented-hidden
modules, and 200 metadata exports generated for modules and behaviors.
Non-exported functions are private to their modules. The 43 documented
callback arities and 241 documented types have separate rows. Header macros
and I/O protocols have their own contracts.

`tests/erlang/stdlib_coverage.exs` reports one TSV row per arity from the
inventory, the per-arity compiler survey, the historical manifest and
its mixed translation oracle reachability report, and reachability reports
from successful native/BEAM differential checks. The columns distinguish
compiler acceptance, compared translated definitions, independent definitions
and native adapters. Clean independent evidence excludes entire original
definitions, counted original macro expansions, and unmeasured macros.
A separate status flags reports with counted macro expansions. Reachability
describes the path exercised by the comparison and does not establish all
inputs, exception behavior or platform support.

Re-running the survey at `cff85c9` covered 160 entries and 1,574 returning
calls. The compiler accepted 87 entries, including all original 62 from the
historical manifest. The historical native oracle compared 55 documented
public arities and reached 28 as translated definitions. Separate realized
native comparisons reached 108 public arities without original definitions
and unmeasured macros. Forty of those also had no counted original macros.

Full callable stdlib coverage still requires an independent Erlang frontend
and term/runtime semantics, ERTS primitives, other OTP applications, and
explicit decisions for stdlib functionality attached to runtime loading,
shell and source evaluation, ports, NIFs, distribution and platform-specific
operations. Consult the pinned module docs and upstream suites for the
contract of each feature.

The native `ordsets` fixture compares outputs first and then checks every
public arity against direct fixture-origin call paths in the reachability
report. A library function reached only through another library function
cannot replace a direct comparison. The gate also checks independent
provenance, including measured and unmeasured macro origins. These checks
cover the explicit fixture cases. Broader behavioral coverage comes from
the pinned upstream suite, documentation examples and exact BEAM
differentials.

The `orddict` fixture uses the same all-arity direct coverage gate and
also exercises the documented append error for a non-list stored value.
The runtime and Elixir exception message match pinned BEAM. The original
OTP 28.5.0.8 `shell_docs:test(orddict, [])` separately reports that the
`append/3` documentation example's formatted exception omits an Erlang
stack frame. The pinned `dict_SUITE` is exercised independently, and the
native call evidence compares the runtime result and exception class
without relying on that doctest's stack rendering.

The independent `base64` module covers all 12 pinned callable arities.
Its legal byte-input cases cover both alphabets, padding, MIME noise,
and binary and list results. Pinned BEAM comparisons cover 12,512
generated calls and 44,824 malformed byte-input calls. All 18 pinned
`base64_SUITE` cases pass. The native fixture checks raw badarith and
ArithmeticError rescue in addition to standard and MIME output.

Literal `erlang:error(:badarith)` lowers to the native arithmetic error
on both targets. A monitored actor sends the raw reason and the
source frame in its exit payload. Its dedicated native fixture checks
that message against pinned BEAM.

The independent `queue` module covers all 38 pinned callable arities,
including deprecated `lait/1`. The generated BEAM differential compares
5,264 calls, including all errors exposed by its improper-input fixtures
and 14 callback-order observations. All six pinned `queue_SUITE` cases
pass against OTP and the candidate, and both test lanes detect a
nonempty `new/0` mutation. The native direct coverage and provenance gate
checks the same public arity inventory as the other independent modules.

The independent `proplists` module covers all 22 pinned callable
arities. It preserves the first entry's shadowing, exact numeric
keys, alias and negation substitution, and the original expansion
order. The 20,584 BEAM comparisons treat `get_keys/1` as an exact
set of keys because its documented order is unspecified. The four
pinned `proplists_SUITE` cases pass. The native fixture compares
complete maps by exact equality and checks every public arity
with the direct clean-provenance gate.

## Independent compiler survey, 2026-12-17

Run `nix build .#legacyPackages.x86_64-linux.erlangNativeSurvey` to produce
the per-entry TSV. Workers read the source expressions directly and
copy only source and the manifest into isolated projects. Each successful
row requires a successful compiler exit with no error diagnostic. Crashes,
missing diagnostics on failure and malformed JSON fail the survey.

The first independent run on the 62-entry native manifest accepted 50
entries after the Mix reader learned `erlc_paths`. The missing calls were
nine calendar functions, two tree functions and membership in a version 2
set. Both native and actor examples now agree with pinned OTP for those
operations. The combined 62-entry comparison produced 1,843 matching
output lines with the independent compiler. That earlier differential test
used BEAM to select its inputs.

The complete survey now accepts 104 of 160 entry points. Of the 56
remaining diagnostics, 43 report missing calls, eight concern types,
and five require the actor target. An accepted source check alone says
nothing about the generated program's behavior. Promote additional
entries only after compiling and comparing the executable with OTP.

### From compiler acceptance to executable coverage

All 104 accepted entries now pass two separate comparisons.

* The source-only project exercises each manifest entry on hand-written
  inputs. Its native and actor executables run without an executable
  search path. Both reports require zero original functions, original
  macro expansions and unmeasured macro functions. The independent
  build receives only the project sources, two Erlang fixtures and the
  manifest. A separate Mix build verifies the module, function and
  arity of every inspected call and supplies the comparison output.
* The larger comparison checks the source against the OTP selection of returning
  inputs. Only the reference build needs OTP.
  Default and safe builds both match 3,023 output lines. The only
  order normalization is sorting the unspecified result of
  `proplists.get_keys/1` on both sides, retaining duplicate keys.

The original 62-entry instruction budgets describe a smaller program.
At 104 entries the default and safe executables retired 31,534,026 and
41,519,762 instructions. Both passed against the new measurements with
the same tolerance.

## Mixed arithmetic, filters and sets, 2026-12-18

The independent compiler accepted 122 of 160 entries. The manifest
contains exactly those entries. Of the other 38, 31 reported missing
calls, two reported unsupported inspection layouts and five needed
the actor target.

The arithmetic comparisons exercise all four integer and float pairs,
single evaluation of both operands, invalid values and division by
zero. Integer operations reject floats. The guard cases skip a bad
operand. An Erlang list comprehension also rejects a failed guard
inside a sized binary. Ordinary calls in filters propagate exceptions
and reject non-boolean results with the original value.

The map-backed version 2 of sets keeps integer and float keys distinct.
Seven new map-returning entries compare sorted lists of every key and
value because OTP's enumeration can depend on atom allocation order.
The small to_list cases compare the lists directly. The separate
40-member test checks every element in sorted order, both directions
of subtraction and a non-boolean filter. Exact hash traversal order
and version 1 set records remain outside this implementation.

The source-only comparison matched 122 lines on each target. The
separate Erlang function comparison matched 55 lines per target.
The larger generated comparison matched 3,324 lines in both profiles.
Both passed the existing instruction budgets without changes.

### Grapheme and empty input checks

The independent string module handles nested empty character data.
It also splits and reverses graphemes using the existing Unicode
iterator, retaining integer code points and multi-code-point lists.
The source manifest exercises nested lists and binaries, a combining
accent and the carriage return and line feed pair.

All 125 accepted entries matched the source manifest on native and
actor targets. Both runtime preferences matched all 3384 lines of
the generated comparison. The survey still reports 28 missing calls,
two inspection errors and five actor-only entries.

### String boundaries and independent helper selection

The survey accepts 128 of 160 entries. The 128-entry source manifest
passed on native and actor targets. Both runtime preferences matched
3,412 lines of generated comparisons against pinned OTP. There are
25 missing calls, two inspection errors and five actor-only cases.

The additional entries cover chomp/1 and trim/1,3 for binaries and
flat charlists. The source manifest also covers trim/2, custom
graphemes, direction, pattern whitespace and repeated line endings.
Binary chomp examines only trailing LF and CRLF bytes. Scanning the
whole binary raised ArgumentError on an invalid prefix that OTP
preserves. The two instruction counts are 22.1% and 23.9% above the
existing baselines, still within the original limits.

Three functions used to depend on a neighboring call selecting
their helper. The regression test discovers all public functions
of the string helper and checks each in isolation. The analyzer
also supports fixed-length recursive list patterns by checking
the tail after projecting a cons prefix. The manifest distinguishes
wrong lengths and nested graphemes from flattened code points.

Mixed and nested character data need more work. In particular,
OTP can flatten nested charlists and return a binary tail from a
list of binaries even when chomp removes no line ending. The
flat-input comparisons do not establish these representation rules.

### Survey results on December 18, 2026

Close the native gaps the oracle survey finds. The independent compiler
accepts 128 of 160 entries, all covered on native and actor targets by the
source-only manifest. The separate generated comparison matches 3,412 output
lines against pinned OTP. Resolve the 25 missing calls, two type diagnostics
and five actor-only cases separately

### Mixed lists in trim and chomp

Seventeen source assertions now cover binary segments, improper
binary tails, nested charlists, a final empty binary, CRLF split
between segments and a combining mark in a separate binary. The
standalone native and actor outputs also matched pinned OTP.

For a list the scan records the number of retained code points,
including every mark in a cluster. This avoids building a second
list of points just to measure it. Binary slices still count
graphemes. Rebuilding accepts an exhausted input only after consuming
the requested count or when retaining the entire input. The temporary
lists passed to Enum.reverse/1 are proper lists. The compiler lowers
that call directly.

The generated comparison still matches 3,412 lines for 128 functions
in each profile. Instruction counts for the most changed command are
22.21% and 24.30% above the existing baselines. Neither budget changed.

### Nested binary heads, interior line endings and malformed suffixes

The new scan keeps each binary segment and its continuation separate.
When a separator spans two segments, an interior CRLF can keep the LF
as a list of code points. A leading nested list can leave a bare binary
after the first grapheme. The scanner preserves malformed bytes outside
a candidate separator and checks the continuation of an interior match.

The source manifest adds 15 assertions to the 17 above. An additional
standalone comparison matched 40 results on both targets. Running the
helper separately against OTP also matched 27,210 comparisons of short
inputs, including overlapping cases, error terms, direction arguments
and custom separators. These comparisons do not establish a bound on
stack use for long lists of segments or long runs of separators.

Both preferences matched all 3,412 output lines for 128 functions. The
largest instruction changes were +20.98% and +22.65% against the existing
baselines. The independent source and manifest comparisons also passed.

### Map inspection

The source survey now accepts 130 of 160 entries. Both inspection
errors cleared. The 25 missing calls and five actor-only diagnostics
are unchanged. The exact set of successful entries matches the
manifest. Both native and actor builds matched all 130 handwritten
results in both preferences. The generated native comparison matched
3,437 lines in each preference, with the largest instruction changes
of +22.70% and +24.02% under the existing budgets.

The new cases cover `:proplists.to_map/1` and translated Erlang map
updates. Both request sorted map inspection since the reference VM's
atom creation order can differ. The first unsorted comparison showed
the same fields and values in opposite order. The previous 128 entries
retain their original comparisons. The manifest includes a numeric
`__struct__` key value alongside a boolean field and duplicate
properties whose earlier values win.

### Signed integer prefixes

Both targets now handle `:string.to_integer/1`. The survey and manifest
agree on 131 of 160 entries. The remaining 24 missing calls and five
actor-only cases are separate. The generated native comparison matches
3,440 lines in both preferences under the existing instruction budgets.

The helper scans whole graphemes before parsing. A second sign can
begin the remainder. A combining mark can prevent a digit from being
part of the number. Returning the suffix must preserve binary and
segmented character data even when an untouched suffix is malformed.
Seventeen assertions exercise these boundaries, signed values, large
integers and error results on both native and actor builds.

### URI escapes, 2026-12-19

Both targets cover 134 of 160 entries after adding URI quoting,
unquoting and percent decoding. There are 21 missing calls and five
actor-only cases. Both build preferences matched 3,469 generated lines
and all 134 manifest rows on each target. Separate helper comparisons
covered 24,153 inputs, including malformed escapes and invalid UTF-8.

The application budget still measured the 104-entry executable. The
following counts use the same isolated executable command in each
profile. The 29 new output lines took the safe build over its old limit.

| Entries | Lines | Default instructions | Safe instructions |
| --- | --- | --- | --- |
| 131 | 3,440 | 38,751,209 | 51,565,888 |
| 134 | 3,469 | 38,969,059 | 51,922,663 |

Only the two application baselines changed. Both profiles passed with
the original tolerance, reference budgets and output checks.

### Unicode casing and equality

The OTP uppercase, lowercase, default case folding and three-argument
equality functions bring the survey to 138 entries. Both preferences
match 3,528 lines. The native and actor manifests match all 138 rows.

OTP and Elixir ship different Unicode tables. The compiler generates
separate OTP mappings from Unicode data. The comparison verified the
tables against pinned OTP across the scalar range. Another 8,712 cases
checked traversal and equality across binary and segmented inputs,
including folds that produce multiple code points.

### Form queries

Query composition and dissection bring the survey to 140 entries.
Both preferences matched 3,544 generated lines. Both targets matched
all 140 manifest rows. Separate comparisons covered 1,768 compositions
and 3,364 dissections, including malformed escapes, character references,
empty fields and the order of checks on invalid input.

### Prefixes, padding and search

Both targets now cover 144 entries. The remaining 11 missing calls
and five actor-only entries are separate. Both build preferences
matched 3,579 generated lines and all 144 manifest rows.

A match can span binary segments. A failed candidate within a segment
with a continuation skips its grapheme. The suffix from an overlapping
trailing match may be a binary even if the original input was a list.
Compare returned terms directly so flattening cannot hide either error.
Separate comparisons exercised 109,972 searches, 13,896 prefixes and
2,736 padding cases. Both targets matched the dedicated fixture with
one, two and four workers.

The older selector also needs to recognize an isolated call or capture
of `:string.to_integer/1`. Checking each exported string and URI helper
on its own caught that omission. All 50 selections now agree.

### Forwarded apply calls

Both targets now cover 145 entries. Both build preferences matched
3,584 generated lines and all 145 manifest rows. Ten calls and five
actor-only cases remain.

The compiler tracks a forwarded argument list separately from the
module and function operands. A known length of one rules out the
actor operation `:erlang.exit/2` when dispatching `:erlang.exit/1`.
The list elements keep their ordinary data roles. An isolated
`:lists.reverse/1` selects its provider without relying on another
call to link the module.

The Erlang fixture catches the original `:undef` for an absent forwarded
receiver and `:badarg` for invalid list arguments, including empty head
and tail calls. Five negative controls still reject private and unknown
functions in known modules, evaluation, code loading and a two-argument
exit in a native program.

### RFC 3339 timestamps

Both build preferences now match 3,588 generated lines. All 146
handwritten rows match on both targets. Nine missing calls and five
actor-only entries remain.

The one-argument calendar conversion accepts binary and character-list
timestamps. It discards fractional digits at second precision, accepts
hour-only offsets, handles leap seconds and checks the UTC year range
after applying the offset. The comparison included 10,128 inputs and
another 7,424 single-byte mutations. Both targets matched the separate
boundary fixture at one, two and four workers.

### Segmented strings and mailbox isolation

Both build preferences match 3,630 lines from 150 shared entries.
The other five verified entries require the actor target. Each call runs
in a fresh task so unmatched messages from one selective receive cannot
change another result. All 19 results match one deterministic OTP run
at one, two and four ExNative workers. Five native negative controls
require EXN-TARGET.

The string comparisons cover 164,616 splits, 164,616 replacements,
17,328 lexeme cases, 120 pattern conversions and 10,580 cases with
malformed bytes or mixed segments. A converted empty pattern must stop
without consuming input. Lexemes reject an invalid first byte and can
retain invalid bytes inside a word. Matching can depend on the original
binary boundaries.

On the same focused source fixture, counting overlapping matches before
building the last prefix and keeping the output accumulator out of the
byte scan reduced generated Rust from 71,822,920 to 10,941,379 bytes.
The compiler retired 24.81 billion instructions, down from 327.99 billion
on the same amd64 machine. The full application budgets did not change.

### Returning unfiltered messages from tasks

The actor fixture now returns each result to the caller before inspection.
The compiler used to grow the inferred mailbox on every pass when a task
wrapped an unfiltered message in a list or tuple. It now tracks the
recursive union separately from its current members. Regression tests
cover nested lists, a new alternative, narrowing, unrelated unions and
exit-cycle resets. Both build preferences still match all 19 results at
one, two and four workers.

### URI components and paths

Both release preferences match 3,696 lines for 154 shared entries.
The manifest covers parsing, recomposition, normalization and relative
resolution. An isolated request for normalize/1 links both helper
sources. The handwritten comparison verifies every field of the parsed
map and uses sorted keys and an unlimited display width for one line
per entry.

Differential probes against OTP covered 67,200 parses, 11,575
recompositions, 12,680 normalizations and 6,580 resolutions. A separate
matrix of 1,352 reference and base maps exposed 528 mismatches. All
1,352 agreed after distinguishing missing and empty paths, retaining
binary segments through dot removal and handling Unicode conversion
failures in lists. The native and actor fixture matched at one, two
and four workers. These results apply to the tested inputs. OTP quirks
include accepting a hexadecimal suffix after a bracketed IPv6 address
and returning invalid port text as a binary even for charlist input.

### All 160 Erlang survey entries

Both build preferences matched 3699 lines in the generated native
program and 155 results in each handwritten comparison. Five additional
entries require actors. Their 19 cases match OTP with one, two and four
workers. Each entry requires EXN-TARGET on the native target. The test
now compares the combined manifests against every name in the pinned
survey. Sorting preserves duplicates, so a duplicate cannot hide a
missing call. Negative controls removed an entry, repeated a native
one and substituted an actor-only entry. Each change failed the check.

One run differed at line 3101 because OTP enumerated the atom keys
of a set in a different order. The input and the separate reference
generator now sort all eight sets:to_list/1 results. Opposite atom
allocation orders reproduce the old difference and agree on all eight
corrected lists. Native and actor runs with one, two and four workers
matched the pinned results. Removing, adding, duplicating, reordering
or changing a member in the captured output fails byte comparison.

The last shared entry, gb_trees.from_orddict/1, consumes sorted pairs
in order. The compiler recognizes a recursive field in a tuple result
when the leaf stays fixed and new children match the previous field
exactly. It then checks the complete recursive result on the next
analysis pass. Tests keep equal storage with different atom sets apart,
preserve tuple tags and reject a changing remainder. The standalone
comparison also checked a 257-node tree, its root, traversal and lookup.
This closes the current survey. It does not establish support for
arbitrary OTP programs.
