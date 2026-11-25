defmodule NativeFunctionClause do
  def monitor_clause do
    [mode, value] = System.argv()

    {pid, reference} =
      case mode do
        "direct" -> spawn_monitor(__MODULE__, :choose, [value, {1, :data}])
        "wrapped" -> spawn_monitor(__MODULE__, :wrapped, [value])
      end

    receive do
      {:DOWN, ^reference, :process, ^pid,
       {:function_clause, [{__MODULE__, :choose, [^value, {1, :data}], [file: _, line: line]} | callers]}}
      when is_integer(line) ->
        IO.puts("choose")
        IO.puts(line)
        Enum.each(callers, &print_caller/1)

      {:DOWN, ^reference, :process, ^pid, :normal} ->
        IO.puts("normal")
    after
      3000 -> raise("missing function clause reason")
    end
  end

  def choose("known", _), do: :found
  def choose(value, _) when byte_size(value) == 2, do: :two

  def wrapped(value) do
    result = choose(value, {1, :data})
    IO.puts(result)
  end

  defp print_caller({__MODULE__, :wrapped, 1, [file: _, line: line]}) when is_integer(line) do
    IO.puts("wrapped")
    IO.puts(line)
  end
end
