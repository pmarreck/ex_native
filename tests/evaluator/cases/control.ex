# Patterns, case, cond, guards and functions of several clauses that call
# themselves and each other.
defmodule EvalCase.Patterns do
  def run do
    {a, [b | rest]} = {1, [2, 3, 4]}
    %{key: value} = %{key: :found, other: 0}
    x = 5
    ^x = 5
    [first, first] = [:same, :same]
    {a, b, rest, value, first, [classify(0), classify(-2), classify(3.5), classify(:other)]}
  end

  defp classify(n) when is_number(n) do
    cond do
      n > 0 -> :positive
      n < 0 -> :negative
      true -> :zero
    end
  end

  defp classify(_), do: :other
end

defmodule EvalCase.Recursion do
  def run, do: {sum([1, 2, 3, 4]), fib(15), count(:a, [:a, :b, :a]), reverse([1, 2, 3], [])}

  defp sum([]), do: 0
  defp sum([head | tail]), do: head + sum(tail)

  defp fib(0), do: 0
  defp fib(1), do: 1
  defp fib(n), do: fib(n - 1) + fib(n - 2)

  defp count(_, []), do: 0
  defp count(x, [x | rest]), do: 1 + count(x, rest)
  defp count(x, [_ | rest]), do: count(x, rest)

  defp reverse([], acc), do: acc
  defp reverse([h | t], acc), do: reverse(t, [h | acc])
end

defmodule EvalCase.Case do
  def run do
    for_each = fn value ->
      case value do
        {:ok, result} when is_integer(result) -> {:int, result}
        {:ok, result} -> {:other, result}
        [_ | _] = list -> {:list, length(list)}
        %{type: type} -> type
        _ -> :unknown
      end
    end

    [for_each.({:ok, 1}), for_each.({:ok, "x"}), for_each.([1, 2]), for_each.(%{type: :map}), for_each.(nil)]
  end
end
