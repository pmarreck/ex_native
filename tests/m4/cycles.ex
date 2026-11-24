defmodule NativeTailCycles do
  def main do
    input = List.first(System.argv(), "10000000")
    count = String.to_integer(input)
    IO.puts(sum_steps(count, 0))
    IO.puts(even(count))
    IO.puts(odd(count))
    IO.puts(first(count, input))
  end

  defp sum_steps(0, total), do: total
  defp sum_steps(count, total), do: sum_steps(count - 1, total + 1)

  defp even(0), do: true
  defp even(count), do: odd(count - 1)

  defp odd(0), do: false
  defp odd(count), do: even(count - 1)

  @spec first(integer(), binary()) :: integer()
  defp first(0, data), do: byte_size(data)
  defp first(count, data), do: second(count - 1, data, :active)

  @spec second(integer(), binary(), atom()) :: integer()
  defp second(0, data, :active), do: byte_size(data) + 1
  defp second(count, data, :active), do: first(count - 1, data)

  def inferred_conditionals do
    IO.puts(if_loop(200))
    IO.puts(cond_loop(200))
    IO.puts(with_loop(200))
    IO.puts(repeat_value(200, "binary payload"))
    IO.puts(repeat_value(200, :atom_payload))
  end

  defp if_loop(count) do
    if count === 0, do: "if", else: if_loop(count - 1)
  end

  defp cond_loop(count) do
    cond do
      count > 0 -> cond_loop(count - 1)
      true -> "cond"
    end
  end

  defp with_loop(0), do: "with"
  defp with_loop(count) do
    with :ok <- :ok, do: with_loop(count - 1)
  end

  defp repeat_value(0, value), do: value
  defp repeat_value(count, value), do: repeat_value(count - 1, value)

  def indirect do
    count = String.to_integer(List.first(System.argv(), "10000000"))
    IO.puts(callback_loop(count, &callback_loop/2))
  end

  defp callback_loop(0, _callback), do: :finished
  defp callback_loop(count, callback), do: callback.(count - 1, callback)

  def nontail, do: retained(5)

  @spec retained(integer()) :: integer()
  defp retained(0), do: 0
  defp retained(count), do: retained(count - 1) + 1
end
