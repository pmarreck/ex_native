# Checks the standard library modules the packaged frontend stores
# (nix/compile-stdlib.exs, ExNative.Frontend.Stdlib.store/0).
#
# First, as a run would, every module the library provides is reached
# through Stdlib.binary/1: each must be stored, must come from the store
# (loaded from its source's path, where a compile leaves no file) and must
# give the stored rewritten BEAM. Then each is unloaded and compiled afresh
# in this VM, and the stored entry must equal the fresh compile: the same
# source MD5, module, BEAM, rewritten BEAM and macro origins, byte for byte
# and term for term. The store is made without the compiler, so with
# Elixir's parser; run with EXN_PARSER naming the compiler, the fresh
# compile parses with ExNative's, as a run of the compiler does.
#
# Usage: elixir stored.exs FRONTEND
[frontend] = System.argv()
Code.require_file("project.exs", frontend)
alias ExNative.Frontend.Stdlib

provided = Enum.sort(Stdlib.provided())
if provided == [], do: raise("the frontend provides no standard library module")

fail = fn problems ->
  if problems != [] do
    IO.puts(:stderr, Enum.join(problems, "\n"))
    System.halt(1)
  end
end

loaded =
  for module <- provided do
    case Stdlib.stored(module) do
      nil ->
        {module, nil, ["not stored"]}

      {_md5, defined, _binary, renamed, _origins} = stored ->
        rewritten = Stdlib.binary(module)
        source = String.to_charlist(Stdlib.source(module))

        problems =
          for {what, holds} <- [
                {"was compiled, not loaded from the store", :code.which(defined) == source},
                {"gives another rewritten BEAM than the store", rewritten == renamed}
              ],
              not holds,
              do: what

        {module, stored, problems}
    end
  end

fail.(for {module, _, problems} <- loaded, problem <- problems, do: "#{inspect(module)}: #{problem}")

compared =
  for {module, {md5, defined, binary, renamed, origins}, []} <- loaded,
      problem <-
        (
          :code.delete(defined)
          :code.purge(defined)
          {fresh_defined, fresh_binary, fresh_renamed, fresh_origins} = Stdlib.compile(module)

          for {what, same} <- [
                source_md5: md5 == :erlang.md5(File.read!(Stdlib.source(module))),
                module: defined == fresh_defined,
                binary: binary == fresh_binary,
                renamed: renamed == fresh_renamed,
                macro_origins: origins == fresh_origins
              ],
              not same,
              do: "#{what} differs from a fresh compile"
        ),
      do: "#{inspect(module)}: #{problem}"

fail.(compared)

IO.puts(
  "#{length(provided)} standard library modules load from the store, " <>
    "the same as a fresh compile"
)
