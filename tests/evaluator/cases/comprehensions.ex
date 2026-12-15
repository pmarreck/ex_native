# for: generators over lists and maps, patterns and guards that skip,
# filters, nested generators, uniq, into a list, a map and a binary,
# reduce, and what a comprehension raises.
defmodule EvalCase.ForLists do
  def run do
    list = id([1, 2, 3, 4])

    [
      for(x <- list, do: x * 2),
      for(x <- list, rem(x, 2) == 0, do: x),
      for(x <- [1, nil, false, 2], x, do: x),
      for(x <- list, y <- [:a, :b], x < 3, do: {x, y}),
      for({:ok, value} <- [{:ok, 1}, :error, {:ok, 2}], do: value),
      for(x when x > 2 <- list, do: x),
      for(x <- [1, 2, 1, 3, 2], uniq: true, do: x),
      for(x <- list, into: [0], do: x),
      for(x <- list, into: %{}, do: {x, x * x}),
      for(x <- ["a", "b"], into: "<", do: x),
      for(x <- list, reduce: 0, do: (acc -> acc + x)),
      for(x <- list, reduce: {0, []}, do: ({sum, seen} -> {sum + x, [x | seen]})),
      for(x <- list, y <- [x], x > 2, do: x + y),
      statement(list)
    ]
  end

  defp statement(list) do
    for x <- list, do: x
    :done
  end

  defp id(x), do: x
end

defmodule EvalCase.ForMaps do
  def run do
    [
      for({key, value} <- id(%{3 => :c, 1 => :a, 2 => :b}), do: {value, key}),
      for({key, _} <- id(%{"b" => 1, "a" => 2, {1, 2} => 3, [1] => 4}), do: key),
      for({_, value} <- id(%{}), do: value)
    ]
  end

  defp id(x), do: x
end

defmodule EvalCase.ForRaises do
  def run do
    [
      caught(fn -> for(x <- id([1, 2]), reduce: id(:acc), do: (n when is_integer(n) -> n + x)) end),
      caught(fn -> for(x <- id(:not_enumerable), do: x) end),
      caught(fn -> for(x <- id({1, 2}), do: x) end),
      caught(fn -> for(x <- id([1, :a]), do: x + 1) end)
    ]
  end

  defp caught(fun) do
    try do
      fun.()
    catch
      kind, reason -> {kind, reason}
    end
  end

  defp id(x), do: x
end
