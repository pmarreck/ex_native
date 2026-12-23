defmodule NativeMapOperations do
  # Changes maps in a pseudo-random way while the maps before are still in use, and
  # prints what it sees in the new and in the old ones. Entries are printed in the order
  # of their keys, as Elixir does not specify an order for maps.
  def main do
    [steps | seeds] = Enum.map(System.argv(), &String.to_integer/1)
    Enum.each(seeds, fn seed -> run(seed, steps) end)
  end

  defp run(seed, steps) do
    # Up to 40, 160 and 640 keys, so that maps cross each limit in both directions.
    keys = 40 * power(4, rem(seed, 3))
    numbers = Map.new(1..20, fn key -> {key, 0} end)
    texts = Map.new(1..20, fn key -> {text(key), 0} end)
    tuples = Map.new(1..20, fn key -> {tuple(key), 0} end)
    IO.puts("numbers #{seed}")
    numbers(numbers, numbers, keys, next(seed), steps, steps)
    IO.puts("texts #{seed}")
    texts(texts, texts, keys, next(seed + 100), steps, steps)
    IO.puts("tuples #{seed}")
    tuples(tuples, tuples, keys, next(seed + 200), steps, steps)
  end

  defp power(_base, 0), do: 1
  defp power(base, exponent), do: base * power(base, exponent - 1)

  defp next(random), do: rem(random * 1_103_515_245 + 12_345, 2_147_483_648)
  defp below(random, limit), do: rem(div(random, 65_536), limit)

  # Grows in the first half of the steps, and shrinks in the second.
  defp action(random, left, steps) do
    case below(random, 12) do
      n when n < 3 -> :update
      3 -> :merge
      4 -> :old
      n when n < 10 -> if left * 2 > steps, do: :put, else: :delete
      _ -> if left * 2 > steps, do: :delete, else: :put
    end
  end

  defp numbers(_map, _old, _keys, _random, 0, _steps), do: :ok

  defp numbers(map, old, keys, random, left, steps) do
    key = below(random, keys) + 1
    value = below(next(random), 1000)

    new =
      case action(random, left, steps) do
        :put -> Map.put(map, key, value)
        :delete -> Map.delete(map, key)
        :update -> Map.update(map, key, value, &(&1 + 1))
        :merge -> Map.merge(map, old)
        _ -> old
      end

    _ =
      if rem(left, 16) == 0 do
        IO.puts("#{map_size(new)} #{total(Map.to_list(new))} #{new == map} #{Map.get(map, key, -1)}")
        IO.puts("before #{map_size(map)} #{total(Map.to_list(map))} #{Map.has_key?(old, key)}")
      else
        :ok
      end

    kept = if below(random, 7) == 0, do: map, else: old
    numbers(new, kept, keys, next(next(random)), left - 1, steps)
  end

  defp total(entries), do: total(Enum.sort(entries), 7)
  defp total([], sum), do: sum
  defp total([{key, value} | rest], sum), do: total(rest, rem(sum * 31 + key * 7 + value, 1_000_003))

  defp texts(_map, _old, _keys, _random, 0, _steps), do: :ok

  defp texts(map, old, keys, random, left, steps) do
    key = text(below(random, keys) + 1)
    value = below(next(random), 1000)

    new =
      case action(random, left, steps) do
        :put -> Map.put(map, key, value)
        :delete -> Map.delete(map, key)
        :update -> Map.update(map, key, value, &(&1 + 1))
        :merge -> Map.merge(map, old)
        _ -> old
      end

    _ =
      if rem(left, 16) == 0 do
        IO.puts("#{map_size(new)} #{inspect(Enum.sort(Map.keys(new)), limit: 9)} #{Enum.sum(Map.values(new))} #{new == map}")
        IO.puts("before #{map_size(map)} #{Enum.sum(Map.values(map))} #{Map.has_key?(old, key)}")
      else
        :ok
      end

    kept = if below(random, 7) == 0, do: map, else: old
    texts(new, kept, keys, next(next(random)), left - 1, steps)
  end

  defp text(number), do: "key " <> Integer.to_string(number * 7919)

  defp tuples(_map, _old, _keys, _random, 0, _steps), do: :ok

  defp tuples(map, old, keys, random, left, steps) do
    key = tuple(below(random, keys) + 1)
    value = below(next(random), 1000)

    new =
      case action(random, left, steps) do
        :put -> Map.put(map, key, value)
        :delete -> Map.delete(map, key)
        :update -> Map.put(map, key, Map.get(map, key, 0) + 1)
        :merge -> Map.merge(map, old)
        _ -> old
      end

    _ =
      if rem(left, 16) == 0 do
        IO.puts("#{map_size(new)} #{Enum.sum(Map.values(new))} #{new == map} #{Map.get(map, key, -1)}")
        IO.puts("before #{map_size(map)} #{Enum.sum(Map.values(map))} #{Map.has_key?(old, key)}")
      else
        :ok
      end

    kept = if below(random, 7) == 0, do: map, else: old
    tuples(new, kept, keys, next(next(random)), left - 1, steps)
  end

  # Keys of different types are encoded.
  defp tuple(number) when rem(number, 3) == 0, do: {number, "x"}
  defp tuple(number) when rem(number, 3) == 1, do: {:atom, number}
  defp tuple(number), do: {number * 1.5, "y"}
end
