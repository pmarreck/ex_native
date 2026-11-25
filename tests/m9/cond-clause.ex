defmodule NativeCondClause do
  def rescue_cond do
    [value] = System.argv()

    try do
      IO.puts(evaluate(value))
    rescue
      error in CondClauseError ->
        IO.puts(inspect(error))
        IO.puts(Exception.message(error))
    end
  end

  def monitor_cond do
    [mode, value] = System.argv()

    {pid, reference} =
      case mode do
        "direct" -> spawn_monitor(__MODULE__, :evaluate, [value])
        "wrapped" -> spawn_monitor(__MODULE__, :wrapped, [value])
      end

    receive do
      {:DOWN, ^reference, :process, ^pid, {:cond_clause, frames}} ->
        Enum.each(frames, &print_frame/1)
      {:DOWN, ^reference, :process, ^pid, :normal} ->
        IO.puts("normal")
    after
      3000 ->
        raise("missing cond clause exit")
    end
  end

  def evaluate(value) do
    cond do
      value == "first" -> :first
      (checked = value) == "second" -> if checked == value, do: :second
    end
  end

  def wrapped(value) do
    result = evaluate(value)
    IO.puts(result)
  end

  defp print_frame({__MODULE__, name, 1, [file: _, line: line]}) when is_integer(line) do
    IO.puts(name)
    IO.puts(line)
  end
end
