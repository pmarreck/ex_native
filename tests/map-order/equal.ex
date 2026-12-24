defmodule EqualMaps do
  # Two maps with the same entries are equal, however they were made. Elixir then gives
  # the same result for every way to look at them. Each line must say true five times.
  def main do
    Enum.each([2, 5, 16, 17, 32, 33, 100, 1000], &integers/1)
    Enum.each([2, 16, 17, 33, 300], &texts/1)
    atoms()
    numbers()
    Enum.each([2, 17, 40], &tuples/1)
    lists()
    nested()
    Enum.each([4, 20, 60, 500], &removed/1)
    Enum.each([20, 50, 400], &shared/1)
    merged()
    widened(7)
  end

  defp report(name, size, checks) do
    IO.puts("#{name} #{size} #{Enum.join(checks, " ")}")
  end

  defp integers(size) do
    up = Map.new(Enum.map(1..size, fn n -> {n, n * 2} end))
    down = Map.new(Enum.map(size..1//-1, fn n -> {n, n * 2} end))

    report("integers", size, [
      up == down,
      Map.to_list(up) == Map.to_list(down),
      Map.keys(up) == Map.keys(down) and Map.values(up) == Map.values(down),
      inspect(up, limit: :infinity) == inspect(down, limit: :infinity),
      Enum.map(up, fn {k, v} -> k * v end) == for({k, v} <- down, do: k * v)
    ])
  end

  defp texts(size) do
    up = Map.new(Enum.map(1..size, fn n -> {"key #{n}", n} end))
    down = Map.new(Enum.map(size..1//-1, fn n -> {"key #{n}", n} end))

    report("texts", size, [
      up == down,
      Map.to_list(up) == Map.to_list(down),
      Map.keys(up) == Map.keys(down) and Map.values(up) == Map.values(down),
      inspect(up, limit: :infinity) == inspect(down, limit: :infinity),
      Enum.map(up, fn {k, _} -> k end) == for({k, _} <- down, do: k)
    ])
  end

  defp atoms do
    one = %{west: 4, north: 1, east: 2, south: 3}
    two = Map.put(Map.put(%{south: 3, east: 2}, :west, 4), :north, 1)

    report("atoms", 4, [
      one == two,
      Map.to_list(one) == Map.to_list(two),
      Map.keys(one) == Map.keys(two) and Map.values(one) == Map.values(two),
      inspect(one) == inspect(two),
      Enum.map(one, fn {k, _} -> k end) == for({k, _} <- two, do: k)
    ])
  end

  # 1 and 1.0 are different keys.
  defp numbers do
    one = Map.new([{1.0, :float}, {1, :integer}, {0.5, :half}])
    two = Map.new([{0.5, :half}, {1, :integer}, {1.0, :float}])

    report("numbers", 3, [
      one == two,
      Map.to_list(one) === Map.to_list(two),
      Map.keys(one) === Map.keys(two) and Map.values(one) == Map.values(two),
      inspect(one) == inspect(two),
      Enum.map(one, fn {_, v} -> v end) == for({_, v} <- two, do: v)
    ])
  end

  defp tuples(size) do
    up = Map.new(Enum.map(1..size, fn n -> {{rem(n, 3), "t#{n}"}, n} end))
    down = Map.new(Enum.map(size..1//-1, fn n -> {{rem(n, 3), "t#{n}"}, n} end))

    report("tuples", size, [
      up == down,
      Map.to_list(up) == Map.to_list(down),
      Map.keys(up) == Map.keys(down) and Map.values(up) == Map.values(down),
      inspect(up, limit: :infinity) == inspect(down, limit: :infinity),
      Enum.map(up, fn {_, v} -> v end) == for({_, v} <- down, do: v)
    ])
  end

  defp lists do
    one = Map.new([{[2], 1}, {[1, 2], 2}, {[], 3}])
    two = Map.new([{[], 3}, {[1, 2], 2}, {[2], 1}])

    report("lists", 3, [
      one == two,
      Map.to_list(one) == Map.to_list(two),
      Map.keys(one) == Map.keys(two) and Map.values(one) == Map.values(two),
      inspect(one) == inspect(two),
      Enum.map(one, fn {_, v} -> v end) == for({_, v} <- two, do: v)
    ])
  end

  defp nested do
    one = Map.new([{2, %{b: 1, a: 2}}, {1, %{c: 1, b: 5}}])
    two = Map.new([{1, %{b: 5, c: 1}}, {2, %{a: 2, b: 1}}])

    report("nested", 2, [
      one == two,
      Map.to_list(one) == Map.to_list(two),
      Map.keys(one) == Map.keys(two) and Map.values(one) == Map.values(two),
      inspect(one) == inspect(two),
      Enum.map(one, fn {_, m} -> Map.to_list(m) end) == for({_, m} <- two, do: Map.to_list(m))
    ])
  end

  defp removed(size) do
    kept = Map.new(Enum.map(1..size, fn n -> {n, n} end))
    more = Map.new(Enum.map((size * 2)..1//-1, fn n -> {n, n} end))
    less = without(more, size + 1, size * 2)
    # A key that is removed and added again
    again = Map.put(Map.delete(kept, 1), 1, 1)

    report("removed", size, [
      kept == less and kept == again,
      Map.to_list(kept) == Map.to_list(less),
      Map.to_list(kept) == Map.to_list(again),
      inspect(kept, limit: :infinity) == inspect(less, limit: :infinity),
      inspect(kept, limit: :infinity) == inspect(again, limit: :infinity)
    ])
  end

  defp without(map, from, last) when from > last, do: map
  defp without(map, from, last), do: without(Map.delete(map, from), from + 1, last)

  # Each change is made while the map before it is still in use.
  defp shared(size) do
    base = Map.new(Enum.map(1..size, fn n -> {n * 3, n} end))
    before = Map.to_list(base)
    one = grow([base], 1, 1, size)
    two = grow([base], size, -1, size)
    last_one = hd(one)
    last_two = hd(two)

    report("shared", size, [
      last_one == last_two,
      Map.to_list(last_one) == Map.to_list(last_two),
      Map.keys(last_one) == Map.keys(last_two) and Map.values(last_one) == Map.values(last_two),
      inspect(last_one, limit: :infinity) == inspect(last_two, limit: :infinity),
      length(one) == length(two) and Map.to_list(base) == before
    ])
  end

  defp grow(maps, _n, _step, 0), do: maps

  defp grow(maps, n, step, left),
    do: grow([Map.put(hd(maps), n * 3 + 1, n) | maps], n + step, step, left - 1)

  # Maps with a second kind of key that exist only while something looks at them, so the
  # program has no other use for the type of their keys.
  defp widened(number) do
    report("widened", 3, [
      map_size(Map.put(%{west: "a", east: "b"}, number, "c")) == 3,
      map_size(Map.put(%{"a" => 1}, number / 2, 2)) == 2,
      map_size(Map.put(%{{1, :a} => 1}, {:b, number}, 2)) == 2,
      Map.get(Map.put(%{{1, :a} => 1}, number / 2, 2), {1, :a}) == 1,
      Map.has_key?(Map.put(%{west: "a"}, {number, 1.5}, "b"), :west)
    ])
  end

  defp merged do
    one = Map.new([{3, :c}, {1, :a}])
    two = Map.new([{2, :b}, {4, :d}])

    report("merged", 4, [
      Map.merge(one, two) == Map.merge(two, one),
      Map.to_list(Map.merge(one, two)) == Map.to_list(Map.merge(two, one)),
      Map.keys(Map.merge(one, two)) == Map.keys(Map.merge(two, one)),
      inspect(Map.merge(one, two)) == inspect(Map.merge(two, one)),
      Map.to_list(Enum.into(one, two)) == Map.to_list(Enum.into(two, one))
    ])
  end
end
