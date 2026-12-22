defmodule NativeEtsTablesContract do
  defp key_positions do
    basic = :ets.new(:default_position, [])
    IO.inspect(:ets.info(basic, :keypos))
    table = :ets.new(:events, [:duplicate_bag, {:keypos, 2}, {:keypos, 3}, {:read_concurrency, true}])
    IO.inspect(:ets.info(table, :keypos))
    key = [:one, :two]
    first = {:handler, {:nested, [1]}, key}
    second = {:handler, {:nested, [2]}, key}
    other = {:handler, {:nested, [1]}, [:other]}
    IO.inspect(:ets.insert(table, [first, second, first, other]))
    IO.inspect(:ets.lookup(table, key) === [first, second, first])
    IO.inspect(:ets.lookup(table, :handler) === [])
    IO.inspect(:ets.insert_new(table, [first, {:handler, :new, [:new]}]))
    IO.inspect(:ets.member(table, [:new]))
    IO.inspect(:ets.delete_object(table, first))
    IO.inspect(:ets.take(table, key) === [second])
    IO.inspect(:ets.lookup(table, [:other]) === [other])
    IO.inspect(bad_insert(table))
    IO.inspect(bad_insert_new(table))
    IO.inspect(bad_delete(table))
    IO.inspect(:ets.info(table, :size))
    IO.inspect(bad_position(0))
    IO.inspect(bad_position(-1))
    IO.inspect(bad_position(true))
    IO.inspect(bad_position(18446744073709551616))
    last = :ets.new(:last, [{:keypos, 2147483647}])
    IO.inspect(:ets.info(last, :keypos))
    complex = :ets.new(:complex, [:private, {:keypos, 2}])
    map_key = %{a: 1, b: [:two]}
    large = 18446744073709551616
    true = :ets.insert(complex, [{:map, map_key}, {:int, large}])
    IO.inspect(:ets.lookup(complex, %{b: [:two], a: 1}) === [{:map, map_key}])
    IO.inspect(:ets.lookup(complex, large) === [{:int, large}])
    parent = self()
    spawn(fn -> send(parent, {:position, :ets.info(complex, :keypos)}) end)
    receive do {:position, n} -> IO.inspect(n) end
    ordered = :ets.new(:ordered_position, [:ordered_set, {:keypos, 2}])
    :ets.insert(ordered, [{:a, 1}, {:b, 1.0}])
    IO.inspect(:ets.lookup(ordered, 1) === [{:b, 1.0}])
    IO.inspect(:ets.lookup_element(ordered, 1, 1))
  end

  defp bad_position(position) do
    _ = :ets.new(:invalid, [{:keypos, position}])
    :unexpected_acceptance
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp bad_insert(table) do
    _ = :ets.insert(table, [{:handler, :fresh, [:fresh]}, {:too, :short}])
    :unexpected_acceptance
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp bad_insert_new(table) do
    _ = :ets.insert_new(table, [{:handler, :new, [:new]}, {:too, :short}])
    :unexpected_acceptance
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp bad_delete(table) do
    _ = :ets.delete_object(table, {:too, :short})
    :unexpected_acceptance
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  def main do
    keys()
    key_positions()
    bags()
    owned_table()
    key_operations()
    match_patterns()
    matched_bindings()
    select_matches()
    map_projections()
    ordered_keys()
  end

  defp matched_bindings do
    table = :ets.new(:binding_matches, [:ordered_set])
    IO.inspect(:ets.match(table, {:"$1", :_, :"$2"}) === [])
    :ets.insert(table, [
      {2, :repeat, {1, 1}},
      {1, :repeat, {2, 2}},
      {4, :different, {1, 1.0}},
      {3, :repeat, {3, 3}}
    ])
    IO.inspect(:ets.match(table, {:"$10", :repeat, {:"$2", :"$2"}}) === [
      [2, 1], [1, 2], [3, 3]
    ])
    IO.inspect(:ets.match(table, {:"$1", :_, {:"$2", :"$2"}}) === [[1, 2], [2, 1], [3, 3]])
    IO.inspect(:ets.match(table, {1, :repeat, {2, 2}}) === [[]])
    IO.inspect(:ets.match(table, {5, :repeat, {2, 2}}) === [])
    IO.inspect(:ets.match(table, :"$7") === [
      [{1, :repeat, {2, 2}}],
      [{2, :repeat, {1, 1}}],
      [{3, :repeat, {3, 3}}],
      [{4, :different, {1, 1.0}}]
    ])
    bag = :ets.new(:duplicate_matches, [:duplicate_bag])
    :ets.insert(bag, [{:key, :first}, {:key, :second}, {:key, :first}])
    IO.inspect(:ets.match(bag, {:key, :"$0"}) === [[:first], [:second], [:first]])
  end

  defp keys do
    table = :ets.new(:keys, [:set, :public, read_concurrency: true])
    IO.inspect(:ets.insert(table, [{1, :integer}, {1.0, :float}]))
    IO.inspect(:ets.lookup(table, 1) === [{1, :integer}])
    IO.inspect(:ets.lookup(table, 1.0) === [{1.0, :float}])
    IO.inspect(:ets.insert(table, {:compound, self()}))
    IO.inspect(:ets.lookup(table, :compound) === [{:compound, self()}])
    IO.inspect(:ets.insert(table, {self(), :pid_key}))
    IO.inspect(:ets.lookup(table, self()) === [{self(), :pid_key}])
    IO.inspect(:ets.insert_new(table, [{:fresh, :unused}, {1, :reserved}]))
    IO.inspect(:ets.lookup(table, :fresh) === [])
    IO.inspect(:ets.insert_new(table, [{:fresh, :reserved}]))
    IO.inspect(:ets.lookup(table, :fresh) === [{:fresh, :reserved}])
  end

  defp bags do
    for kind <- [:bag, :duplicate_bag] do
      table = :ets.new(:bags, [kind, :public])
      IO.inspect(:ets.insert(table, [{:key, :second}, {:key, :first}, {:key, :second}]))
      expected = case kind do
        :bag -> [{:key, :second}, {:key, :first}]
        :duplicate_bag -> [{:key, :second}, {:key, :first}, {:key, :second}]
      end
      IO.inspect(:ets.lookup(table, :key) === expected)
    end
  end

  defp owned_table do
    parent = self()
    name = :exnative_owned_ets

    child = spawn(fn ->
      table = :ets.new(name, [:set, :named_table, :protected])
      true = :ets.insert(table, {:key, :owner})
      send(parent, {:ready, table === name})
      receive do :exit -> :ok end
    end)

    watched = Process.monitor(child)
    receive do {:ready, named} -> IO.inspect(named) end
    IO.inspect(:ets.lookup(name, :key) === [{:key, :owner}])
    IO.inspect(write_error(name))
    send(child, :exit)

    receive do
      {:DOWN, ^watched, :process, ^child, :normal} -> :ok
    end

    IO.inspect(read_error(name))
  end

  defp write_error(table) do
    _ = :ets.insert(table, {:key, :other})
    :unexpected_acceptance
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp read_error(table) do
    _ = :ets.lookup(table, :key)
    :unexpected_acceptance
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp key_operations do
    table = :ets.new(:key_operations, [])
    :ets.insert(table, {:key, :value})
    IO.inspect(:ets.lookup_element(table, :key, 2) === :value)
    IO.inspect({:ets.info(table, :size), :ets.info(table, :owner) === self(), :ets.member(table, :key)})
    IO.inspect(:ets.delete_object(table, {:key, :different}))
    IO.inspect(:ets.take(table, :key) === [{:key, :value}])
    IO.inspect({:ets.member(table, :key), :ets.take(table, :key) === []})
    IO.inspect(:ets.delete(table, :key))
    IO.inspect(element_error(table, :missing, 1))
    :ets.insert(table, {:key, :another})
    IO.inspect(element_error(table, :key, 0))
    IO.inspect(element_error(table, :key, 3))
    IO.inspect(element_error(table, :key, :invalid))

    duplicates = :ets.new(:duplicates, [:duplicate_bag, :public])
    :ets.insert(duplicates, [{:key, :second}, {:key, :first}, {:key, :second}])
    IO.inspect(:ets.lookup_element(duplicates, :key, 2) === [:second, :first, :second])
    IO.inspect(:ets.delete_object(duplicates, {:key, :second}))
    IO.inspect(:ets.lookup_element(duplicates, :key, 2) === [:first])
    IO.inspect(:ets.take(duplicates, :key) === [{:key, :first}])
    IO.inspect(:ets.info(duplicates, :size))
    IO.inspect(:ets.info(:exnative_missing_ets, :size))
  end

  defp match_patterns do
    table = :ets.new(:patterns, [:duplicate_bag])
    :ets.insert(table, [
      {:matching, {1, [2]}, {1, [2]}},
      {:matching, {1, [2]}, {1, [2]}},
      {:numeric, 1, 1.0},
      {:literal, :"$01", :"$x"},
      {:leading_zero, :"$x", :"$01"},
      {:zero, :equal, :equal},
      {:nested, [1, :tail], [2]}
    ])
    # match_object returns each complete stored row, including duplicates,
    # and reuses variable bindings only within a single candidate.
    row = {:matching, {1, [2]}, {1, [2]}}
    IO.inspect(:ets.match_object(table, {:matching, :"$1", :"$1"}) === [row, row])
    IO.inspect(:ets.match_object(table, {:numeric, :"$1", :"$1"}))
    IO.inspect(:ets.match_object(table, {:nested, [1 | :_], :_}))
    IO.inspect(:ets.match_object(table, {:zero, :"$0", :"$0"}))
    IO.inspect(invalid_match_object(table))
    IO.inspect(invalid_match_object(:missing_ets))
    IO.inspect(invalid_match(table))
    IO.inspect(invalid_match(:missing_ets))
    IO.inspect(:ets.info(table, :size))

    IO.inspect(:ets.match_delete(table, {:matching, :"$1", :"$1"}))
    IO.inspect(:ets.lookup(table, :matching) === [])
    IO.inspect(:ets.match_delete(table, {:numeric, :"$1", :"$1"}))
    IO.inspect(:ets.member(table, :numeric))
    IO.inspect(:ets.match_delete(table, {:numeric, :"$0", :"$4294967296"}))
    IO.inspect(:ets.member(table, :numeric))
    IO.inspect(:ets.match_delete(table, {:_, :"$01", :"$x"}))
    IO.inspect({:ets.member(table, :literal), :ets.member(table, :leading_zero)})
    IO.inspect(:ets.match_delete(table, {:zero, :"$0", :"$0"}))
    IO.inspect(:ets.member(table, :zero))
    IO.inspect(:ets.match_delete(table, {:nested, [1, :_], [:_]}))
    IO.inspect(:ets.member(table, :nested))
    IO.inspect(:ets.info(table, :size))
    IO.inspect(:ets.match_delete(table, :_))
    IO.inspect(:ets.info(table, :size))
  end

  defp select_matches do
    table = :ets.new(:selects, [:duplicate_bag])
    :ets.insert(table, [
      {:integer, 1, %{a: :a, b: :b}},
      {:integer, 1, %{b: :b, a: :a}},
      {:float, 1.0, %{:"$1" => :literal}},
      {:other, 2, %{b: :other}}
    ])

    IO.inspect(:ets.select_count(table, []))
    IO.inspect(:ets.select_count(table, [{:_, [], [:"$_"]}]))
    IO.inspect(:ets.select_count(table, [{:_, [], [false]}, {:_, [], [true]}]))
    IO.inspect(:ets.select_count(table, [{:_, [], [false, true]}]))
    IO.inspect(:ets.select_count(table, [{:_, [:truth], [true]}]))
    IO.inspect(:ets.select_count(table, [{{:_, :"$1", :_}, [{:==, :"$1", 1}], [true]}]))
    IO.inspect(:ets.select_count(table, [{{:_, :"$1", :_}, [{:"=:=", :"$1", 1}], [true]}]))
    IO.inspect(:ets.select_count(table, [{:_, [{:is_float, {:element, 2, :"$_"}}], [true]}]))
    IO.inspect(:ets.select_count(table, [{:_, [{:>, {:element, 2, :"$_"}, 1.5}], [true]}]))
    IO.inspect(
      :ets.select(table, [{{:float, :_, :_}, [], [{:element, 2, :"$_"}]}]) === [1.0]
    )

    IO.inspect(
      :ets.select(table, [
        {{:other, :_, :_}, [], [{{{:element, 1, :"$_"}, {:element, 2, :"$_"}}}]}
      ]) === [{:other, 2}]
    )
    IO.inspect(:ets.select_count(table, [{{:_, :_, %{b: :b}}, [], [true]}]))
    IO.inspect(:ets.select_count(table, [{{:_, :_, %{b: :"$1"}}, [{:is_atom, :"$1"}], [true]}]))
    IO.inspect(:ets.select_count(table, [
      {{:_, :"$1", :_}, [], [{:element, 1, :"$1"}]},
      {:_, [], [true]}
    ]))
    IO.inspect(:ets.select_count(table, [
      {{:_, :"$1", :_}, [{:element, 1, :"$1"}], [false]},
      {:_, [], [true]}
    ]))
    IO.inspect(invalid_select(table, [{:_, [], []}]))
    IO.inspect(invalid_select(table, [{:_, [], [:"$1"]}]))
    IO.inspect(invalid_select(table, [{{:_, :_, %{:"$1" => :_}}, [], [true]}]))
    IO.inspect(invalid_select(table, [{:_, [{:nonexistent, 1}], [true]}]))
    IO.inspect(invalid_select(:missing_ets, [{:_, [], []}]))
    IO.inspect(:ets.info(table, :size))
    IO.inspect(:ets.select_delete(table, [{{:_, :"$1", :_}, [{:"=:=", :"$1", 1}], [true]}]))
    IO.inspect({:ets.info(table, :size), :ets.member(table, :float), :ets.member(table, :integer)})
    IO.inspect(:ets.select_delete(table, [{:_, [], [false]}]))
    IO.inspect(:ets.match_delete(table, {:other, :_, %{b: :other}}))
    IO.inspect(:ets.info(table, :size))
  end

  defp map_projections do
    table = :ets.new(:map_projections, [:ordered_set])
    true = :ets.insert(table, [
      {:a, 7, :ready, :fixture, 1},
      {:b, 8, :ready, :fixture, 2}
    ])

    IO.inspect(
      :ets.select(table, [{{:"$1", :"$2", :_, :_, :_}, [], [%{key: :"$1", value: :"$2"}]}]) ===
        [%{key: :a, value: 7}, %{key: :b, value: 8}]
    )
    IO.inspect(
      :ets.select(table, [{{:"$1", :"$2", :_, :_, :_}, [], [%{:"$1" => :"$2"}]}]) ===
        [%{a: 7}, %{b: 8}]
    )
    IO.inspect(
      :ets.select(table, [{{:"$1", :"$2", :_, :_, :_}, [], [%{:"$_" => :"$2"}]}]) ===
        [%{{:a, 7, :ready, :fixture, 1} => 7}, %{{:b, 8, :ready, :fixture, 2} => 8}]
    )
    IO.inspect(
      :ets.select(table, [{{:"$1", :"$2", :_, :_, :_}, [], [%{{:const, :"$1"} => :"$2"}]}]) ===
        [%{:"$1" => 7}, %{:"$1" => 8}]
    )
    IO.inspect(
      :ets.select(table, [
        {{:"$1", :"$2", :_, :_, :_}, [], [%{nested: [:"$1", {{:"$1", :"$2"}}]}]}
      ]) ===
        [%{nested: [:a, {:a, 7}]}, %{nested: [:b, {:b, 8}]}]
    )
    IO.inspect(:ets.select(table, [{{:_, :_, :_, :_, :_}, [], [%{}]}]) === [%{}, %{}])
  end

  defp ordered_keys do
    table = :ets.new(:ordered_keys, [:ordered_set, :public, write_concurrency: true])
    :ets.insert(table, {1, :original})
    IO.inspect(:ets.lookup(table, 1.0) === [{1, :original}])
    IO.inspect(:ets.insert_new(table, {1.0, :reserved}))
    IO.inspect(:ets.delete_object(table, {1.0, :original}))
    IO.inspect(:ets.lookup_element(table, 1.0, 2) === :original)
    :ets.insert(table, {1.0, :replaced})
    IO.inspect(:ets.take(table, 1) === [{1.0, :replaced}])
    :ets.insert(table, [{{1, [1]}, :older}, {{1.0, [1.0]}, :newer}])
    IO.inspect(:ets.info(table, :size))
    IO.inspect(:ets.select_count(table, [{{{1, [1]}, :_}, [], [true]}]))
    IO.inspect(:ets.select_count(table, [{{{1.0, [1.0]}, :_}, [], [true]}]))
    IO.inspect(:ets.match_delete(table, {{1, [1]}, :_}))
    IO.inspect(:ets.lookup(table, {1, [1]}) === [{{1.0, [1.0]}, :newer}])
    IO.inspect(:ets.delete(table, {1, [1]}))
    IO.inspect(:ets.info(table, :size))
    :ets.insert(table, [{:last, :ordered}, {3, :third}, {-1, :first}, {2.0, :second}])
    IO.inspect(:ets.select(table, [{:_, [], [:"$_"]}]) === [
      {-1, :first}, {2.0, :second}, {3, :third}, {:last, :ordered}
    ])
    IO.inspect(:ets.select(table, [{{:"$1", :_}, [{:is_number, :"$1"}], [:"$_"]}]) === [
      {-1, :first}, {2.0, :second}, {3, :third}
    ])
    IO.inspect(:ets.select(table, []) === [])
    IO.inspect(:ets.select(table, [{{:"$1", :"$2"}, [{:is_number, :"$1"}], [{{:"$2", :"$1"}}]}]) === [
      {:first, -1}, {:second, 2.0}, {:third, 3}
    ])
    IO.inspect(:ets.select(table, [{{:"$10", :"$2"}, [{:is_float, :"$10"}], [:"$$"]}]) === [
      [:second, 2.0]
    ])
    IO.inspect(:ets.select(table, [{{:"$1", :last}, [], [{:const, "last"}]}]) === [])
    IO.inspect(:ets.select(table, [{{:"$1", :ordered}, [], [{:const, "last"}]}]) === ["last"])
    IO.inspect(:ets.select(table, [{{:"$1", :ordered}, [], [{:is_atom, :"$1"}]}]) === [true])
    Process.put(:ets_result, :record)
    IO.inspect(dynamic_select(table) === [{:last, :ordered}])
    Process.put(:ets_result, :projection)
    IO.inspect(dynamic_select(table) === [:ordered])
    Process.put(:ets_result, :constant)
    IO.inspect(dynamic_select(table) === ["selected"])
    Process.put(:ets_result, :none)
    IO.inspect(dynamic_select(table) === [])
  end

  defp dynamic_select(table) do
    :ets.select(table, selected_spec(Process.get(:ets_result)))
  end

  defp selected_spec(mode) do
    case mode do
      :record -> [{{:last, :_}, [], [:"$_"]}]
      :projection -> [{{:last, :"$1"}, [], [:"$1"]}]
      :constant -> [{{:last, :_}, [], [{:const, "selected"}]}]
      _ -> []
    end
  end

  # The table lookup precedes validation of map pattern keys.
  defp invalid_match(table) do
    _ = :ets.match(table, {:other, :_, %{:"$1" => :_}})
    :unexpected_acceptance
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp invalid_match_object(table) do
    _ = :ets.match_object(table, {:other, :_, %{:"$1" => :_}})
    :unexpected_acceptance
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp invalid_select(table, spec) do
    _ = :ets.select_delete(table, spec)
    :unexpected_acceptance
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp element_error(table, key, position) do
    _ = :ets.lookup_element(table, key, position)
    :unexpected_acceptance
  rescue
    error in ArgumentError -> Exception.message(error)
  end
end
