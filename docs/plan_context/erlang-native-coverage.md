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

Planned: a native oracle will close that gap. A generator will write a
Mix project with one entry per Erlang function in the corpus, each
inspecting the results of that function's calls that return normally on
BEAM. Checking each entry natively on its own measures native coverage per
function and names the diagnostic that stops the rest. The functions that
compile natively will be kept in a manifest, and the test suite will build
them into one native program and compare its output with the same program
on BEAM, so coverage can grow but not silently shrink.
