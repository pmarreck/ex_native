defmodule NativeTailCycles do
  def main do
    input = List.first(System.argv(), "10000000")
    count = String.to_integer(input)
    IO.puts(sum_steps(count, 0))
    IO.puts(even(count))
    IO.puts(odd(count))
    IO.puts(first(count, input))
  end

  @spec sum_steps(integer(), integer()) :: integer()
  defp sum_steps(0, total), do: total
  defp sum_steps(count, total), do: sum_steps(count - 1, total + 1)

  @spec even(integer()) :: atom()
  defp even(0), do: true
  defp even(count), do: odd(count - 1)

  @spec odd(integer()) :: atom()
  defp odd(0), do: false
  defp odd(count), do: even(count - 1)

  @spec first(integer(), binary()) :: integer()
  defp first(0, data), do: byte_size(data)
  defp first(count, data), do: second(count - 1, data, :active)

  @spec second(integer(), binary(), atom()) :: integer()
  defp second(0, data, :active), do: byte_size(data) + 1
  defp second(count, data, :active), do: first(count - 1, data)

  def nontail, do: retained(5)

  @spec retained(integer()) :: integer()
  defp retained(0), do: 0
  defp retained(count), do: retained(count - 1) + 1
end
