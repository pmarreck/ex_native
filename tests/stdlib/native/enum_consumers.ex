defmodule EnumConsumerContract do
  def main do
    IO.inspect({Enum.all?([]), Enum.all?([0, 1]), Enum.all?([0, nil, 1])})
    IO.inspect({Enum.any?([]), Enum.any?([false, nil]), Enum.any?([false, 0])})
    IO.inspect(Enum.all?(source([2, 4, 3, 6]), &even/1))
    IO.inspect(Enum.any?(source([1, 3, 4, 6]), &even/1))

    IO.inspect({Enum.count(Range.new(2, 10, 2)), Enum.count(%{a: 1, b: 2})})
    IO.inspect(Enum.count(source([2, 4, 3, 6]), &even/1))
    IO.inspect({Enum.count_until(Range.new(2, 10, 2), 3), Enum.count_until(Range.new(2, 10, 2), 30)})
    IO.inspect(Enum.count_until(source([2, 4, 3, 6]), 2))
    IO.inspect(Enum.count_until(source([1, 2, 3, 4]), &even/1, 1))
    observe_bad_limit(fn -> Enum.count_until([], 0) end)
    observe_bad_limit(fn -> Enum.count_until([], &even/1, -1) end)

    IO.inspect({Enum.empty?([]), Enum.empty?([:x]), Enum.empty?(%{})})
    IO.inspect(Enum.empty?(source([])))
    IO.inspect(Enum.empty?(source([2, 4])))
    IO.inspect({Enum.member?([1, 2], 1.0), Enum.member?([1, 2], 1)})
    IO.inspect(Enum.member?(source([2, 4, 6]), 4))

    IO.inspect(Enum.find(source([1, 3, 4, 6]), &even/1))
    IO.inspect(Enum.find([1, 3], :fallback, &even/1))
    IO.inspect(Enum.find_value(source([5, 4, 2]), &value/1))
    IO.inspect(Enum.find_value([5, 3], :fallback, &value/1))

    IO.inspect({Enum.product([]), Enum.product([2, 3, 4]), Enum.product([2, 1.5])})
    IO.inspect(Enum.product(source([2, 0, 3])))
    IO.inspect(Enum.product_by(source([2, 3, 4]), fn item -> item + 1 end))
    IO.inspect(Enum.sum_by(source([2, 3, 4]), fn item -> item * item end))
    IO.inspect(Enum.reject(source([2, 3, 4, 5]), &even/1))
    IO.inspect(Enum.take_while(source([2, 4, 3, 6]), &even/1))
    IO.inspect(Enum.drop_while(source([2, 4, 3, 6]), &even/1))
    IO.inspect(Enum.reduce_while(source([1, 2, 3, 4]), 0, fn
      3, acc -> {:halt, acc}
      item, acc -> {:cont, acc + item}
    end))
    membership(length(System.argv()))
  end

  # `in` with a right side that is known only at run time.
  defp membership(offset) do
    numbers = Enum.map([1, 2, 3], &(&1 + offset))
    IO.inspect({2 in numbers, 9 in numbers, 9 not in numbers, 2.0 in numbers})
    IO.inspect({[2] in numbers, numbers in [numbers], [1] in Enum.map(numbers, &[&1])})
    IO.inspect(named("value", 2) in named("list", numbers))
    IO.inspect({"match" in System.argv(), 2 in 1..(3 + offset), 4 in 1..(3 + offset)})
    IO.inspect({{:a, 1} in Map.new(a: 1 + offset), :a in Map.new(a: 1 + offset), 2 in MapSet.new(numbers)})
    # The source stops at the item, and not before it.
    IO.inspect(3 in source([2, 3, 4]))
    IO.inspect(Enum.filter([1, 5, 3], fn item -> item in numbers end))
  end

  defp named(name, value) do
    IO.puts(name)
    value
  end

  defp source(items) do
    Stream.resource(
      fn -> IO.puts("start"); items end,
      fn
        [] -> IO.puts("done"); {:halt, []}
        [item | rest] -> IO.inspect({:next, item}); {[item], rest}
      end,
      fn remaining -> IO.inspect({:cleanup, remaining}) end
    )
  end

  defp even(item) do
    IO.inspect({:predicate, item})
    rem(item, 2) == 0
  end

  defp value(4), do: 0
  defp value(5), do: false
  defp value(_item), do: nil

  defp observe_bad_limit(fun) do
    IO.inspect(fun.())
  rescue
    error in ArgumentError -> IO.inspect({error.__struct__, Exception.message(error)})
  end
end
