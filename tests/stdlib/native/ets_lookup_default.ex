defmodule NativeEtsLookupDefaultContract do
  def main do
    table = :ets.new(:native_lookup_default, [])
    IO.inspect({:empty, :ets.lookup_element(table, :absent, 3, {:default, 42})})
    :ets.insert(table, {:found, "value"})
    IO.inspect({:present, :ets.lookup_element(table, :found, 2, announce_default())})
    receive do
      :default_evaluated -> IO.inspect(:default_evaluated)
    end
    IO.inspect({:absent, :ets.lookup_element(table, :absent, 2, {:default, 42})})
    IO.inspect({:unused_position, :ets.lookup_element(table, :absent, 3, [1, 2])})
    IO.inspect({:out_of_arity, lookup_error(table, :found, 3)})
    IO.inspect({:zero_position, lookup_error(table, :absent, 0)})
    IO.inspect({:invalid_position, lookup_error(table, :absent, :bad)})
    IO.inspect({:large_position, lookup_error(table, :absent, 1_208_925_819_614_629_174_706_176)})
    IO.inspect({:invalid_table, lookup_error(:missing_default_table, :absent, 2)})

    ordered = :ets.new(:native_ordered_default, [:ordered_set])
    :ets.insert(ordered, {1, :ordered})
    IO.inspect({:ordered, :ets.lookup_element(ordered, 1.0, 2, :missing)})

    for kind <- [:bag, :duplicate_bag] do
      bag = :ets.new(:native_bag_default, [kind])
      :ets.insert(bag, [{:found, :first}, {:found, :second}, {:found, :first}])
      IO.inspect({kind, :ets.lookup_element(bag, :found, 2, :missing)})
      IO.inspect({kind, :ets.lookup_element(bag, :absent, 2, :missing)})
      :ets.insert(bag, {:found})
      IO.inspect({kind, lookup_error(bag, :found, 2)})
    end
  end

  defp announce_default do
    send(self(), :default_evaluated)
    {:default, 42}
  end

  defp lookup_error(table, key, position) do
    :ets.lookup_element(table, key, position, :default)
  rescue
    error in ArgumentError -> {error.__struct__, Exception.message(error)}
  end
end
