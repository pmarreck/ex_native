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
