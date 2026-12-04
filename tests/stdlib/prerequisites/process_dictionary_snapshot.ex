defmodule NativeProcessDictionarySnapshotContract do
  def main do
    IO.inspect({:initial, :erlang.get(), :erlang.get_keys()})
    :erlang.put(:stored_undefined, :undefined)
    Process.put({:composite, 2}, nil)
    Process.put(<<0, 255>>, 3)
    Process.put(-3, :value)
    IO.inspect({:entries, :lists.sort(Process.get())})
    IO.inspect({:keys, :lists.sort(Process.get_keys())})
    IO.inspect({:single_lookup, Process.get(:stored_undefined, :fallback)})
    IO.inspect({:stored_undefined, Process.get_keys(:undefined)})
    IO.inspect({:erased, :lists.sort(:erlang.erase())})
    IO.inspect({:empty, :erlang.get(), :erlang.get_keys()})
    Process.put(:integer, 1)
    Process.put(:float, 1.0)
    Process.put(:integer_tuple, {1})
    Process.put(:float_tuple, {1.0})
    IO.inspect({:numeric_values, :erlang.get_keys(1), Process.get_keys(1.0)})
    IO.inspect({:tuple_values, Process.get_keys({1}), :erlang.get_keys({1.0})})
    IO.inspect({:eager_query, :erlang.get_keys(store_query())})
    :erlang.erase()
    IO.puts("completed")
  end

  defp store_query do
    :erlang.put(:entry_from_query, :query)
    :query
  end

  def actor do
    main()
    parent = self()
    Process.put(:parent_only, 1)
    child = spawn(fn ->
      initial = :erlang.get()
      Process.put(:child_only, 2)
      send(parent, {self(), initial, :erlang.get_keys(), :erlang.erase(), :erlang.get()})
    end)

    receive do
      {^child, initial, keys, erased, after_erase} ->
        IO.inspect({:child, initial, keys, erased, after_erase})
    end

    IO.inspect({:parent, Process.get_keys(), Process.get()})
    IO.puts("actor completed")
  end
end
