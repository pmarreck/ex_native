defmodule NativeMapLookupEntry do
  defstruct count: 0, note: ""
end

defmodule NativeMapIteratorContract do
  def main do
    simple = %{b: 2, c: 3, a: 1}
    IO.inspect(:lists.sort(entries(:maps.iterator(simple))))
    IO.inspect(:lists.sort(entries(:maps.iterator(simple, :undefined))))
    IO.inspect(entries(:maps.iterator(simple, :ordered)))
    IO.inspect(entries(:maps.iterator(simple, :reversed)))
    IO.inspect(entries(:maps.iterator(%{24 => :a, 17 => :b, 32 => :c}, fn a, b -> rem(a, 10) <= rem(b, 10) end)))
    IO.inspect(entries(:maps.iterator(%{1.0 => :float, 20 => :integer, 1 => :one, :atom => :other}, :ordered)))
    IO.inspect(entries(:maps.iterator(%{{1.0, :z} => :float, {20, :a} => :integer, {1, :a} => :one}, :reversed)))
    IO.inspect(entries(:maps.iterator(%{}, :ordered)))
    IO.inspect(:maps.next(:none))
    IO.inspect(:maps.next({:name, 3, :none}))
    IO.inspect(snapshot(simple))
    IO.inspect(wrong_iterator())
    IO.inspect(wrong_map())
    IO.inspect(wrong_order(simple))
    fold_and_foreach(simple)
    lists(simple)
    get_default()
    get_required()
    get_struct_fields()
    list_struct_fields()
    key_presence()
    replace_existing()
    transform(simple)
    IO.puts("completed")
  end

  defp transform(map) do
    ordered = :maps.iterator(map, :ordered)
    reversed = :maps.iterator(map, :reversed)
    inspect_map(:maps.map(fn key, value -> {key, value * 2} end, map))
    inspect_map(:maps.map(fn key, value -> observe({:map_callback, key}, value + 1) end, reversed))
    inspect_map(:maps.filter(fn key, value -> observe({:filter_callback, key}, value > 1) end, ordered))

    inspect_map(:maps.filtermap(fn key, value ->
      IO.inspect({:filtermap_callback, key})
      case value do
        1 -> true
        2 -> false
        3 -> {true, :replaced}
      end
    end, reversed))

    IO.inspect({:filter_return_error, filter_return_error(ordered)})
    IO.inspect({:map_callback_error, map_callback_error(ordered)})
    IO.inspect({:filtermap_invalid, filtermap_invalid()})
  end

  defp inspect_map(map), do: IO.inspect(:lists.sort(:maps.to_list(map)))

  defp filter_return_error(input) do
    :maps.filter(fn _key, _value -> :maybe end, input)
    :unexpected_success
  catch
    :error, {:case_clause, :maybe} -> {:case_clause, :maybe}
    :error, _ -> :unexpected_error
  end

  defp map_callback_error(input) do
    :maps.map(fn _key, _value -> :erlang.error(:badarg) end, input)
    :unexpected_success
  catch
    :error, :badarg -> :badarg
    :error, _ -> :unexpected_error
  end

  defp filtermap_invalid do
    :maps.filtermap(fn _key, _value -> true end, :invalid)
    :unexpected_success
  catch
    :error, {:badmap, :invalid} -> {:badmap, :invalid}
    :error, _ -> :unexpected_error
  end

  defp get_default do
    map = %{1 => :integer, 1.0 => :float, :stored => nil}
    IO.inspect({:exact_keys, :maps.get(1, map, :missing), :maps.get(1.0, map, :missing)})
    IO.inspect({:present_nil, :maps.get(:stored, map, :missing)})
    IO.inspect({:missing_key, :maps.get(:absent, map, :missing)})
    IO.inspect(:maps.get(observe(:key, 1), observe(:map, map), observe(:default, :missing)))
    IO.inspect({:bad_get_map, bad_get_map()})
  end

  defp observe(label, value) do
    IO.inspect(label)
    value
  end

  defp get_required do
    map = %{1 => :integer, 1.0 => :float, :stored => nil}
    IO.inspect({:strict_exact, :maps.get(1, map), :erlang.map_get(1.0, map), :maps.get(:stored, map)})
    IO.inspect(:maps.get(observe(:strict_key, 1), observe(:strict_map, map)))
    IO.inspect({:strict_missing, required_catch({1, 2}, map)})
    IO.inspect({:strict_exception, required_rescue({1, 2}, map)})
    IO.inspect({:strict_wrong_map, required_catch(1, :invalid)})
    IO.inspect({:strict_badmap_exception, required_rescue(1, :invalid)})
    IO.inspect({:strict_guard, required_guard(:stored, map), required_guard(:missing, map), required_guard(:key, :invalid)})
  end

  defp required_guard(key, map) when :erlang.map_get(key, map) === nil, do: :guard_matched
  defp required_guard(_key, _map), do: :guard_missed

  defp get_struct_fields do
    entry = %NativeMapLookupEntry{count: 3, note: "three"}
    IO.inspect({:struct_field, :maps.get(:count, entry) + 1, Map.fetch!(entry, :note)})
    IO.inspect({:struct_tag, :erlang.map_get(:__struct__, entry)})
    IO.inspect({:dynamic_struct_field, :maps.get(observe(:struct_key, :note), entry)})
    IO.inspect({:struct_missing, required_catch(4, entry), required_rescue(:missing, entry)})
    IO.inspect({:struct_guard, struct_guard(entry), struct_guard(%{count: 3}), struct_guard(:invalid)})
    IO.inspect({:precise_map_field, Map.fetch!(%{count: 3, note: "three"}, :count) + 1})
    IO.inspect(Map.fetch!(observe(:public_map, entry), observe(:public_key, :count)))
    IO.inspect({:public_missing, public_fetch_failure(entry, :missing)})
    IO.inspect({:public_invalid, public_fetch_failure(:invalid, :missing)})
  end

  defp struct_guard(value) when :erlang.map_get(:__struct__, value) === NativeMapLookupEntry,
    do: :guard_matched

  defp struct_guard(_value), do: :guard_missed

  defp public_fetch_failure(map, key) do
    _ = Map.fetch!(map, key)
    :unexpected_success
  catch
    :error, {:badkey, ^key} -> {:badkey, key}
    :error, {:badmap, ^map} -> {:badmap, map}
    :error, _ -> :unexpected_error
  end

  defp list_struct_fields do
    entry = %NativeMapLookupEntry{count: 3, note: "three"}
    IO.inspect({:raw_struct_keys, :lists.sort(:maps.keys(entry))})
    IO.inspect({:raw_struct_values, :lists.sort(:maps.values(entry))})
    IO.inspect({:raw_struct_entries, :lists.sort(:maps.to_list(entry))})
    IO.inspect({:public_struct_keys, :lists.sort(Map.keys(entry))})
    IO.inspect({:public_struct_values, :lists.sort(Map.values(entry))})
    IO.inspect({:public_struct_entries, :lists.sort(Map.to_list(entry))})
    IO.inspect({:mixed_struct_listing, list_variant(:struct, entry)})
    IO.inspect({:mixed_map_listing, list_variant(:map, entry)})
  end

  defp list_variant(shape, entry) do
    value =
      case shape do
        :struct -> entry
        :map -> %{extra: {:plain, 9}}
      end

    :lists.sort(:maps.to_list(value))
  end

  defp required_catch(key, map) do
    _ = :maps.get(key, map)
    :unexpected_success
  catch
    :error, {:badkey, ^key} -> {:badkey, key}
    :error, {:badmap, ^map} -> {:badmap, map}
    :error, _ -> :unexpected_error
  end

  defp key_presence do
    map = %{1 => :integer, nil => nil}
    entry = %NativeMapLookupEntry{count: 0, note: ""}
    IO.inspect({:key_presence,
      raw_has_key(:maps, :is_key, observe(:key_argument, 1), observe(:map_argument, map)),
      raw_has_key(:maps, :is_key, 1.0, map),
      raw_has_key(:maps, :is_key, nil, map),
      raw_has_key(:maps, :is_key, :__struct__, entry),
      raw_has_key(:maps, :is_key, :absent, entry)})
    IO.inspect({:public_key_presence, Map.has_key?(entry, :count), :maps.is_key(:missing, entry)})
    IO.inspect({:invalid_key_map, key_presence_error()})
  end

  defp raw_has_key(module, function, key, map), do: :erlang.apply(module, function, [key, map])

  defp key_presence_error do
    _ = raw_has_key(:maps, :is_key, :item, :invalid)
    :unexpected_success
  catch
    :error, reason -> reason
  end

  defp replace_existing do
    original = %{1 => :integer, 1.0 => :float}
    changed = :maps.update(observe(:raw_key, 1.0), observe(:raw_value, "new"), observe(:raw_map, original))
    IO.inspect({:strict_numeric_replace, :maps.get(1, changed), :maps.get(1.0, changed),
      :maps.get(1.0, original), map_size(changed)})
    IO.inspect(Map.replace!(observe(:public_map, %{item: 1}), observe(:public_key, :item),
      observe(:public_value, 2)))

    entry = %NativeMapLookupEntry{count: 3, note: "three"}
    modified = :maps.update(:count, "four", entry)
    IO.inspect({:struct_replacement, modified, entry})
    selected = observe(:struct_replacement_key, :note)
    dynamic = :maps.update(selected, :replaced, entry)
    case dynamic do
      %NativeMapLookupEntry{count: count, note: note} ->
        IO.inspect({:struct_dynamic_replacement, %NativeMapLookupEntry{count: count, note: note}})

      _ -> :erlang.error(:unexpected_struct_replacement)
    end
    same = :maps.update(:__struct__, NativeMapLookupEntry, entry)
    retagged = :maps.update(:__struct__, :other_tag, entry)
    IO.inspect({:tag_replacement, same === entry, :maps.get(:__struct__, retagged),
      :maps.get(:note, retagged)})

    IO.inspect({:replacement_missing, replace_error(:absent, %{item: 1}), replace_error(:absent, %{})})
    IO.inspect({:replacement_badmap, replace_error(:item, :invalid)})
    IO.inspect({:replacement_union, replace_choice(observe(:replacement_mode, :map)),
      replace_choice(observe(:replacement_mode, :invalid))})
    IO.inspect({:replacement_rescue, replace_rescue(:absent, %{item: 1})})
  end

  defp replace_error(key, map) do
    :maps.update(key, :replacement, map)
  catch
    :error, reason -> reason
  end

  defp replace_choice(kind) do
    map = case kind do
      :map -> %{item: 1}
      :invalid -> :invalid
    end
    replace_error(:item, map)
  end

  defp replace_rescue(key, map) do
    Map.replace!(map, key, :replacement)
  rescue
    error in KeyError -> {error.key === key, error.term === map, error.message}
  end

  defp required_rescue(key, map) do
    _ = :erlang.map_get(key, map)
    :unexpected_success
  rescue
    error in KeyError ->
      {error.__struct__, error.key === key, error.term === map, error.message}

    error in BadMapError ->
      {error.__struct__, error.term === map}
  end

  defp bad_get_map do
    :erlang.apply(:maps, :get, [:key, :invalid, :default])
  catch
    :error, reason -> reason
  end

  def actor_required do
    key = {:missing, 2}
    map = %{item: 1}
    {pid, reference} = spawn_monitor(__MODULE__, :actor_lookup, [key, map])

    receive do
      {:DOWN, ^reference, :process, ^pid,
       {{:badkey, ^key},
        [
          {:erlang, :map_get, [^key, ^map], [error_info: %{module: :erl_erts_errors}]},
          {__MODULE__, :actor_lookup, 2, [file: _, line: line]} | _
        ]}} ->
        IO.inspect({:strict_monitor, key, line})

      {:DOWN, ^reference, :process, ^pid, reason} ->
        IO.inspect({:unexpected_exit, reason})
    end

    actor_key_presence()
    actor_map_replacement()
    IO.puts("actor completed")
  end

  def actor_lookup(key, map), do: :maps.get(key, map)

  defp actor_key_presence do
    {pid, reference} = spawn_monitor(__MODULE__, :actor_has_key, [:item, :invalid])

    receive do
      {:DOWN, ^reference, :process, ^pid,
       {{:badmap, :invalid},
        [{:maps, :is_key, [:item, :invalid], [error_info: %{module: :erl_stdlib_errors}]} | _]}} ->
        IO.puts("maps.is_key monitor matched")

      {:DOWN, ^reference, :process, ^pid, reason} ->
        IO.inspect({:unexpected_maps_is_key_exit, reason})
    end
  end

  def actor_has_key(key, map), do: raw_has_key(:maps, :is_key, key, map)

  defp actor_map_replacement do
    map = %{item: 1}
    {pid, reference} = spawn_monitor(__MODULE__, :actor_replace, [:absent, 2, map])

    receive do
      {:DOWN, ^reference, :process, ^pid,
       {{:badkey, :absent},
        [{:maps, :update, [:absent, 2, ^map], [error_info: %{module: :erl_stdlib_errors}]} | _]}} ->
        IO.puts("maps.update monitor matched")

      {:DOWN, ^reference, :process, ^pid, reason} ->
        IO.inspect({:unexpected_maps_update_exit, reason})
    end
  end

  def actor_replace(key, value, map), do: :maps.update(key, value, map)

  defp lists(map) do
    IO.inspect({:reverse_list, :maps.to_list(:maps.iterator(map, :reversed))})
    IO.inspect({:direct_list, :lists.sort(:maps.to_list(map))})
    IO.inspect({:public_list, Map.to_list(:maps.iterator(map, :ordered))})
    exhausted = :maps.next(:maps.iterator(%{}))
    IO.inspect({:exhausted_list, :maps.to_list(exhausted)})
    IO.inspect({:invalid_list, invalid_list()})
  end

  defp invalid_list do
    :erlang.apply(:maps, :to_list, [{:first, 1, :invalid_tail}])
  catch
    :error, reason -> reason
  end

  defp fold_and_foreach(map) do
    IO.inspect(:maps.fold(fn _key, value, acc -> value + acc end, 0, map))
    IO.inspect(:maps.fold(fn key, value, acc -> [{key, value} | acc] end, [], :maps.iterator(map, :ordered)))
    # The pinned compiler removes the continuation after fold with a literal :none.
    exhausted = :maps.next(:maps.iterator(%{}))
    IO.inspect(:maps.fold(fn _key, _value, acc -> acc end, :initial, exhausted))
    IO.inspect(:maps.foreach(fn key, value -> IO.inspect({key, value}) end, :maps.iterator(map, :reversed)))
    IO.inspect(:maps.foreach(fn _key, _value -> IO.puts("unexpected entry") end, %{}))
    IO.inspect(fold_bad_map())
    IO.inspect(fold_bad_function(map))
    IO.inspect(fold_callback_error(:maps.iterator(map, :ordered)))
  end

  defp fold_bad_map do
    :maps.fold(fn _key, _value, acc -> acc end, :initial, :invalid)
  catch
    :error, reason -> reason
  end

  defp fold_bad_function(map) do
    :maps.fold(:invalid, :initial, map)
  catch
    :error, reason -> reason
  end

  defp fold_callback_error(iterator) do
    :maps.fold(fn _key, _value, _acc -> :erlang.error(:badarg) end, :initial, iterator)
    :unexpected_success
  catch
    :error, :badarg -> :callback_badarg
    :error, _ -> :unexpected_error
  end

  defp entries(iterator) do
    case :maps.next(iterator) do
      :none -> []
      {key, value, remaining} -> [{key, value} | entries(remaining)]
    end
  end

  defp snapshot(map) do
    iterator = :maps.iterator(map, :ordered)
    changed = Map.put(map, :a, 10)
    {entries(iterator), entries(:maps.iterator(changed, :ordered)), entries(iterator)}
  end

  defp wrong_iterator do
    :maps.next(:invalid)
  catch
    :error, reason -> reason
  end

  defp wrong_map do
    :maps.iterator(:invalid)
  catch
    :error, reason -> reason
  end

  defp wrong_order(map) do
    :maps.iterator(map, :invalid)
    :unexpectedly_iterated
  catch
    :error, reason -> reason
  end
end
