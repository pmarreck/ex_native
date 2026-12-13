# A control for the storedStdlib check: gives the stored Keyword entry of
# the frontend in FRONTEND List's rewritten BEAM, leaving its source MD5,
# module and BEAM as they were, so that a run loads Keyword from the store
# and gets the wrong library code. stored.exs must then fail.
#
# Usage: elixir stored-tamper.exs FRONTEND
[frontend] = System.argv()
directory = Path.join(frontend, "stdlib_compiled")
read = fn name -> directory |> Path.join(name) |> File.read!() |> :erlang.binary_to_term() end
{md5, defined, binary, _renamed, origins} = read.("Elixir.Keyword.etf")
{_, _, _, list_renamed, _} = read.("Elixir.List.etf")
tampered = {md5, defined, binary, list_renamed, origins}
File.write!(Path.join(directory, "Elixir.Keyword.etf"), :erlang.term_to_binary(tampered, [:deterministic]))
