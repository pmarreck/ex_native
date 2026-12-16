# Integers of any size: arithmetic that crosses 64 bits both ways,
# division and remainder, literals and patterns, comparisons with floats,
# conversions, and arithmetic shifts and powers.
defmodule EvalCase.BigArithmetic do
  def run do
    max = id(9_223_372_036_854_775_807)
    min = id(-9_223_372_036_854_775_808)
    two64 = id(4_294_967_296) * id(4_294_967_296)
    huge = two64 * two64 * id(3) + id(7)

    [
      max + 1,
      min - 1,
      -min,
      max * max,
      max + 1 - 1,
      two64,
      huge,
      div(huge, two64),
      rem(huge, two64),
      div(-huge, two64),
      rem(-huge, two64),
      div(huge, -7),
      rem(huge, -7),
      abs(-huge),
      huge - huge,
      :erlang.band(huge, max),
      :erlang.band(-huge, -two64),
      :erlang.bor(-two64, max),
      :erlang.bor(huge, -1),
      :erlang.bxor(-huge, two64),
      :erlang.bxor(huge, huge),
      :erlang.bnot(min),
      :erlang.bnot(huge),
      :erlang.bnot(-two64),
      huge / two64,
      :erlang.integer_to_binary(-huge),
      123_456_789_012_345_678_901_234_567_890 * 2,
      :erlang.element(div(huge, huge), {:a, :b, :c})
    ]
  end

  defp id(x), do: x
end

defmodule EvalCase.BigCompare do
  def run do
    two64 = id(18_446_744_073_709_551_616)

    [
      two64 == 18_446_744_073_709_551_616.0,
      two64 === 18_446_744_073_709_551_616.0,
      two64 < 18_446_744_073_709_551_616.5e0 + 4096.0,
      two64 > 1.0e19,
      -two64 < -1.0e19,
      id(9_007_199_254_740_993) == 9_007_199_254_740_992.0,
      id(9_007_199_254_740_993) > 9_007_199_254_740_992.0,
      two64 > id(9_223_372_036_854_775_807),
      max(two64, 1.0e30),
      min(-two64, -1),
      matches(two64),
      matches(two64 + 1),
      :erlang.map_get(18_446_744_073_709_551_616, %{two64 => :big})
    ]
  end

  defp matches(18_446_744_073_709_551_616), do: :big
  defp matches(_), do: :other

  defp id(x), do: x
end

defmodule EvalCase.BigConversions do
  def run do
    [
      trunc(id(1.0e20)),
      round(id(-2.5e19)),
      floor(id(1.5e19)),
      ceil(id(-1.5e19)),
      :erlang.float(id(18_446_744_073_709_551_616)),
      :erlang.float(id(18_446_744_073_709_551_615)),
      trunc(id(18_446_744_073_709_551_616)),
      is_integer(id(18_446_744_073_709_551_616)),
      is_number(id(-18_446_744_073_709_551_616))
    ]
  end

  defp id(x), do: x
end

defmodule EvalCase.BigRaises do
  def run do
    [
      caught(fn -> div(id(18_446_744_073_709_551_616), 0) end),
      caught(fn -> rem(id(18_446_744_073_709_551_616), id(0)) end),
      caught(fn -> id(18_446_744_073_709_551_616) + :a end),
      caught(fn -> div(id(18_446_744_073_709_551_616), 1.0) end)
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

defmodule EvalCase.BigShiftsAndPowers do
  def run do
    [
      :erlang.bsl(id(1), 70),
      :erlang.bsl(id(5), -1),
      :erlang.bsl(id(-3), 64),
      :erlang.bsr(id(-1024), 3),
      :erlang.bsr(id(-1025), 3),
      :erlang.bsr(id(-1), 1000),
      :erlang.bsr(id(5), 1000),
      :erlang.bsr(id(0xFFFFFFFFFFFFFFFFFFFF), 4),
      :erlang.bsr(id(-0xFFFFFFFFFFFFFFFFFFFF), 4),
      id(2) ** 10,
      id(2) ** 100,
      id(-3) ** 41,
      id(0) ** 0,
      id(-1) ** 7,
      caught(fn -> :erlang.bsl(id(1.0), 2) end),
      caught(fn -> :erlang.bsr(id(1), id(:a)) end)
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
