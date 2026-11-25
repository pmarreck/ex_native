defmodule NativeTupleFrames do
  def main do
    {word, {first, second, third}} =
      case System.argv() do
        [word] -> {word, triple(word)}
        ["bound", word] -> {word, bound_triple(word)}
      end

    report(first, word)
    report(second, word)
    report(third, word)
  end

  defp triple(word), do: {fn -> raise(word) end, fn -> raise(word) end, fn -> raise(word) end}

  defp bound_triple(word), do: (a = fn -> raise(word) end; b = fn -> raise(word) end; c = fn -> raise(word) end; alias_a = a; {c, alias_a, b})

  defp report(callback, word) do
    {pid, ref} = spawn_monitor(callback)

    receive do
      {:DOWN, ^ref, :process, ^pid,
       {%RuntimeError{message: ^word}, [{__MODULE__, name, 1, [file: _, line: line, error_info: _]}]}}
      when is_integer(line) ->
        IO.puts(name)
        IO.puts(line)
    after
      1000 -> raise "missing the tuple closure exit"
    end
  end
end
