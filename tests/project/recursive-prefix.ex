defmodule RecursivePrefix do
  defp prepend([], suffix), do: suffix
  defp prepend([point | points], suffix), do: [point | prepend(points, suffix)]

  defp choose(flag, items) do
    suffix = if flag, do: [:x | "end"], else: [1, 2]
    IO.inspect(prepend(items, suffix))
  end

  defp terminals(flag, points) do
    tail = if flag, do: [99 | "tail"], else: [:foo | :done]
    IO.inspect(prepend(points, tail))
  end

  defp grouped(flag, points) do
    tail = if flag, do: [:bar | :left], else: [99 | :right]
    IO.inspect(prepend(points, tail))
  end

  defp multiple(flag, points) do
    tail = if flag, do: prepend([:item], "end"), else: prepend([99], "end")
    IO.inspect(prepend(points, tail))
  end

  # The recursive argument grows by one cell. Its possible tails
  # include two distinct scalar types and a proper list.
  defp accumulate([], result), do: result
  defp accumulate([point | points], result), do: accumulate(points, [point | result])

  defp accumulating(choice, points) do
    tail = case choice do
      0 -> [11 | 12]
      1 -> [:x | :y]
      _ -> [:ok]
    end
    IO.inspect(accumulate(points, tail))
  end

  defp atom_tail(flag) do
    tail = if flag, do: [2 | nil], else: [3 | true]
    value = prepend([1], tail)
    IO.inspect(value)
    case value do
      [_, _ | nil] -> IO.puts("nil")
      [_, _ | true] -> IO.puts("true")
      _ -> IO.puts("unexpected")
    end
  end

  defp numeric_tail(flag) do
    tail = if flag, do: [2 | 1], else: [3 | 1.0]
    IO.inspect(prepend([1], tail))
  end

  defp tuple_tail(flag) do
    tail = if flag, do: [2 | {:t}], else: [3 | "end"]
    IO.inspect(prepend([1], tail))
  end

  def run do
    # A codepoint remainder can be a nested list or a binary.
    for input <- ["abc", [97, 98], [["xy"]], ["x", [99]], ["a" | "b"]] do
      rest = :erlang.tl(:unicode_util.cp(input))
      IO.inspect(["before", [100, 101] | rest])
      IO.inspect([:marker | rest])
    end

    tuple_tail(true)
    tuple_tail(false)
    accumulating(0, [1, 2, 3])
    accumulating(1, [1, 2, 3])
    accumulating(2, [1, 2, 3])
    atom_tail(true)
    atom_tail(false)
    numeric_tail(true)
    numeric_tail(false)
    terminals(true, [1, 2])
    terminals(false, [1, 2])
    terminals(true, [])
    terminals(false, [])
    grouped(true, [1, 2])
    grouped(false, [1, 2])
    multiple(true, [1, 2])
    multiple(false, [1, 2])
    IO.inspect(prepend([97, 98], [99 | "xyz"]))
    IO.inspect(prepend([97, 98], [99, 100 | ""]))
    IO.inspect(prepend([97, 98], [99 | :done]))
    IO.inspect(prepend([97, 98], [:foo | "xyz"]))
    IO.inspect(prepend([97, 98], [99, :foo | 1]))
    IO.inspect(prepend([97, 98], [99, 100]))
    choose(true, [42, 43])
    choose(false, [42, 43])
    choose(true, [])
    choose(false, [])
  end
end
