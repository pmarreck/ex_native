# Runs the parser oracle (oracle.exs) with pinned Elixir's tokenizer,
# elixir_tokenizer and elixir_interpolation, instrumented by :cover, and
# writes to LINES every executable line of the two with how many times the
# oracle's recordings ran it, `MODULE<TAB>LINE<TAB>CALLS`, so that the
# lines no input of the corpus runs are found (tests/parser/tokenizer-unrun.lua).
# The recordings are the oracle's own, made by its own code; the oracle's
# source is parsed before the tokenizer is instrumented, so that only the
# recorded inputs count. It runs only in tests; nothing it produces ships.
#
#   elixir oracle_cover.exs LINES ORACLE OUT NAME=DIR [NAME=DIR ...]
#
# ORACLE is the path of oracle.exs; OUT and the corpora are its arguments.
case System.argv() do
  [lines, oracle, _out, _corpus | _] = argv ->
    modules = [:elixir_tokenizer, :elixir_interpolation]
    quoted = oracle |> File.read!() |> Code.string_to_quoted!(file: oracle)
    {:ok, _} = :cover.start()
    for module <- modules, do: {:ok, ^module} = :cover.compile_beam(module)
    System.argv(Enum.drop(argv, 2))
    Code.eval_quoted(quoted, [], file: oracle)

    rows =
      for module <- modules,
          {:ok, calls} = :cover.analyse(module, :calls, :line),
          {{^module, line}, count} <- Enum.sort(calls),
          line > 0,
          do: [Atom.to_string(module), ?\t, Integer.to_string(line), ?\t, Integer.to_string(count), ?\n]

    File.write!(lines, rows)

  _ ->
    IO.puts(:stderr, "usage: elixir oracle_cover.exs LINES ORACLE OUT NAME=DIR [NAME=DIR ...]")
    System.halt(2)
end
