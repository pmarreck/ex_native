defmodule NativeUpstreamFloorDiv do
  def main do
    argument = if System.argv() == ["integer"], do: -13, else: 2.0

    try do
      IO.puts(Integer.floor_div(argument, divisor()))
    rescue
      ArithmeticError -> IO.puts("ArithmeticError")
    end
  end

  defp divisor do
    IO.puts("evaluated divisor")
    4
  end
end
