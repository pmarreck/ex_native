defmodule ExNativePrimeJob do
  @compile {:no_warn_undefined, ExNative.ETF}

  def main, do: ExNative.ETF.serve_int64(&count/1)

  def count(limit) when limit < 2, do: 0
  def count(limit), do: count_odd(3, limit, 1)

  defp count_odd(candidate, limit, total) when candidate > limit, do: total
  defp count_odd(candidate, limit, total) do
    next = case prime?(candidate, 3) do
      true -> total + 1
      false -> total
    end
    count_odd(candidate + 2, limit, next)
  end

  defp prime?(number, divisor) when divisor > div(number, divisor), do: true
  defp prime?(number, divisor) when rem(number, divisor) == 0, do: false
  defp prime?(number, divisor), do: prime?(number, divisor + 2)
end
