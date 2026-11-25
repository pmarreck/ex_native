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
