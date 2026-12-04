defmodule NativeStdlibList.Compare do
  def compare(left, right) when left < right, do: :lt
  def compare(left, right) when left > right, do: :gt
  def compare(_left, _right), do: :eq
end

defmodule NativeStdlibList do
  def main do
    endpoints()
    keys()
    positions()
    printable()
    large_stable_sort()
    conversions()
  end

  defp endpoints do
    IO.inspect({List.first([]), List.first([1 | :tail]), List.first([], :missing)})
    IO.inspect({List.last([]), List.last([1, 2]), List.last([], :missing)})
    IO.inspect({List.first!([1, 2]), List.last!([1, 2])})
    try do
      List.first!([])
    rescue
      error in ArgumentError -> IO.puts(Exception.message(error))
    end

    try do
      List.last!([])
    rescue
      error in ArgumentError -> IO.puts(Exception.message(error))
    end

    IO.inspect({List.improper?([1 | :tail]), List.improper?([1, 2])})
    IO.inspect({List.wrap(nil), List.wrap(:atom), List.wrap([1])})
    IO.inspect({List.duplicate(:value, 3), List.flatten([1, [2, [3]]]), List.flatten([[1]], [[], 2])})
    IO.inspect({List.to_string([0x61, "bc"]), List.to_charlist([0x61, "bc"])})

    IO.inspect(List.delete([1, 1.0, 2, 1.0], 1.0))
    IO.inspect(List.foldl([1, 2, 3], 0, fn item, acc -> 10 * acc + item end))
    IO.inspect(List.foldr([1, 2, 3], 0, fn item, acc -> 10 * acc + item end))
    IO.inspect({List.starts_with?([1, 2, 3], [1, 2]), List.ends_with?([1, 2, 3], [2, 3])})
    IO.inspect({List.starts_with?([1, 2, 3], [1, 3]), List.ends_with?([1, 2, 3], [1, 3])})
  end

  defp keys do
    pairs = [{:b, 1}, {:a, 2}, {:a, 3}, {:b, 4}]
    increment = fn value ->
      IO.inspect({:keymap, value})
      value + 1
    end

    IO.inspect(:lists.keymap(increment, 2, pairs))
    IO.inspect(:lists.keymap(fn value -> {:updated, value} end, 2, pairs))
    IO.inspect(:lists.keymap(fn value -> Atom.to_string(value) end, 1, pairs))
    IO.inspect(List.keydelete(pairs, :a, 0))
    IO.inspect({List.keyfind(pairs, :a, 0), List.keyfind(pairs, :c, 0)})
    IO.inspect({List.keyfind(pairs, :b, 0, :missing), List.keyfind(pairs, :c, 0, :missing)})
    IO.inspect(List.keyfind!(pairs, :a, 0))
    try do
      IO.inspect(List.keyfind!(pairs, :c, 0))
    rescue
      error in KeyError -> IO.inspect({error.key, error.term, Exception.message(error)})
    end

    IO.inspect({List.keymember?(pairs, :a, 0), List.keymember?(pairs, :c, 0)})
    IO.inspect(List.keyreplace(pairs, :a, 0, {:x, 9}))
    IO.inspect(List.keystore(pairs, :c, 0, {:c, 9}))
    IO.inspect({List.keytake(pairs, :a, 0), List.keytake(pairs, :c, 0)})
    IO.inspect(List.keysort(pairs, 0))
    IO.inspect(List.keysort(pairs, 0, :asc))
    IO.inspect(List.keysort(pairs, 0, :desc))
    IO.inspect(List.keysort(pairs, 0, fn left, right -> left >= right end))
    IO.inspect(List.keysort(pairs, 0, NativeStdlibList.Compare))
    integer_keys = [
      {10_000_000_000_000_000_000, :first},
      {1, :one},
      {-10_000_000_000_000_000_001, :negative},
      {10_000_000_000_000_000_000, :second},
      {1, :second_one}
    ]
    IO.inspect(List.keysort(integer_keys, 0))
    IO.inspect(List.keysort(integer_keys, 0, :desc))
    IO.inspect(List.keysort(integer_keys, 1))
    IO.inspect(List.keysort([{1.0, :f}, {1, :i}, {-1, :negative}], 0))
    IO.inspect(List.keysort([], 0))
  end

  defp positions do
    for count <- Range.new(0, 6) do
      list = for item <- Range.new(1, count, 1), do: item
      for index <- Range.new(-8, 8) do
        IO.inspect({
          List.delete_at(list, index),
          List.insert_at(list, index, :new),
          List.pop_at(list, index),
          List.pop_at(list, index, :missing),
          List.replace_at(list, index, :new),
          List.update_at(list, index, fn item -> {:updated, item} end)
        })
      end
    end

    for index <- [-5, -2, 0, 3] do
      IO.inspect(List.update_at([1, 2, 3], index, fn item ->
        IO.puts("updated")
        item + 10
      end))
    end
  end

  defp printable do
    for codepoint <- Range.new(-1, 128) do
      IO.inspect({codepoint, List.ascii_printable?([codepoint]),
        List.ascii_printable?([65, codepoint], 1), List.ascii_printable?([65, codepoint], 2)})
    end
    IO.inspect({List.ascii_printable?([65, :invalid]), List.ascii_printable?([65, :invalid], 1)})
    IO.inspect({List.ascii_printable?([65 | :tail]), List.ascii_printable?([65 | :tail], 1)})
    IO.inspect({List.ascii_printable?([65 | :tail], 0), List.ascii_printable?([65 | :tail], 2)})
    IO.inspect({List.ascii_printable?([], 0), List.ascii_printable?([], 2), List.ascii_printable?(String.to_charlist("hello"))})
  end

  defp large_stable_sort do
    input = for index <- Range.new(1, 64_000), do: {rem(73 * index + 11, 257), index}
    IO.inspect(sort_checksum(List.keysort(input, 0)))
    IO.inspect(sort_checksum(List.keysort(input, 0, NativeStdlibList.Compare)))
    IO.inspect(sort_checksum(List.keysort(input, 0, fn left, right -> left <= right end)))
  end

  defp sort_checksum(sorted) do
    Enum.reduce(sorted, 0, fn {key, index}, accumulator ->
      rem(33 * accumulator + 257 * key + index, 1_000_000_007)
    end)
  end

  defp conversions do
    IO.inspect({List.to_integer(String.to_charlist("+123")), List.to_integer(String.to_charlist("-0")), List.to_integer(String.to_charlist("Ff"), 16)})
    IO.inspect({List.to_integer(String.to_charlist("9223372036854775808")), List.to_integer(String.to_charlist("-9223372036854775809"))})
    IO.inspect(List.to_integer(Enum.map(String.to_charlist("12345"), &(&1 + 1))))

    for chars <- [[], String.to_charlist("+"), [49, 0], [49, 257], [49, :bad], String.to_charlist("1_000")] do
      conversion_result(fn -> List.to_integer(chars) end)
    end
    conversion_result(fn -> List.to_integer(String.to_charlist("invalid"), 37) end)

    for chars <- [
          String.to_charlist("1,0"), String.to_charlist("-0.0"), String.to_charlist("1.0e-400"), String.to_charlist("1.7976931348623157e308"),
          String.to_charlist("1.7976931348623159e308"), String.to_charlist(".5"), String.to_charlist("1.0e+"), [49, 46, 48, 0, 50],
          [49, 46, 48, 0, :bad]
        ] do
      conversion_result(fn ->
        <<bits::64>> = <<List.to_float(chars)::float-64>>
        bits
      end)
    end

    IO.inspect(List.to_tuple([conversion_operand(:first), conversion_operand(42), conversion_operand("third")]))
    IO.inspect(convert_pair([42, :tag | conversion_empty()]))
    IO.inspect(List.to_tuple(conversion_empty()))
    IO.inspect(List.to_tuple([]))
  end

  defp conversion_result(fun) do
    try do
      IO.inspect(fun.())
    rescue
      error in ArgumentError -> IO.puts(Exception.message(error))
    end
  end

  defp conversion_operand(value), do: IO.inspect(value)
  defp convert_pair(list), do: List.to_tuple(list)

  defp conversion_empty do
    IO.puts("empty list returned")
    []
  end
end
