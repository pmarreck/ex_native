defmodule LastConversion do
  # The erlang module defines some conversions in Erlang. As the last call of a
  # function they replace its frame. Other built-ins keep it.
  def caught do
    handled(fn -> {:ok, integer("x")} end)
    handled(fn -> {:ok, radix("1", 99 + none())} end)
    handled(fn -> {:ok, chars(empty())} end)
    handled(fn -> {:ok, name("no such " <> text())} end)
    handled(fn -> {:ok, formatted(5, 99 + none())} end)
    handled(fn -> {:ok, first(empty())} end)
    handled(fn -> {:ok, kept("x")} end)
    handled(fn -> {:ok, through("x")} end)
    handled(fn -> {:ok, chosen("x", none())} end)
  end

  def watched do
    monitored(fn -> {:ok, integer("x")} end)
    monitored(fn -> {:ok, chars(empty())} end)
    monitored(fn -> {:ok, name("no such " <> text())} end)
    monitored(fn -> {:ok, first(empty())} end)
    monitored(fn -> {:ok, through("x")} end)
    monitored(fn -> integer("x") end)
  end

  def integer(text), do: String.to_integer(text)
  def radix(text, base), do: String.to_integer(text, base)
  def chars(list), do: List.to_integer(list)
  def name(text), do: String.to_existing_atom(text)
  def formatted(number, base), do: Integer.to_string(number, base)
  def first(list), do: hd(list)

  def kept(text) do
    number = String.to_integer(text)
    number + 1
  end

  def through(text) do
    number = integer(text)
    number + 1
  end

  def chosen(text, kind) do
    case kind do
      0 -> String.to_integer(text)
      _ -> kind
    end
  end

  defp handled(fun) do
    IO.inspect(fun.())
  rescue
    ArgumentError -> show(__STACKTRACE__)
  end

  defp monitored(fun) do
    {pid, reference} = spawn_monitor(fun)

    receive do
      {:DOWN, ^reference, :process, ^pid, {:badarg, stack}} -> show(stack)
      {:DOWN, ^reference, :process, ^pid, _} -> IO.puts("another reason")
    end
  end

  # The stack of a native handler ends at the function that catches, so the
  # caller of that one is not compared.
  defp show(stack) do
    IO.inspect(
      for {module, name, _, _} <- stack,
          module in [:erlang, LastConversion],
          name != :caught,
          do: name
    )
  end

  defp none, do: map_size(Map.new([]))
  defp empty, do: Map.keys(Map.new([]))
  defp text, do: if(none() == 0, do: "x", else: "1")
end
