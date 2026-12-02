defmodule ExtremaModuleOrder do
  def compare(left, right) do
    IO.inspect({:module_compare, left, right})
    case {left > right, left < right} do
      {true, _} -> :lt
      {_, true} -> :gt
      _ -> :eq
    end
  end
end

defmodule EnumExtremaContract do
  def main do
    IO.inspect(Enum.max([], &empty/0))
    IO.inspect(Enum.max([1, 4, 2], &ascending/2))
    IO.inspect(Enum.max(Range.new(2, 9, 3), &ascending/2, &empty/0))
    IO.inspect(Enum.max([2, 4, 1], ExtremaModuleOrder))
    IO.inspect(Enum.max_by(items(), &key/1))
    IO.inspect(Enum.max_by([], &key/1, &empty/0))
    IO.inspect(Enum.max_by(items(), &key/1, &ascending/2))
    IO.inspect(Enum.max_by(items(), &key/1, ExtremaModuleOrder, &empty/0))

    IO.inspect(Enum.min([], &empty/0))
    IO.inspect(Enum.min([1, 4, 2], &descending/2))
    IO.inspect(Enum.min(Range.new(9, 2, -3), &ascending/2, &empty/0))
    IO.inspect(Enum.min([2, 4, 1], ExtremaModuleOrder))
    IO.inspect(Enum.min_by(items(), &key/1))
    IO.inspect(Enum.min_by([], &key/1, &empty/0))
    IO.inspect(Enum.min_by(items(), &key/1, &descending/2))
    IO.inspect(Enum.min_by(items(), &key/1, ExtremaModuleOrder, &empty/0))

    IO.inspect(Enum.min_max(Range.new(10, 2, -3)))
    IO.inspect(Enum.min_max(Range.new(9, 2, 3), &empty/0))
    IO.inspect(Enum.min_max([4, 1, 4, 3], &ascending/2))
    IO.inspect(Enum.min_max([4, 1, 3], ExtremaModuleOrder))
    IO.inspect(Enum.min_max_by(items(), &key/1))
    IO.inspect(Enum.min_max_by([], &key/1, &empty/0))
    IO.inspect(Enum.min_max_by(items(), &key/1, &ascending/2))
    IO.inspect(Enum.min_max_by(items(), &key/1, ExtremaModuleOrder, &empty/0))
    IO.inspect(Enum.max(source(), &descending/2, &empty/0))
    missing_by_default()
  end

  defp items, do: [{:first, 2}, {:smaller, 1}, {:first_greatest, 4}, {:second_greatest, 4}]

  defp key({name, value}) do
    IO.inspect({:key, name})
    value
  end

  defp empty do
    IO.puts("empty fallback")
    :empty
  end

  defp ascending(left, right) do
    IO.inspect({:ascending, left, right})
    left < right
  end

  defp descending(left, right) do
    IO.inspect({:descending, left, right})
    left >= right
  end

  defp source do
    Stream.resource(
      fn -> IO.puts("start"); 1 end,
      fn
        4 -> {:halt, 4}
        item -> IO.inspect({:read, item}); {[item], item + 1}
      end,
      fn state -> IO.inspect({:close, state}) end
    )
  end

  defp missing_by_default do
    Enum.min_max([])
  rescue
    error in Enum.EmptyError -> IO.puts(Exception.message(error))
  end
end
