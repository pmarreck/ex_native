defmodule EnumFiniteContract do
  def main do
    IO.inspect(Enum.concat([[1, 2], [], [3, 4]]))
    IO.inspect(Enum.concat([Range.new(1, 2), Range.new(3, 4)]))
    IO.inspect(Enum.concat(source(:left, [1, 2]), source(:right, [3, 4])))
    IO.inspect(Enum.dedup_by(source(:dedup, [1, 3, 2, 4, 5]), fn item ->
      IO.inspect({:map, item})
      rem(item, 2)
    end))
    IO.inspect(Enum.dedup_by([1, 1.0, 1, 1], fn x -> x end))
    IO.inspect(Enum.dedup_by([nil, nil, false, false, nil], fn x -> x end))
    IO.inspect(Enum.drop(source(:drop, [1, 2, 3, 4]), 2))
    IO.inspect(Enum.drop(source(:negative_drop, [1, 2, 3, 4]), -2))
    IO.inspect(Enum.drop([1, 2], -3))
    IO.inspect(Enum.drop_every(source(:drop_0, [1, 2, 3]), 0))
    IO.inspect(Enum.drop_every(source(:drop_1, [1, 2, 3]), 1))
    IO.inspect(Enum.drop_every(source(:drop_2, [1, 2, 3]), 2))
    IO.inspect(Enum.take_every(source(:take_0, [1, 2, 3]), 0))
    IO.inspect(Enum.take_every(source(:take_1, [1, 2, 3]), 1))
    IO.inspect(Enum.take_every(source(:take_2, [1, 2, 3]), 2))
    IO.inspect(Enum.map_every(source(:map_0, [1, 2, 3]), 0, &map_item/1))
    IO.inspect(Enum.map_every(source(:map_1, [1, 2, 3]), 1, &map_item/1))
    IO.inspect(Enum.map_every(source(:map_2, [1, 2, 3]), 2, &map_item/1))
    IO.inspect(Enum.intersperse([], :sep))
    IO.inspect(Enum.intersperse(source(:intersperse, [1, 2, 3]), :sep))
    IO.inspect(Enum.map_intersperse(source(:map_intersperse, [1, 2, 3]), :sep, &map_item/1))
    IO.inspect(Enum.map_join([1, 2, 3], fn item -> Integer.to_string(item * 2) end))
    IO.inspect(Enum.map_reduce(source(:map_reduce, [1, 2, 3]), 0, fn item, acc ->
      {item + acc, acc - item}
    end))
    IO.inspect(Enum.reverse(source(:first, [1, 2]), source(:tail, [3, 4])))
    IO.inspect(Enum.reverse([1, 2], [:tail]))
    IO.inspect(Enum.scan([], fn item, acc -> item + acc end))
    IO.inspect(Enum.scan(source(:scan_unseeded, [1, 2, 3]), &scan_item/2))
    IO.inspect(Enum.scan(source(:scan_seeded, [1, 2, 3]), 20, &scan_item/2))
    IO.inspect(Enum.split_while(source(:split_while, [1, 2, 3, 1]), fn item ->
      IO.inspect({:predicate, item})
      case item < 3 do
        true -> :continue
        false -> nil
      end
    end))
    IO.inspect(Enum.unzip(source(:unzip, [{1, :one}, {2, :two}])))
    IO.inspect(Enum.with_index(source(:index_default, [1, 2, 3])))
    IO.inspect(Enum.with_index(source(:index_offset, [1, 2, 3]), -2))
    IO.inspect(Enum.with_index(source(:index_mapper, [1, 2, 3]), fn item, index ->
      IO.inspect({:with_index, item, index})
      item * 10 + index
    end))
  end

  defp source(label, items) do
    Stream.resource(
      fn -> IO.inspect({:start, label}); items end,
      fn
        [] -> {:halt, []}
        [item | rest] -> IO.inspect({:item, label, item}); {[item], rest}
      end,
      fn state -> IO.inspect({:cleanup, label, state}) end
    )
  end

  defp map_item(item) do
    IO.inspect({:map, item})
    item * 10
  end

  defp scan_item(item, acc) do
    IO.inspect({:scan, item, acc})
    item - acc
  end
end
