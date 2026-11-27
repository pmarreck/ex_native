# Native coverage of translated Erlang

The Erlang translation oracle (`tests/erlang/oracle.exs`) translates OTP
and fixture modules, compiles the translations as Elixir, and runs them on
BEAM against the originals. Its agreement on more than 1,600 calls shows
that the translation is faithful. It does not show that ExNative's native
backend can compile the translated code: the oracle never builds a native
program, so built-in functions, charlists, processes, and error handling
in those modules are untested natively.

Native evidence so far is narrow. The project check builds a small Erlang
dependency natively and compares it with `mix run`, and Elixir library
code reaches some translated `lists` functions natively. Until the oracle
corpus itself runs natively, translation results are only the first of
several steps toward native Erlang support and should not be read as
native coverage.

The native oracle closes that gap. `tests/erlang/native_oracle.exs`
generates a Mix project with one entry per Erlang function in the corpus,
each inspecting the results of that function's calls that return normally
on BEAM with output that is the same on every run. Calls that raise, and
results holding PIDs, references, or functions, are left out. The oracle's
function arguments are named in `tests/erlang/case_funs.ex` so that every
call can be written as source.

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
