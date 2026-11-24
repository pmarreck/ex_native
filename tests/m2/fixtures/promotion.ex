defmodule PromotedIntegers do
  @huge 340282366920938463463374607431768211456

  def main do
    IO.puts(add(9223372036854775807, 1))
    IO.puts(subtract(-9223372036854775808, 1))
    IO.puts(multiply(3037000500, 3037000500))
    IO.puts(negate(-9223372036854775808))
    IO.puts(abs(-9223372036854775808))
    IO.puts(div(-9223372036854775808, -1))
    IO.puts(rem(-9223372036854775808, -1))
    IO.puts(subtract(add(9223372036854775807, 1), 2))
    IO.puts(@huge)
    IO.puts(add(@huge, @huge))
    IO.puts(subtract(-@huge, @huge))
    IO.puts(multiply(@huge, -3))
    IO.puts(div(@huge, -3))
    IO.puts(rem(-@huge, 3))
    IO.puts(Integer.floor_div(@huge, -3))
    IO.puts(Integer.floor_div(-@huge, -3))
    IO.puts(Integer.mod(@huge, -3))
    IO.puts(Integer.mod(-@huge, 3))
    IO.puts(@huge == 3.402823669209385e38)
    IO.puts(@huge === 3.402823669209385e38)
    IO.puts(add(@huge, 1) > 3.402823669209385e38)
    IO.puts(-3.402823669209385e38 > subtract(-@huge, 1))
    IO.puts(1.7976931348623157e308 > @huge)
    IO.puts(add(@huge, @huge) === multiply(@huge, 2))
    IO.puts(Map.get(%{add(@huge, 1) => :large, 1 => :small}, add(1, @huge)))
    IO.puts(Map.get(%{1 => :demoted}, subtract(add(@huge, 1), @huge)))
    IO.puts({:number, [@huge]} == {:number, [3.402823669209385e38]})
    IO.puts({:number, [add(@huge, 1)]} == {:number, [3.402823669209385e38]})
  end

  defp add(a, b), do: a + b
  defp subtract(a, b), do: a - b
  defp multiply(a, b), do: a * b
  defp negate(a), do: -a
end
