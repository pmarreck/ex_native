defmodule NativeUpstreamFloorDiv do
  def main do
    argument = if System.argv() == ["integer"], do: -13, else: 2.0

    try do
      IO.puts(Integer.floor_div(argument, divisor()))
    rescue
      ArithmeticError -> IO.puts("ArithmeticError")
    end

    try do
      IO.puts(Integer.ceil_div(argument, divisor()))
    rescue
      ArithmeticError -> IO.puts("ArithmeticError")
    end

    IO.puts(Integer.ceil_div(-9_223_372_036_854_775_808, -1))
    IO.puts(Integer.ceil_div(30_000_000_000_000_000_000, 13))
    IO.puts(Integer.ceil_div(-30_000_000_000_000_000_000, 13))
    IO.puts(Integer.ceil_div(30_000_000_000_000_000_000, -13))
    IO.puts(Integer.ceil_div(-30_000_000_000_000_000_000, -13))

    try do
      IO.puts(Integer.to_string(argument, invalid_base()))
    rescue
      error in ArgumentError -> IO.puts(error.message)
    end
  end

  defp divisor do
    IO.puts("evaluated divisor")
    4
  end

  defp invalid_base do
    IO.puts("evaluated base")
    40
  end
end

defmodule NativeIntegerPrefix do
  def main do
    mode = List.first(System.argv())

    source =
      case mode do
        "bad-input" -> :invalid
        "bad-both" -> :invalid
        "wide" -> "-Z1y2X3w4V5u6T7s8R9q0P1" <> <<255, 0>>
        "byte-rest" -> "101" <> <<255, 0>>
        "bad-text" -> "+-42"
        _ -> "1a."
      end

    base =
      case mode do
        "bad-base" -> "base"
        "bad-both" -> :bad
        "float-base" -> 10.0
        "huge-base" -> 18446744073709551616
        "wide" -> 36
        "byte-rest" -> 2
        _ -> 16
      end

    try do
      case Integer.parse(mark("text evaluated", source), mark("base evaluated", base)) do
        :error ->
          IO.puts("error")

        {integer, rest} ->
          IO.puts(integer)
          IO.puts(inspect(rest))
      end
    rescue
      ArgumentError -> IO.puts("ArgumentError")
      FunctionClauseError -> IO.puts("FunctionClauseError")
    end

    try do
      Integer.parse("1", base)
      :ok
    rescue
      error in ArgumentError -> IO.puts(Exception.message(error))
    end
  end

  def default_small do
    {number, rest} = Integer.parse("-42rest")
    IO.puts(number)
    IO.puts(rest)
  end

  defp mark(label, value) do
    IO.puts(label)
    value
  end
end
