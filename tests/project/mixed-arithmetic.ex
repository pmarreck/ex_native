defmodule IntegerOperands do
  def run do
    IO.inspect(evaluate(7, 2))
    IO.inspect(evaluate(:invalid, 2))
    IO.inspect(evaluate(1.0, 2))
    IO.inspect(evaluate(7, 2.0))
    IO.inspect(evaluate(-7, 0))
    IO.inspect(mixed(true))
    IO.inspect(mixed(false))
    IO.inspect(mixed(:invalid))
  end

  defp mixed(flag) do
    value = case flag do
      true -> 7
      false -> 7.0
      _ -> :bad
    end
    evaluate(value, 3)
  end

  defp evaluate(left, right) do
    quotient =
      try do
        div(left, right)
      rescue
        ArithmeticError -> :invalid
      end

    remainder =
      try do
        rem(left, right)
      catch
        :error, :badarith -> :invalid
      end

    {quotient, remainder, guarded(left, right)}
  end

  defp guarded(left, right) when rem(left, right) == 1, do: :one
  defp guarded(_, _), do: :other
end

defmodule MixedArithmetic do
  def run do
    calculate(true, true)
    calculate(true, false)
    calculate(false, true)
    calculate(false, false)
    partial(:int)
    partial(:float)
    partial(:bad)
    IO.inspect(:lists.sum([9_007_199_254_740_993, -9_007_199_254_740_992, 0.25]))
  end

  defp calculate(a, b) do
    left = if a, do: 13, else: 2.5
    right = if b, do: 4, else: 0.5
    IO.inspect({left + right, left - right, left * right, left / right, -left, +right})
  end

  defp partial(which) do
    value = case which do
      :int -> 2
      :float -> 1.25
      _ -> :bad
    end

    try do
      IO.inspect({observe(:left, value) * observe(:right, 4), positive(value)})
    rescue
      ArithmeticError -> IO.inspect({:invalid, positive(value)})
    end
  end

  defp observe(tag, value) do
    IO.inspect(tag)
    value
  end

  defp positive(value) when value * 2 > 0, do: true
  defp positive(_), do: false
end

defmodule ArithmeticCases do
  def run do
    IntegerOperands.run()
    MixedArithmetic.run()
  end
end
