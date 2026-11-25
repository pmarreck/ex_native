defmodule NativeBadBoolean do
  def rescue_bindings do
    [operator, value] = System.argv()

    try do
      IO.puts(perform(operator, value))
    rescue
      error in BadBooleanError ->
        IO.puts(error.operator)
        IO.puts(error.term === {:payload, value})
        IO.puts(inspect(error))
    end
  end

  def main do
    [operator, value] = System.argv()
    {pid, monitor} = spawn_monitor(__MODULE__, :perform, [operator, value])

    receive do
      {:DOWN, ^monitor, :process, ^pid, {{:badbool, op, {:payload, ^value}}, frames}} ->
        IO.puts(op)
        Enum.each(frames, &print_frame/1)

      {:DOWN, ^monitor, :process, ^pid, reason} when is_atom(reason) ->
        IO.puts(reason)
    after
      3_000 -> raise "missing bad boolean failure"
    end
  end

  def perform("and", value), do: term(value) and false
  def perform("or", value), do: term(value) or true

  defp term("on"), do: true
  defp term("off"), do: false
  defp term(value), do: {:payload, value}

  defp print_frame({__MODULE__, function, arity, [file: file, line: line]})
       when is_integer(arity) and is_list(file) and is_integer(line) do
    IO.puts(function)
    IO.puts(arity)
    IO.puts(List.to_string(file))
    IO.puts(line)
  end
end
