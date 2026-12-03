# Compare raw Erlang failures for malformed encoded bytes. Both alphabets
# share the same byte-quantum state machine after digit recognition.
defmodule :exnative_bif do
  def argument_error(""), do: :erlang.error(:badarg)
end

defmodule Base64Malformed do
  def check(candidate) do
    checks = compare(candidate, [<<?A>>, <<?=>>, <<?!>>, <<?\s>>], 5) +
      compare(candidate, [<<?A>>, <<?=>>, <<?!>>], 8)
    IO.puts("base64: #{checks} malformed-input results and raw reasons agree")
  end

  defp compare(candidate, symbols, limit) do
    input = Enum.reduce(1..limit, [<<>>], fn _, previous ->
      previous ++ for(bytes <- previous, symbol <- symbols, do: bytes <> symbol)
    end) |> Enum.uniq()

    names = [:decode, :mime_decode]
    options = [%{padding: true}, %{padding: false}]
    for bytes <- input, name <- names, opts <- options do
      expected = outcome(:base64, name, [bytes, opts])
      actual = outcome(candidate, name, [bytes, opts])
      unless actual === expected do
        raise "base64 #{name} #{inspect(bytes)} #{inspect(opts)} expected #{inspect(expected)}, got #{inspect(actual)}"
      end
    end
    length(input) * length(names) * length(options)
  end

  defp outcome(module, name, args) do
    try do
      {:returned, apply(module, name, args)}
    catch
      kind, reason -> {kind, reason}
    end
  end
end

[frontend] = System.argv()
[{candidate, _binary}] = Code.compile_file(Path.join(frontend, "stdlib/erlang/base64.ex"))
Base64Malformed.check(candidate)
