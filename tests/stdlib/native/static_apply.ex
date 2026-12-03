defmodule NativeStaticApplyContract do
  def main do
    IO.inspect(:erlang.apply(__MODULE__, :increment, [41]))
    IO.inspect(Kernel.apply(__MODULE__, :format_pair, [7, "ready"]))
    IO.inspect(for count <- [1, 2, 3], do: dispatch(__MODULE__, :choose, args(count)))
    IO.inspect(dispatch(__MODULE__, :increment, :invalid))
    IO.inspect(dispatch(__MODULE__, :increment, [1 | :invalid]))
    {elapsed, value} = :timer.tc(__MODULE__, :increment, [41], :microsecond)
    IO.inspect({elapsed >= 0, value})
  end

  def increment(value), do: value + 1
  def unresolved do
    [name] = System.argv()
    target = List.to_existing_atom(String.to_charlist(name))
    :erlang.apply(target, :increment, [41])
  end

  def format_pair(number, word), do: {number, word}
  def choose(a), do: a
  def choose(a, b), do: {a, b}

  defp args(size), do: :lists.duplicate(size, 7)

  defp dispatch(module, function, args) do
    :erlang.apply(module, function, args)
  rescue
    UndefinedFunctionError -> :missing_arity
    error in ArgumentError -> Exception.message(error)
  end
end
