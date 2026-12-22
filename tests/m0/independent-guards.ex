defmodule GuardCoverage do
  def main do
    for value <- [1, [2], :other] do
      IO.inspect({same(value), separate(value), distinct(value, :no), narrower(value)})
    end
    :ok
  end
  defp same(x) when :erlang.orelse(is_integer(x), is_list(x)), do: :accepted
  defp same(_), do: :other
  defp separate(x) do
    partial(x)
  catch
    :error, :function_clause -> :clause
  end
  defp partial(x) when is_integer(x), do: :integer
  defp partial(x) when is_list(x), do: :list
  defp distinct(x, y) when :erlang.orelse(is_integer(x), is_list(y)), do: :accepted
  defp distinct(_, _), do: :other
  defp narrower(x) when is_integer(x), do: :integer
  defp narrower(x) when :erlang.andalso(is_list(x), x == []), do: :empty
  defp narrower(_), do: :other
end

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
    GuardCoverage.main()
    IO.inspect(Keyword.get(["ignored", {:answer, 42}, {:answer, 99}], :answer))
    IO.inspect(Keyword.get([:ignored, 7, "ignored"], :absent, :fallback))
    IO.inspect(Keyword.get([[1], %{}, {}, {:answer, 1}], :answer))
    IO.inspect(Keyword.get([[2], %{}, {}], :answer, :fallback))
    for flag <- [true, false] do
      IO.inspect(Keyword.get([if(flag, do: :a, else: {:answer, 2})], :answer))
    end
    IO.inspect({choose(9), choose(10), below(12, 13)})
    IO.inspect({test(0), test(-1), GuardProvider.interval(1, 2), GuardProvider.interval(3, 2, 4)})
    IO.inspect({GuardProvider.repeated(1, 1), GuardProvider.repeated(0, 0), GuardProvider.kept()})
    IO.inspect({GuardProvider.add(4), GuardProvider.add(4, 2)})
    IO.inspect(below(IO.inspect(7)))
    IO.inspect(twice(IO.inspect(1)))
    IO.inspect(same(1))
  end
end
