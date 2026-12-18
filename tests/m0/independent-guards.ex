defmodule GuardProvider do
  defguard interval(value, low \\ -1, high \\ 3) when low < value and value < high
  defguard repeated(x, x) when x > 0
  defguardp discard(_, _) when true
  def kept, do: discard(1, 2)
  defmacro add(x, n \\ 3), do: quote(do: unquote(x) + unquote(n))
end

defmodule GuardClient do
  require GuardProvider
  defguardp same(x, x \\ 1) when x > 0
  defmacrop twice(e), do: quote(do: GuardProvider.repeated(unquote(e), unquote(e)))
  defguardp below(value, limit \\ 10) when is_integer(value) and value < limit
  defp choose(x) when below(x), do: :low
  defp choose(_), do: :high
  defp test(x) when GuardProvider.interval(x), do: true
  defp test(_), do: false

  def main do
    IO.inspect({choose(9), choose(10), below(12, 13)})
    IO.inspect({test(0), test(-1), GuardProvider.interval(1, 2), GuardProvider.interval(3, 2, 4)})
    IO.inspect({GuardProvider.repeated(1, 1), GuardProvider.repeated(0, 0), GuardProvider.kept()})
    IO.inspect({GuardProvider.add(4), GuardProvider.add(4, 2)})
    IO.inspect(below(IO.inspect(7)))
    IO.inspect(twice(IO.inspect(1)))
    IO.inspect(same(1))
  end
end
