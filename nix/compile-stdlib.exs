[frontend] = System.argv()

# Compiles every module of ExNative's own standard library once, with the
# compiled frontend, into frontend/stdlib_compiled. A run of the compiler
# then loads a stored module instead of compiling it each time a program
# reaches it (ExNative.Frontend.Stdlib, which uses a stored result only for
# the source it was compiled from). The build has no compiler, so the
# frontend parses these files with Elixir's parser here and with ExNative's
# parser in a run; the storedStdlib check compiles every module again with
# ExNative's parser and requires the same result.
Code.require_file("project.exs", frontend)
alias ExNative.Frontend.Stdlib

stored = Stdlib.store()
provided = Enum.sort(Stdlib.provided())

# Every module must be stored and read back as stored, so that a path or
# naming mistake cannot leave the runs compiling unnoticed.
if stored != provided, do: raise("stored #{inspect(stored)}, provided #{inspect(provided)}")

for module <- provided do
  {md5, _defined, _binary, _renamed, _origins} = Stdlib.stored(module) || raise("#{inspect(module)} not stored")
  if not is_binary(md5), do: raise("#{inspect(module)} stored without its source's MD5")
end

IO.puts("stored #{length(stored)} standard library modules")
