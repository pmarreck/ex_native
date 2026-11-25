defmodule NativeTailParity do
  def even(0), do: true
  def even(count), do: NativeTailParityPeer.odd(count - 1)
end

defmodule NativeTailParityPeer do
  def odd(0), do: false
  def odd(count), do: NativeTailParity.even(count - 1)
end

defmodule NativeTailCycles do
  def main do
    input = List.first(System.argv(), "10000000")
    count = String.to_integer(input)
    IO.puts(sum_steps(count, 0))
    IO.puts(NativeTailParity.even(count))
    IO.puts(NativeTailParityPeer.odd(count))
    IO.puts(first(count, input))
  end

  defp sum_steps(0, total), do: total
  defp sum_steps(count, total), do: sum_steps(count - 1, total + 1)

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

  def indirect_choice do
    label = List.first(System.argv(), "left payload")

    callback =
      if label === "right" do
        fn count, again -> chosen_right(count, again, label) end
      else
        fn count, again -> chosen_left(count, again, label) end
      end

    IO.puts(chosen_left(10_000_000, callback, label))
  end

  defp chosen_left(0, _callback, label), do: label
  defp chosen_left(count, callback, _label), do: callback.(count - 1, callback)

  defp chosen_right(0, _callback, "right"), do: "right choice"
  defp chosen_right(count, callback, _label), do: callback.(count - 1, callback)

  @buffer "retained payload verifies ownership across an allocating tail loop"

  def replace_state do
    count = String.to_integer(List.first(System.argv(), "2000000"))
    IO.puts(replace_buffer(count, <<0::64, @buffer>>))
  end

  defp replace_buffer(0, <<header::64, @buffer>>), do: header
  defp replace_buffer(count, _previous), do: replace_buffer(count - 1, <<count::64, @buffer>>)

  def changing_layout do
    count = String.to_integer(List.first(System.argv(), "10000000"))
    IO.puts(alternating_layout(count, :start))
  end

  defp alternating_layout(0, :start), do: "atom state"
  defp alternating_layout(0, {:payload, text}), do: text
  defp alternating_layout(count, :start), do: alternating_layout(count - 1, {:payload, "tuple state"})
  defp alternating_layout(count, {:payload, _text}), do: alternating_layout(count - 1, :start)

  def changing_nontail, do: retained_layout(2, :start)

  defp retained_layout(0, _state), do: 0
  defp retained_layout(count, :start), do: retained_layout(count - 1, {:payload, 1}) + 1
  defp retained_layout(count, {:payload, _number}), do: retained_layout(count - 1, :start) + 1

  defp callback_loop(0, _callback), do: :finished
  defp callback_loop(count, callback), do: callback.(count - 1, callback)

  def nontail, do: retained(5)

  @spec retained(integer()) :: integer()
  defp retained(0), do: 0
  defp retained(count), do: retained(count - 1) + 1

  def nontail_entry do
    IO.puts(nontail())
    IO.puts(changing_nontail())
    IO.puts(retained_integer(3))
    IO.puts(mixed(12, :tail))
    IO.puts(mixed(12, :retain))
  end

  @spec retained_integer(integer()) :: integer()
  defp retained_integer(0), do: 0
  defp retained_integer(count) do
    {value} = retained_tuple(count - 1)
    value + 1
  end

  @spec retained_tuple(integer()) :: {integer()}
  defp retained_tuple(count), do: {retained_integer(count)}

  defp mixed(0, _mode), do: 0
  defp mixed(count, :tail), do: mixed(count - 1, :tail)
  defp mixed(count, :retain), do: mixed(count - 1, :retain) + 1
end

defmodule NativeTailResults do
  def main do
    [count] = System.argv()
    count = String.to_integer(count)
    IO.puts(first(count))
    IO.puts(second(count))
  end

  defp first(0), do: :stop
  defp first(count), do: second(count - 1)

  defp second(0), do: 0

  defp second(count) do
    _ = first(0)
    if count > 2, do: second(count - 1), else: count
  end
end
