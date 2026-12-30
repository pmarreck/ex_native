# Every documented Map function on ordinary input, built natively from
# ExNative's own Map and compared with BEAM's output (flake check
# stdlibNative). Map order is unspecified, so maps print as their sorted
# entries, and keys and values print sorted. The BEAM differential
# (differential.exs) covers malformed input.
defmodule NativeStdlibMap.Record do
  defstruct count: 1, label: "default"
end

defmodule NativeStdlibMap.Empty do
  defstruct []
end

defmodule NativeStdlibMap do
  defp show(map), do: IO.inspect(entries(map))
  defp entries(map), do: :lists.sort(Map.to_list(map))

  defp traced(label, value) do
    IO.puts(label)
    value
  end

  defp update_many(map, first, second) do
    %{traced("map", map) |
      traced("first key", first) => traced("first value", "one"),
      traced("second key", second) => traced("second value", 42)}
  end

  defp update_with_local_key(map) do
    key = "z"
    %{map | key => 1, "a" => 2}
  end

  defp update_with_literal_binary_key(map), do: %{map | <<"", "z">> => 1, "a" => 2}

  defp batch_updates do
    original = %{"a" => 1, "b" => 2}
    show(update_many(original, "a", "b"))
    show(update_many(original, "b", "b"))
    show(original)

    try do
      show(update_many(%{}, "z", "a"))
    rescue
      error in KeyError -> IO.inspect({error.key, error.term})
    end

    try do
      show(%{traced("map", %{}) | "z" => traced("first value", 1), "a" => traced("second value", 2)})
    rescue
      error in KeyError -> IO.inspect({error.key, error.term})
    end

    try do
      show(%{traced("map", %{}) |
        "z" => traced("first value", 1),
        traced("second key", "m") => traced("second value", 2),
        "a" => traced("third value", 3)})
    rescue
      error in KeyError -> IO.inspect({error.key, error.term})
    end

    try do
      show(update_with_local_key(%{"present" => 0}))
    rescue
      error in KeyError -> IO.inspect({error.key, error.term})
    end

    try do
      show(update_with_literal_binary_key(%{"present" => 0}))
    rescue
      error in KeyError -> IO.inspect({error.key, error.term})
    end
  end

  defp list_key_tail(:empty), do: []
  defp list_key_tail(:filled), do: [:tail]
  defp list_key(index, mode), do: [index | list_key_tail(mode)]

  # Deleting from a map above sixteen entries leaves tombstones, compacted
  # once they outnumber live entries, and the rest keep their order and
  # lookups. BEAM keeps maps of up to 32 keys sorted, as the ascending
  # insertion here does; the larger map is compared through sorted keys.
  defp indexed_deletes do
    map = Map.new(:lists.seq(1, 30), fn i -> {i, i * 10} end)
    half = Enum.reduce(:lists.seq(1, 29, 2), map, fn i, acc -> Map.delete(acc, i) end)
    IO.inspect(Map.to_list(half))
    IO.inspect({map_size(half), Map.get(half, 2), Map.get(half, 3), Map.has_key?(half, 29)})
    {popped, rest} = Map.pop(half, 30)
    IO.inspect({popped, Map.keys(rest), Map.get(rest, 28)})
    few = Map.drop(rest, :lists.seq(2, 24, 2))
    IO.inspect(Map.to_list(few))
    large = Map.new(:lists.seq(1, 100), fn i -> {i, i} end)
    kept = Enum.reduce(:lists.seq(1, 70), large, fn i, acc -> Map.delete(acc, i) end)
    IO.inspect({map_size(kept), Enum.sort(Map.keys(kept)), Map.get(kept, 71), Map.get(kept, 70)})
    again = Map.put(kept, 5, 500)
    IO.inspect({map_size(again), Map.get(again, 5), Enum.sum(Map.values(again))})
  end

  defp list_keys do
    map = %{[] => :empty, [1] => :integer, [1.0] => :float, [1, :tail] => :mixed, ["a"] => :binary}
    shorter = list_key(1, :empty)
    longer = list_key(1, :filled)
    IO.inspect({Map.fetch(map, shorter), Map.fetch(map, longer), Map.get(map, [])})
    IO.inspect({Map.get(map, [1.0]), Map.get(map, ["a"]), Map.get(map, System.argv())})

    %{^shorter => pinned, [1.0] => literal} = map
    IO.inspect({pinned, literal})
    updated = %{map | shorter => :updated}
    IO.inspect({map_size(updated), Map.fetch!(updated, [1]), Map.fetch!(map, [1])})
    inserted = Map.put(map, shorter, :inserted)
    {taken, smaller} = Map.pop(inserted, [1])
    IO.inspect({map_size(inserted), taken, map_size(smaller), Map.fetch(smaller, shorter)})
    IO.inspect(Map.new(Map.to_list(map)) === map)

    hashed = Map.new(for index <- Range.new(1, 64), do: {[index], 3 * index})
    last = list_key(64, :empty)
    IO.inspect({map_size(hashed), Map.fetch(hashed, last), Map.fetch(hashed, list_key(65, :empty))})
    replaced = Map.put(hashed, last, -1)
    IO.inspect({map_size(replaced), Map.fetch(replaced, [64]), Map.fetch(hashed, [64])})
    IO.inspect({map_size(Map.delete(replaced, last)), Map.fetch(replaced, [64.0])})
    intersection = Map.intersect(hashed, %{last => :same_key, [65] => :missing})
    IO.inspect({map_size(intersection), Map.get(intersection, [64])})
    merged = Map.merge(hashed, %{last => -9})
    IO.inspect({map_size(merged), Map.get(merged, [64])})

    tuple = {[1], {:tag, [2 | :tail]}}
    equivalent_tuple = {shorter, {:tag, [2 | :tail]}}
    typed = %{tuple => :tuple, [1, 2 | :tail] => :improper}
    IO.inspect({Map.get(typed, equivalent_tuple), Map.get(typed, [1 | [2 | :tail]])})
    duplicate = %{[1] => :first, shorter => :last}
    IO.inspect({map_size(duplicate), Map.get(duplicate, [1])})

    ordered = %{"b" => 5, [2] => 4, [1, 2] => 3, [1 | :tail] => 2, [1] => 1, [] => 0}
    IO.inspect(ordered, custom_options: [sort_maps: true])
  end

  defp tuple_field(:scalar), do: :a
  defp tuple_field(:list), do: [1]
  defp tuple_key(mode), do: {tuple_field(mode), 1}
  defp bits(value, width), do: <<value::size(width)>>

  defp composite_keys do
    fixed = %{{:a, 1} => :fixed}
    key = tuple_key(:scalar)
    IO.inspect({Map.get(fixed, key), Map.get(fixed, tuple_key(:list))})
    composite = %{key => :fixed}
    IO.inspect({fixed === composite, composite === fixed})
    IO.inspect({map_size(Map.put(fixed, key, :new)), Map.get(composite, {:a, 1})})

    binary = <<128>>
    byte = bits(128, 8)
    bit = bits(1, 1)
    map = %{[binary] => :binary, [byte] => :same, [bit] => :one_bit}
    IO.inspect({map_size(map), Map.fetch(map, [binary]), Map.fetch(map, [bit])})
    IO.inspect({Map.fetch(%{binary => :binary}, byte), Map.fetch(%{byte => :bits}, binary)})

    big = 1_267_650_600_228_229_401_496_703_205_376
    integers = %{[big] => 4, [big - 1] => 3, [-big] => 0, [1] => 2, [-1] => 1}
    IO.inspect(integers, custom_options: [sort_maps: true])
    IO.inspect(Map.fetch(integers, [big]))

    zeros = %{[-0.0] => :negative, [0.0] => :positive}
    IO.inspect({map_size(zeros), Map.fetch(zeros, [-0.0]), Map.fetch(zeros, [0.0])})

    try do
      map = %{[3] => :existing}
      IO.inspect(Map.has_key?(%{map | [2] => :second, [1] => :first}, [3]))
    rescue
      error in KeyError -> IO.inspect({error.key, error.term})
    end
  end

  defp find_in_layout(layout, key) do
    map =
      case layout do
        :count -> %{entry: 42}
        :label -> %{entry: "label"}
        :binary -> %{"entry" => :symbol}
        :empty -> %{}
      end

    :maps.find(key, map)
  end

  defp strip_record(mode) do
    struct =
      case mode do
        :record -> %NativeStdlibMap.Record{count: 41}
        :empty -> %NativeStdlibMap.Empty{}
      end

    Map.from_struct(struct)
  end

  defp update_snapshots do
    original = %{a: 1, b: 2}
    callback = fn old ->
      IO.inspect({:callback, old, original.b})
      old + original.b
    end
    updated = Map.update!(traced("update map", original), traced("update key", :a),
      traced("update function", callback))
    IO.inspect({original.a, original.b, updated.a, updated.b})

    original_tree = %{left: %{n: 1}, right: %{n: 1}}
    tree = Map.update!(original_tree, :left, fn left ->
      Map.update!(left, :n, &(&1 + original_tree.right.n))
    end)
    IO.inspect({original_tree.left.n, original_tree.right.n, tree.left.n, tree.right.n})

    changed = Map.update!(original, :a, &Integer.to_string/1)
    IO.inspect({original.a, original.b, changed.a, changed.b})
    changed_integer_keys = Map.update!(%{1 => 12, 2 => 34}, 1, &(&1 + 2))
    IO.inspect({Map.fetch!(changed_integer_keys, 1), Map.fetch!(changed_integer_keys, 2)})

    missing_from = %{update_snapshot_first: original.a, update_snapshot_second: original.b}
    try do
      Map.update!(missing_from, :missing, fn _ -> traced("unexpected callback", 99) end)
    rescue
      error in KeyError ->
        # Either order is valid for the two keys in the rendered map.
        prefix = "key :missing not found in:\n\n    "
        forward = :erlang.iolist_to_binary([prefix, "%{update_snapshot_first: 1, update_snapshot_second: 2}\n"])
        reverse = :erlang.iolist_to_binary([prefix, "%{update_snapshot_second: 2, update_snapshot_first: 1}\n"])
        message = Exception.message(error)
        true = :erlang.orelse(message == forward, message == reverse)
        IO.inspect({error.key, entries(error.term)})
    end

    try do
      Map.update!(original, :a, fn _ -> :erlang.error(ArgumentError.exception("callback failed")) end)
    rescue
      error in ArgumentError -> IO.puts(Exception.message(error))
    end
    IO.inspect({original.a, original.b})
  end

  def main do
    batch_updates()
    update_snapshots()
    list_keys()
    indexed_deletes()
    composite_keys()
    map = %{a: 1, b: 2, c: 3}
    other = %{b: 20, d: 40}
    show(Map.new())
    show(Map.new([a: 1, b: 2, a: 3]))
    show(Map.new([{:a, 1}, {:b, 2}], fn {key, value} -> {key, value * 10} end))
    show(Map.from_keys([:x, :y, :x], 0))
    record = %NativeStdlibMap.Record{count: 42}
    fields = Map.from_struct(record)
    IO.inspect({fields.count + 1, fields.label, Map.has_key?(fields, :__struct__), record.count})
    show(Map.from_struct(NativeStdlibMap.Record))
    show(Map.from_struct(%NativeStdlibMap.Empty{}))
    for mode <- [:record, :empty], do: show(strip_record(mode))
    for layout <- [:count, :label, :binary, :empty], key <- [:entry, "entry", :missing] do
      IO.inspect(find_in_layout(layout, key))
    end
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
    # Removing a right-hand key leaves the left value, even when its
    # type differs from the value that the right map used to store.
    for key <- [:id, :keep] do
      partial = :maps.remove(key, %{id: 3, keep: :yes})
      merged = Map.merge(%{id: "kept"}, partial)
      IO.inspect({Map.get(merged, :id), Map.get(merged, :keep), map_size(merged)})
    end
    removed = :maps.remove(:id, %{id: :right, keep: :yes})
    case Map.get(Map.merge(%{id: :left}, removed), :id) do
      :right -> IO.puts("unexpected replacement")
      other -> IO.inspect(other)
    end
    common = :maps.intersect(%{a: 1}, %{a: :two, b: 3})
    IO.inspect({Map.get(common, :a), Map.get(common, :b), Map.get(common, :b, :absent)})
    IO.inspect(Map.get(Map.merge(%{b: "kept"}, common), :b))
    try do
      IO.inspect(common.b)
    rescue
      KeyError -> IO.puts("missing b")
    end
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
