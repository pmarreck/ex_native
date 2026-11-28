# Every documented Map function on ordinary input, built natively from
# ExNative's own Map and compared with BEAM's output (flake check
# stdlibNative). Map order is unspecified, so maps print as their sorted
# entries, and keys and values print sorted. The BEAM differential
# (differential.exs) covers malformed input. Not yet native (PLAN):
# from_struct/1, which needs a struct converted to a map.
defmodule NativeStdlibMap do
  defp show(map), do: IO.inspect(entries(map))
  defp entries(map), do: :lists.sort(Map.to_list(map))

  def main do
    map = %{a: 1, b: 2, c: 3}
    other = %{b: 20, d: 40}
    show(Map.new())
    show(Map.new([a: 1, b: 2, a: 3]))
    show(Map.new([{:a, 1}, {:b, 2}], fn {key, value} -> {key, value * 10} end))
    show(Map.from_keys([:x, :y, :x], 0))
    IO.inspect({Map.get(map, :a), Map.get(map, :z), Map.get(map, :z, :default)})
    IO.inspect({Map.get_lazy(map, :z, fn -> 0 end), Map.get_lazy(map, :a, fn -> 0 end)})
    IO.inspect({Map.fetch(map, :b), Map.fetch(map, :z), Map.fetch!(map, :c)})
    IO.inspect({Map.has_key?(map, :a), Map.has_key?(map, :z)})
    IO.inspect({:lists.sort(Map.keys(map)), :lists.sort(Map.values(map))})
    IO.inspect({Map.equal?(map, %{c: 3, b: 2, a: 1}), Map.equal?(map, %{a: 1})})
    show(Map.put(map, :d, 4))
    show(Map.put_new(map, :a, 100))
    show(Map.put_new_lazy(map, :d, fn -> 6 end))
    show(Map.replace(map, :a, 10))
    show(Map.replace(map, :z, 10))
    show(Map.replace!(map, :b, 20))
    show(Map.replace_lazy(map, :c, fn value -> value * 100 end))
    show(Map.update(map, :a, 0, fn value -> value + 1 end))
    show(Map.update(map, :d, 0, fn value -> value + 1 end))
    show(Map.update!(map, :b, fn value -> value * 2 end))
    # get_and_update/3 passes nil for a missing key, so arithmetic on the
    # value waits on the PLAN question about arithmetic that may see nil.
    {got, updated} = Map.get_and_update(map, :a, fn value -> {value, :new} end)
    IO.inspect({got, entries(updated)})
    {got, updated} = Map.get_and_update(map, :a, fn _value -> :pop end)
    IO.inspect({got, entries(updated)})
    {got, updated} = Map.get_and_update!(map, :b, fn value -> {value, 0} end)
    IO.inspect({got, entries(updated)})
    show(Map.delete(map, :a))
    show(Map.delete(map, :z))
    {value, rest} = Map.pop(map, :a)
    IO.inspect({value, entries(rest)})
    {value, rest} = Map.pop(map, :z, :none)
    IO.inspect({value, entries(rest)})
    {value, rest} = Map.pop!(map, :b)
    IO.inspect({value, entries(rest)})
    {value, rest} = Map.pop_lazy(map, :z, fn -> :lazy end)
    IO.inspect({value, entries(rest)})
    show(Map.drop(map, [:a, :z]))
    show(Map.take(map, [:a, :c, :z]))
    {taken, rest} = Map.split(map, [:a, :z])
    IO.inspect({entries(taken), entries(rest)})
    show(Map.filter(map, fn {_key, value} -> value > 1 end))
    show(Map.reject(map, fn {_key, value} -> value > 1 end))
    {kept, rejected} = Map.split_with(map, fn {key, _value} -> key == :b end)
    IO.inspect({entries(kept), entries(rejected)})
    show(Map.merge(map, other))
    show(Map.merge(map, %{}))
    show(Map.merge(map, other, fn _key, value1, value2 -> value1 + value2 end))
    show(Map.intersect(map, other))
    show(Map.intersect(map, other, fn _key, value1, value2 -> value1 * value2 end))
    show(Map.merge(%{1 => :int, "s" => :string}, %{1.0 => :float, 1 => :replaced}))
    big = Map.new(:lists.seq(1, 40), fn n -> {n, n * n} end)
    smaller = Map.drop(big, :lists.seq(2, 40, 3))
    IO.inspect({map_size(smaller), :lists.sum(Map.values(smaller)), Map.get(smaller, 40), Map.get(smaller, 38)})

    counts =
      for word <- [:a, :b, :a, :c, :a, :b], reduce: %{} do
        acc -> Map.update(acc, word, 1, fn count -> count + 1 end)
      end

    show(counts)

    try do
      Map.fetch!(%{a: 1}, :z)
    rescue
      error in KeyError -> IO.puts(Exception.message(error))
    end

    try do
      Map.pop!(%{a: 1}, :z)
    rescue
      error in KeyError -> IO.puts(Exception.message(error))
    end
  end
end
