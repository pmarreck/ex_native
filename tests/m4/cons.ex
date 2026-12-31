defmodule ConsLoop do
  # The two construction sites have different numbers of heads. The
  # skipped items do not count as waiting callers when a later head fails.
  defp collect([-1 | tail]), do: collect(tail)
  defp collect([0 | tail]), do: [10 | collect(tail)]
  defp collect([h | tail]) do
    item = checked(h)
    [item, h | collect(tail)]
  end
  defp collect([]), do: [42]

  defp checked(-2), do: raise(ArgumentError, "bad head")
  defp checked(n), do: n + 1

  defp failure do
    IO.inspect(collect([0, -1, 1, -1, -2]))
  rescue
    ArgumentError ->
      for {__MODULE__, name, arity, info} <- __STACKTRACE__ do
        IO.inspect({name, arity, info[:line]})
      end
  end

  defp head(h) do
    IO.inspect({:head, h})
    h
  end

  defp argument(tail) do
    IO.inspect({:argument, length(tail)})
    tail
  end

  defp ordered([h | tail]), do: [head(h) | ordered(argument(tail))]
  defp ordered([]), do: []

  defp copy([h | tail], flag), do: [h | copy(tail, flag)]
  defp copy([], true), do: "end"
  defp copy([], false), do: []

  defp escape([h | tail]), do: [escape(h) | escape(tail)]
  defp escape([]), do: []
  defp escape(?<), do: "&lt;"
  defp escape(other), do: other

  # Read the stack before unwinding. Each waiting list construction
  # contributes its own call site, but a skipped item contributes none.
  defp rescued(h) do
    checked(h)
  rescue
    ArgumentError ->
      for {__MODULE__, name, arity, info} <- __STACKTRACE__ do
        IO.inspect({name, arity, info[:line]})
      end
      9
  end

  defp live([]), do: []
  defp live([-1 | tail]), do: live(tail)
  defp live([0 | tail]), do: [10 | live(tail)]
  defp live([h | tail]) do
    item = rescued(h)
    [item | live(tail)]
  end

  def main do
    n = 300_000 + length(System.argv())
    IO.inspect(ordered([1, 2]))
    IO.inspect(collect([0, 1, -1, 0, 2]))
    IO.inspect(length(collect([0 | List.duplicate(1, n)])))
    flag = length(System.argv()) == 0
    IO.inspect(copy([1, 2], flag))
    IO.inspect(copy([1, 2], not flag))
    data = List.duplicate(?<, n)
    IO.inspect(:erlang.iolist_size(copy(data, flag)))
    IO.inspect(:erlang.iolist_size(copy(data, not flag)))
    IO.inspect(:erlang.iolist_size(escape([[?<] | data])))
    IO.inspect(live([0, -1, 1, -1, -2, 3]))
    IO.inspect(length(live(List.duplicate(1, n))))
    IO.inspect(level5(3 + length(System.argv())))
    failure()
  end

  # The last unwound call and the newest active call share a site.
  defp recur(0), do: raise(ArgumentError, "bad")
  defp recur(n) do
    recur(n - 1)
  rescue
    ArgumentError ->
      for {__MODULE__, name, arity, info} <- __STACKTRACE__, do: IO.inspect({name, arity, info[:line]})
      7
  end
  defp level1(n), do: 1 + recur(n)
  defp level2(n), do: 1 + level1(n)
  defp level3(n), do: 1 + level2(n)
  defp level4(n), do: 1 + level3(n)
  defp level5(n), do: 1 + level4(n)
end
